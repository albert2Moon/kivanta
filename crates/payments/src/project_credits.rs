//! Setting SMS and email credits aside for developer projects.
//!
//! Moving credits to a project creates its pool for that kind; from then on
//! the project's API messages use only that pool, so one integration can't use
//! up the organisation's shared credits. Credits can be moved back at any
//! time; closing a pool returns what is left and the project goes back to
//! sharing the organisation's credits. Pools belong to the organisation's
//! current environment (test credits until it is verified).

use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use kivanta_notifications::{
    CreditKind,
    credits::{self, Cause, Pool},
};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// A project and its own credits for the organisation's environment.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ProjectCredits {
    pub project_id: Uuid,
    pub name: String,
    pub environment: Environment,
    /// SMS credits set aside; absent when the project shares the organisation's.
    pub sms: Option<i32>,
    /// Email credits set aside; absent when the project shares the organisation's.
    pub email: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreditMove {
    /// From the organisation to the project.
    Allocate,
    /// From the project back to the organisation.
    Return,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct MoveCreditsInput {
    pub action: CreditMove,
    pub kind: CreditKind,
    /// 1 to 1,000,000.
    pub credits: i32,
}

pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<ProjectCredits>> {
    access.require(Permission::CreditsRead)?;
    let environment = credits::organization_environment(pool, access.organization_id).await?;
    let rows: Vec<(Uuid, String, Option<i32>, Option<i32>)> = sqlx::query_as(
        "SELECT p.id, p.name,
                (SELECT balance FROM project_credit_accounts a
                  WHERE a.project_id = p.id AND a.environment = $2 AND a.kind = 'sms'),
                (SELECT balance FROM project_credit_accounts a
                  WHERE a.project_id = p.id AND a.environment = $2 AND a.kind = 'email')
           FROM projects p
          WHERE p.organization_id = $1 AND p.status = 'active'
          ORDER BY lower(p.name)",
    )
    .bind(access.organization_id)
    .bind(environment)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(project_id, name, sms, email)| ProjectCredits {
            project_id,
            name,
            environment,
            sms,
            email,
        })
        .collect())
}

async fn require_project(conn: &mut PgConnection, organization_id: Uuid, id: Uuid) -> Result<()> {
    let found: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM projects
          WHERE id = $1 AND organization_id = $2 AND status = 'active')",
    )
    .bind(id)
    .bind(organization_id)
    .fetch_one(&mut *conn)
    .await?;
    if found {
        Ok(())
    } else {
        Err(Error::NotFound("project"))
    }
}

/// Moves credits between the organisation and one project. Fails with 409
/// when the side giving them doesn't have enough.
pub async fn move_credits(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    input: MoveCreditsInput,
    ctx: &RequestContext,
) -> Result<ProjectCredits> {
    access.require(Permission::CreditsManage)?;
    if !(1..=1_000_000).contains(&input.credits) {
        return Err(Error::validation("credits", "must be 1 to 1,000,000"));
    }
    let org = access.organization_id;
    let environment = credits::organization_environment(pool, org).await?;
    let mut tx = pool.begin().await?;
    require_project(&mut tx, org, project_id).await?;
    let n = input.credits;
    let project = Pool::Project(project_id);
    let (from, to, cause, action) = match input.action {
        CreditMove::Allocate => (
            Pool::Organization,
            project,
            Cause::Allocate { project_id },
            actions::PROJECT_CREDITS_ALLOCATED,
        ),
        CreditMove::Return => (
            project,
            Pool::Organization,
            Cause::Return { project_id },
            actions::PROJECT_CREDITS_RETURNED,
        ),
    };
    credits::apply(&mut tx, org, environment, input.kind, -n, cause, from).await?;
    credits::apply(&mut tx, org, environment, input.kind, n, cause, to).await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, action)
            .organization(org)
            .target("project", project_id)
            .context(ctx)
            .metadata(json!({ "kind": input.kind, "credits": n, "environment": environment })),
    )
    .await?;
    tx.commit().await?;
    one(pool, access, project_id).await
}

/// Returns what is left in the project's pool for `kind` and removes the pool:
/// the project shares the organisation's credits again.
pub async fn close(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    kind: CreditKind,
    ctx: &RequestContext,
) -> Result<ProjectCredits> {
    access.require(Permission::CreditsManage)?;
    let org = access.organization_id;
    let environment = credits::organization_environment(pool, org).await?;
    let mut tx = pool.begin().await?;
    require_project(&mut tx, org, project_id).await?;
    let left: i32 = sqlx::query_scalar(
        "DELETE FROM project_credit_accounts
          WHERE project_id = $1 AND environment = $2 AND kind = $3 RETURNING balance",
    )
    .bind(project_id)
    .bind(environment)
    .bind(kind)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        Error::Conflict("this project already shares the organisation's credits".into())
    })?;
    if left > 0 {
        let cause = Cause::Return { project_id };
        // The pool row is gone, so record its side directly.
        credits::record(
            &mut tx,
            org,
            environment,
            kind,
            -left,
            cause,
            Pool::Project(project_id),
        )
        .await?;
        credits::apply(
            &mut tx,
            org,
            environment,
            kind,
            left,
            cause,
            Pool::Organization,
        )
        .await?;
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::PROJECT_CREDITS_CLOSED)
            .organization(org)
            .target("project", project_id)
            .context(ctx)
            .metadata(json!({ "kind": kind, "returned": left, "environment": environment })),
    )
    .await?;
    tx.commit().await?;
    one(pool, access, project_id).await
}

async fn one(pool: &PgPool, access: &MembershipAccess, project_id: Uuid) -> Result<ProjectCredits> {
    list(pool, access)
        .await?
        .into_iter()
        .find(|p| p.project_id == project_id)
        .ok_or(Error::NotFound("project"))
}
