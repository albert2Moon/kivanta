//! Projects and API credentials.
//!
//! A project is an integration owned by one organization (e.g. a merchant's app).
//! Each project has independent credentials per environment (`sandbox`, `live`).
//! Every function takes a [`MembershipAccess`]; the organization scope comes from
//! it, never from client input.

pub mod admin;
pub mod api_keys;
pub mod request_logs;

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result, text_enum,
    validation::{Validator, slugify},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

text_enum! {
    /// Credential environment. Sandbox never moves real money.
    pub enum Environment {
        Sandbox => "sandbox",
        Live => "live",
    }
}

text_enum! {
    pub enum ProjectStatus {
        Active => "active",
        Archived => "archived",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Project {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub status: ProjectStatus,
    /// Null until live access is approved for this project.
    pub live_enabled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

const PROJECT_COLUMNS: &str =
    "id, organization_id, name, slug, description, status, live_enabled_at, created_at";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateProjectInput {
    pub name: String,
    pub description: Option<String>,
}

pub fn validate_project_input(input: &CreateProjectInput) -> Result<()> {
    let mut v = Validator::new();
    v.length("name", &input.name, 2, 120).check(
        !slugify(&input.name).is_empty(),
        "name",
        "must contain letters or digits",
    );
    if let Some(d) = &input.description {
        v.length("description", d, 0, 500);
    }
    v.finish()
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    input: CreateProjectInput,
    ctx: &RequestContext,
) -> Result<Project> {
    access.require(Permission::ProjectsManage)?;
    validate_project_input(&input)?;
    let mut tx = pool.begin().await?;
    let project = insert(&mut tx, access.organization_id, access.user_id, &input, ctx).await?;
    tx.commit().await?;
    Ok(project)
}

/// Inserts a project inside an existing transaction. The caller is responsible for
/// authorisation and validation (used by onboarding).
pub async fn insert(
    conn: &mut PgConnection,
    organization_id: Uuid,
    actor_id: Uuid,
    input: &CreateProjectInput,
    ctx: &RequestContext,
) -> Result<Project> {
    let base = slugify(&input.name);
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());
    let mut project = None;
    for attempt in 0..5 {
        let slug = if attempt == 0 {
            base.clone()
        } else {
            format!("{base}-{}", short_suffix())
        };
        project = sqlx::query_as::<_, Project>(&format!(
            "INSERT INTO projects (id, organization_id, name, slug, description, created_by)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (organization_id, slug) DO NOTHING
             RETURNING {PROJECT_COLUMNS}"
        ))
        .bind(Uuid::now_v7())
        .bind(organization_id)
        .bind(input.name.trim())
        .bind(&slug)
        .bind(description)
        .bind(actor_id)
        .fetch_optional(&mut *conn)
        .await?;
        if project.is_some() {
            break;
        }
    }
    let project =
        project.ok_or_else(|| Error::Conflict("could not allocate a project slug".into()))?;

    kivanta_audit::record(
        &mut *conn,
        &AuditEvent::by_user(actor_id, actions::PROJECT_CREATED)
            .organization(organization_id)
            .target("project", project.id)
            .context(ctx)
            .metadata(json!({ "name": project.name })),
    )
    .await?;
    Ok(project)
}

pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<Project>> {
    access.require(Permission::ProjectsRead)?;
    Ok(sqlx::query_as::<_, Project>(&format!(
        "SELECT {PROJECT_COLUMNS} FROM projects WHERE organization_id = $1 ORDER BY created_at"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &PgPool, access: &MembershipAccess, project_id: Uuid) -> Result<Project> {
    access.require(Permission::ProjectsRead)?;
    sqlx::query_as::<_, Project>(&format!(
        "SELECT {PROJECT_COLUMNS} FROM projects WHERE id = $1 AND organization_id = $2"
    ))
    .bind(project_id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("project"))
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ProjectStatusInput {
    pub status: ProjectStatus,
}

/// Renames a project or changes its description. The slug never changes, so
/// anything that already refers to it keeps working.
pub async fn update(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    input: CreateProjectInput,
    ctx: &RequestContext,
) -> Result<Project> {
    access.require(Permission::ProjectsManage)?;
    validate_project_input(&input)?;
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());
    let mut tx = pool.begin().await?;
    let project = sqlx::query_as::<_, Project>(&format!(
        "UPDATE projects SET name = $3, description = $4
          WHERE id = $1 AND organization_id = $2 RETURNING {PROJECT_COLUMNS}"
    ))
    .bind(project_id)
    .bind(access.organization_id)
    .bind(input.name.trim())
    .bind(description)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("project"))?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::PROJECT_UPDATED)
            .organization(access.organization_id)
            .target("project", project.id)
            .context(ctx)
            .metadata(json!({ "name": project.name })),
    )
    .await?;
    tx.commit().await?;
    Ok(project)
}

/// Archives or restores a project. While archived, its keys stop authenticating
/// and no new keys can be created; restoring brings unrevoked keys back.
pub async fn set_status(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    input: ProjectStatusInput,
    ctx: &RequestContext,
) -> Result<Project> {
    access.require(Permission::ProjectsManage)?;
    let mut tx = pool.begin().await?;
    let project = sqlx::query_as::<_, Project>(&format!(
        "UPDATE projects SET status = $3
          WHERE id = $1 AND organization_id = $2 AND status <> $3 RETURNING {PROJECT_COLUMNS}"
    ))
    .bind(project_id)
    .bind(access.organization_id)
    .bind(input.status)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("project"))?;
    let action = match input.status {
        ProjectStatus::Archived => actions::PROJECT_ARCHIVED,
        ProjectStatus::Active => actions::PROJECT_RESTORED,
    };
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, action)
            .organization(access.organization_id)
            .target("project", project.id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(project)
}

/// Looks up which organization owns a project, so the caller can authorise
/// membership of that organization before doing anything else.
pub async fn owning_organization(pool: &PgPool, project_id: Uuid) -> Result<Option<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT organization_id FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_optional(pool)
            .await?,
    )
}

fn short_suffix() -> String {
    Uuid::new_v4().simple().to_string()[..6].to_owned()
}
