//! Branches of a business: shops, counters and offices.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result, error::is_unique_violation, text_enum, validation::Validator,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::OrganizationKind;

text_enum! {
    pub enum BranchStatus {
        Active => "active",
        Archived => "archived",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Branch {
    pub id: Uuid,
    pub name: String,
    pub location: String,
    pub phone: Option<String>,
    pub status: BranchStatus,
    pub created_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
}

const COLUMNS: &str = "id, name, location, phone, status, created_at, archived_at";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct BranchInput {
    pub name: String,
    pub location: String,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct BranchStatusInput {
    pub status: BranchStatus,
}

fn validate(input: &BranchInput) -> Result<(String, String, Option<String>)> {
    let name = input.name.trim().to_owned();
    let location = input.location.trim().to_owned();
    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned);
    let mut v = Validator::new();
    v.length("name", &name, 2, 80)
        .length("location", &location, 2, 200);
    if let Some(p) = &phone {
        v.length("phone", p, 7, 20);
    }
    v.finish()?;
    Ok((name, location, phone))
}

fn duplicate(e: sqlx::Error) -> Error {
    if is_unique_violation(&e, Some("branches_unique_active_name")) {
        Error::Conflict("you already have an active branch with this name".into())
    } else {
        e.into()
    }
}

async fn require_business(conn: &mut PgConnection, access: &MembershipAccess) -> Result<()> {
    let kind: OrganizationKind = sqlx::query_scalar("SELECT kind FROM organizations WHERE id = $1")
        .bind(access.organization_id)
        .fetch_one(&mut *conn)
        .await?;
    if kind != OrganizationKind::Business {
        return Err(Error::PreconditionFailed(
            "branches are only available to businesses".into(),
        ));
    }
    Ok(())
}

pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<Branch>> {
    access.require(Permission::OrganizationRead)?;
    Ok(sqlx::query_as::<_, Branch>(&format!(
        "SELECT {COLUMNS} FROM branches WHERE organization_id = $1 ORDER BY status, name"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    input: BranchInput,
    ctx: &RequestContext,
) -> Result<Branch> {
    access.require(Permission::OrganizationUpdate)?;
    let (name, location, phone) = validate(&input)?;
    let mut tx = pool.begin().await?;
    require_business(&mut tx, access).await?;
    let branch = sqlx::query_as::<_, Branch>(&format!(
        "INSERT INTO branches (id, organization_id, name, location, phone, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(access.organization_id)
    .bind(&name)
    .bind(&location)
    .bind(&phone)
    .bind(access.user_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(duplicate)?;
    audit(
        &mut tx,
        access,
        actions::BRANCH_CREATED,
        branch.id,
        ctx,
        json!({ "name": name }),
    )
    .await?;
    tx.commit().await?;
    Ok(branch)
}

pub async fn update(
    pool: &PgPool,
    access: &MembershipAccess,
    branch_id: Uuid,
    input: BranchInput,
    ctx: &RequestContext,
) -> Result<Branch> {
    access.require(Permission::OrganizationUpdate)?;
    let (name, location, phone) = validate(&input)?;
    let mut tx = pool.begin().await?;
    let branch = sqlx::query_as::<_, Branch>(&format!(
        "UPDATE branches SET name = $3, location = $4, phone = $5
          WHERE id = $1 AND organization_id = $2 RETURNING {COLUMNS}"
    ))
    .bind(branch_id)
    .bind(access.organization_id)
    .bind(&name)
    .bind(&location)
    .bind(&phone)
    .fetch_optional(&mut *tx)
    .await
    .map_err(duplicate)?
    .ok_or(Error::NotFound("branch"))?;
    audit(
        &mut tx,
        access,
        actions::BRANCH_UPDATED,
        branch.id,
        ctx,
        json!({ "name": name }),
    )
    .await?;
    tx.commit().await?;
    Ok(branch)
}

/// Archives or restores a branch. Restoring fails if an active branch now uses its name.
pub async fn set_status(
    pool: &PgPool,
    access: &MembershipAccess,
    branch_id: Uuid,
    input: BranchStatusInput,
    ctx: &RequestContext,
) -> Result<Branch> {
    access.require(Permission::OrganizationUpdate)?;
    let archive = input.status == BranchStatus::Archived;
    let mut tx = pool.begin().await?;
    let branch = sqlx::query_as::<_, Branch>(&format!(
        "UPDATE branches SET status = $3, archived_at = CASE WHEN $4 THEN now() ELSE NULL END
          WHERE id = $1 AND organization_id = $2 AND status <> $3 RETURNING {COLUMNS}"
    ))
    .bind(branch_id)
    .bind(access.organization_id)
    .bind(input.status)
    .bind(archive)
    .fetch_optional(&mut *tx)
    .await
    .map_err(duplicate)?
    .ok_or(Error::NotFound("branch"))?;
    let action = if archive {
        actions::BRANCH_ARCHIVED
    } else {
        actions::BRANCH_RESTORED
    };
    audit(&mut tx, access, action, branch.id, ctx, json!({})).await?;
    tx.commit().await?;
    Ok(branch)
}

async fn audit(
    conn: &mut PgConnection,
    access: &MembershipAccess,
    action: &'static str,
    branch_id: Uuid,
    ctx: &RequestContext,
    metadata: serde_json::Value,
) -> Result<()> {
    kivanta_audit::record(
        conn,
        &AuditEvent::by_user(access.user_id, action)
            .organization(access.organization_id)
            .target("branch", branch_id)
            .context(ctx)
            .metadata(metadata),
    )
    .await?;
    Ok(())
}
