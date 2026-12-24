//! Platform-wide project views and live-access approval (Control).
//! Callers must check platform permissions first.

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::ProjectStatus;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ProjectAdminView {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub status: ProjectStatus,
    pub organization_id: Uuid,
    pub organization_name: String,
    /// The organisation's verification status (`verified` is required for live access).
    pub organization_verification_status: String,
    pub live_enabled_at: Option<DateTime<Utc>>,
    pub sandbox_keys: i64,
    pub live_keys: i64,
    pub created_at: DateTime<Utc>,
}

const ADMIN_SELECT: &str = "SELECT p.id, p.name, p.slug, p.status, p.organization_id, o.name AS organization_name,
        o.verification_status AS organization_verification_status, p.live_enabled_at,
        (SELECT count(*) FROM api_credentials c WHERE c.project_id = p.id AND c.revoked_at IS NULL AND c.environment = 'sandbox') AS sandbox_keys,
        (SELECT count(*) FROM api_credentials c WHERE c.project_id = p.id AND c.revoked_at IS NULL AND c.environment = 'live') AS live_keys,
        p.created_at
   FROM projects p JOIN organizations o ON o.id = p.organization_id
  WHERE (o.deleted_at IS NULL OR $1::uuid IS NOT NULL)";

pub async fn list(pool: &PgPool, organization_id: Option<Uuid>) -> Result<Vec<ProjectAdminView>> {
    Ok(sqlx::query_as::<_, ProjectAdminView>(&format!(
        "{ADMIN_SELECT} AND ($1::uuid IS NULL OR p.organization_id = $1) ORDER BY p.created_at DESC LIMIT 500"
    ))
    .bind(organization_id)
    .fetch_all(pool)
    .await?)
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct LiveAccessInput {
    pub enabled: bool,
}

/// Turns live access on (verified organisations only) or off. Turning it off
/// stops the project's live keys working immediately.
pub async fn set_live_access(
    pool: &PgPool,
    actor_id: Uuid,
    project_id: Uuid,
    input: LiveAccessInput,
    ctx: &RequestContext,
) -> Result<ProjectAdminView> {
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT p.organization_id, o.verification_status FROM projects p JOIN organizations o ON o.id = p.organization_id
          WHERE p.id = $1 FOR UPDATE OF p",
    )
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (organization_id, verification) = row.ok_or(Error::NotFound("project"))?;
    if input.enabled && verification != "verified" {
        return Err(Error::PreconditionFailed(
            "live access needs a verified organisation".into(),
        ));
    }
    sqlx::query(
        "UPDATE projects SET live_enabled_at = CASE WHEN $2 THEN coalesce(live_enabled_at, now()) ELSE NULL END WHERE id = $1",
    )
    .bind(project_id)
    .bind(input.enabled)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(
            actor_id,
            if input.enabled {
                actions::PROJECT_LIVE_ENABLED
            } else {
                actions::PROJECT_LIVE_DISABLED
            },
        )
        .organization(organization_id)
        .target("project", project_id)
        .context(ctx)
        .metadata(json!({ "enabled": input.enabled })),
    )
    .await?;
    let view = sqlx::query_as::<_, ProjectAdminView>(&format!(
        "{ADMIN_SELECT} AND p.id = $1 AND o.deleted_at IS NULL"
    ))
    .bind(project_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(view)
}
