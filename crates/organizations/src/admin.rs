//! Control (platform staff) views and actions on organisations and users.
//! Callers must check platform permissions first.

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use kivanta_identity::{User, UserStatus};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{Member, ORG_COLUMNS, Organization, OrganizationKind};

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct OrganizationDetail {
    pub organization: Organization,
    pub created_by_name: String,
    pub created_by_email: String,
    pub suspended_at: Option<DateTime<Utc>>,
    pub suspension_reason: Option<String>,
    /// Includes invited and removed members.
    pub members: Vec<Member>,
    /// Latest verification record, if one exists.
    pub verification_id: Option<Uuid>,
    pub verification_review_status: Option<String>,
    /// Set when an owner closed the organisation (records are kept).
    pub closed_at: Option<DateTime<Utc>>,
    pub closed_by_name: Option<String>,
}

pub async fn organization_detail(pool: &PgPool, id: Uuid) -> Result<OrganizationDetail> {
    let organization = sqlx::query_as::<_, Organization>(&format!(
        "SELECT {ORG_COLUMNS} FROM organizations o WHERE o.id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("organization"))?;
    #[allow(clippy::type_complexity)]
    let (
        created_by_name,
        created_by_email,
        suspended_at,
        suspension_reason,
        verification_id,
        verification_review_status,
    ): (
        String,
        String,
        Option<DateTime<Utc>>,
        Option<String>,
        Option<Uuid>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT u.full_name, u.email, o.suspended_at, o.suspension_reason, v.id, v.status
           FROM organizations o JOIN users u ON u.id = o.created_by
      LEFT JOIN verification_records v ON v.organization_id = o.id
          WHERE o.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let (closed_at, closed_by_name): (Option<DateTime<Utc>>, Option<String>) = sqlx::query_as(
        "SELECT o.deleted_at, u.full_name FROM organizations o
           LEFT JOIN users u ON u.id = o.closed_by WHERE o.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let members = sqlx::query_as::<_, Member>(
        "SELECT u.id AS user_id, u.full_name, u.email, r.key AS role, m.status,
                u.totp_enabled_at IS NOT NULL AS mfa_enabled, m.created_at AS joined_at
           FROM organization_members m JOIN users u ON u.id = m.user_id JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 ORDER BY m.created_at",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(OrganizationDetail {
        organization,
        created_by_name,
        created_by_email,
        suspended_at,
        suspension_reason,
        members,
        verification_id,
        verification_review_status,
        closed_at,
        closed_by_name,
    })
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct SuspensionInput {
    /// True to suspend, false to reactivate/restore.
    pub suspended: bool,
    /// Required when suspending. Kept on record and in the audit log.
    pub reason: Option<String>,
}

fn suspension_reason(input: &SuspensionInput) -> Result<Option<String>> {
    if !input.suspended {
        return Ok(None);
    }
    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty());
    match reason {
        None => Err(Error::validation("reason", "explain why")),
        Some(r) if r.chars().count() > 1000 => Err(Error::validation(
            "reason",
            "must be at most 1000 characters",
        )),
        Some(r) => Ok(Some(r.to_owned())),
    }
}

/// Suspends or reactivates an organisation. While suspended, members lose access
/// and its API keys stop working (every check requires an active organisation).
pub async fn set_organization_suspension(
    pool: &PgPool,
    actor_id: Uuid,
    id: Uuid,
    input: SuspensionInput,
    ctx: &RequestContext,
) -> Result<OrganizationDetail> {
    let reason = suspension_reason(&input)?;
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE organizations
            SET status = CASE WHEN $2 THEN 'suspended' ELSE 'active' END,
                suspended_at = CASE WHEN $2 THEN now() ELSE NULL END,
                suspension_reason = $3
          WHERE id = $1 AND deleted_at IS NULL AND status = CASE WHEN $2 THEN 'active' ELSE 'suspended' END",
    )
    .bind(id)
    .bind(input.suspended)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        let closed: Option<bool> =
            sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM organizations WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        return Err(if closed == Some(true) {
            Error::PreconditionFailed("this organisation was closed by its owner".into())
        } else if closed.is_some() {
            Error::PreconditionFailed(if input.suspended {
                "this organisation is already suspended".into()
            } else {
                "this organisation isn't suspended".into()
            })
        } else {
            Error::NotFound("organization")
        });
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(
            actor_id,
            if input.suspended {
                actions::ORGANIZATION_SUSPENDED
            } else {
                actions::ORGANIZATION_REACTIVATED
            },
        )
        .organization(id)
        .target("organization", id)
        .context(ctx)
        .metadata(json!({ "reason": reason })),
    )
    .await?;
    tx.commit().await?;
    organization_detail(pool, id).await
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct UserMembership {
    pub organization_id: Uuid,
    pub organization_name: String,
    pub organization_kind: OrganizationKind,
    pub role: String,
    pub status: String,
    /// The organisation was closed by an owner.
    pub organization_closed: bool,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct UserDetail {
    pub user: User,
    pub suspended_at: Option<DateTime<Utc>>,
    pub suspension_reason: Option<String>,
    pub memberships: Vec<UserMembership>,
    pub platform_roles: Vec<String>,
    pub active_sessions: i64,
}

pub async fn user_detail(pool: &PgPool, id: Uuid) -> Result<UserDetail> {
    let user = kivanta_identity::users::find_by_id(pool, id)
        .await?
        .ok_or(Error::NotFound("user"))?;
    let (suspended_at, suspension_reason): (Option<DateTime<Utc>>, Option<String>) =
        sqlx::query_as("SELECT suspended_at, suspension_reason FROM users WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await?;
    let memberships = sqlx::query_as::<_, UserMembership>(
        "SELECT o.id AS organization_id, o.name AS organization_name, o.kind AS organization_kind, r.key AS role, m.status,
                o.deleted_at IS NOT NULL AS organization_closed
           FROM organization_members m JOIN organizations o ON o.id = m.organization_id JOIN roles r ON r.id = m.role_id
          WHERE m.user_id = $1 ORDER BY m.created_at",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let platform_roles: Vec<String> = sqlx::query_scalar(
        "SELECT r.key FROM platform_role_assignments a JOIN roles r ON r.id = a.role_id WHERE a.user_id = $1 ORDER BY r.key",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let active_sessions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > now()")
            .bind(id)
            .fetch_one(pool)
            .await?;
    Ok(UserDetail {
        user,
        suspended_at,
        suspension_reason,
        memberships,
        platform_roles,
        active_sessions,
    })
}

/// Suspends or restores a user. Suspending also signs them out everywhere.
pub async fn set_user_suspension(
    pool: &PgPool,
    actor_id: Uuid,
    id: Uuid,
    input: SuspensionInput,
    ctx: &RequestContext,
) -> Result<UserDetail> {
    if actor_id == id {
        return Err(Error::PreconditionFailed(
            "you can't suspend your own account".into(),
        ));
    }
    let reason = suspension_reason(&input)?;
    let (from, to) = if input.suspended {
        (UserStatus::Active, UserStatus::Suspended)
    } else {
        (UserStatus::Suspended, UserStatus::Active)
    };
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE users SET status = $3, suspended_at = CASE WHEN $4 THEN now() ELSE NULL END, suspension_reason = $5
          WHERE id = $1 AND status = $2",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .bind(input.suspended)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        return Err(if exists {
            Error::PreconditionFailed(if input.suspended {
                "this account isn't active".into()
            } else {
                "this account isn't suspended".into()
            })
        } else {
            Error::NotFound("user")
        });
    }
    if input.suspended {
        sqlx::query(
            "UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(
            actor_id,
            if input.suspended {
                actions::USER_SUSPENDED
            } else {
                actions::USER_RESTORED
            },
        )
        .target("user", id)
        .context(ctx)
        .metadata(json!({ "reason": reason })),
    )
    .await?;
    tx.commit().await?;
    user_detail(pool, id).await
}

/// Signs a user out of every session. Returns how many sessions were ended.
pub async fn revoke_user_sessions(
    pool: &PgPool,
    actor_id: Uuid,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<u64> {
    let mut tx = pool.begin().await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Err(Error::NotFound("user"));
    }
    let ended = sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > now()")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(actor_id, actions::USER_SESSIONS_REVOKED)
            .target("user", id)
            .context(ctx)
            .metadata(json!({ "sessions": ended })),
    )
    .await?;
    tx.commit().await?;
    Ok(ended)
}
