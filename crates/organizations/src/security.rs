//! Organisation security settings: owners can require two-factor sign-in for
//! every member.
//!
//! While it is required, [`kivanta_access::require_org_permission`] refuses
//! members without two-factor (`mfa_required`), so every organisation route
//! is covered; API keys are not affected. Members can't turn two-factor off
//! while any of their organisations requires it (`kivanta_identity::mfa`).

use kivanta_access::{MembershipAccess, roles};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use kivanta_outbox::{NewEvent, topics};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ORG_COLUMNS, Organization};

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct SecurityInput {
    /// Require two-factor sign-in for every member.
    pub mfa_required: bool,
}

/// Who is affected: active members and whether each has two-factor on.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SecuritySettings {
    pub mfa_required: bool,
    pub mfa_required_at: Option<chrono::DateTime<chrono::Utc>>,
    pub mfa_required_by_name: Option<String>,
    pub active_members: i64,
    /// Active members who haven't turned on two-factor yet.
    pub members_without_mfa: i64,
}

pub async fn settings(pool: &PgPool, access: &MembershipAccess) -> Result<SecuritySettings> {
    #[allow(clippy::type_complexity)]
    let (at, by, active, without): (
        Option<chrono::DateTime<chrono::Utc>>,
        Option<String>,
        i64,
        i64,
    ) = sqlx::query_as(
        "SELECT o.mfa_required_at, u.full_name,
                (SELECT COUNT(*) FROM organization_members m WHERE m.organization_id = o.id AND m.status = 'active'),
                (SELECT COUNT(*) FROM organization_members m JOIN users mu ON mu.id = m.user_id
                  WHERE m.organization_id = o.id AND m.status = 'active' AND mu.totp_enabled_at IS NULL)
           FROM organizations o LEFT JOIN users u ON u.id = o.mfa_required_by
          WHERE o.id = $1",
    )
    .bind(access.organization_id)
    .fetch_one(pool)
    .await?;
    Ok(SecuritySettings {
        mfa_required: at.is_some(),
        mfa_required_at: at,
        mfa_required_by_name: by,
        active_members: active,
        members_without_mfa: without,
    })
}

/// Turns the requirement on or off. Owners only; turning it on needs the
/// owner's own two-factor, so they can't lock themselves out.
pub async fn set_mfa_required(
    pool: &PgPool,
    access: &MembershipAccess,
    input: SecurityInput,
    ctx: &RequestContext,
) -> Result<Organization> {
    if access.role != roles::ORG_OWNER {
        return Err(Error::Forbidden);
    }
    if input.mfa_required {
        let own: bool =
            sqlx::query_scalar("SELECT totp_enabled_at IS NOT NULL FROM users WHERE id = $1")
                .bind(access.user_id)
                .fetch_one(pool)
                .await?;
        if !own {
            return Err(Error::PreconditionFailed(
                "turn on two-factor for your own account first".into(),
            ));
        }
    }
    let mut tx = pool.begin().await?;
    let was: bool = sqlx::query_scalar(
        "SELECT mfa_required_at IS NOT NULL FROM organizations WHERE id = $1 FOR UPDATE",
    )
    .bind(access.organization_id)
    .fetch_one(&mut *tx)
    .await?;
    let organization = sqlx::query_as::<_, Organization>(&format!(
        "UPDATE organizations o
            SET mfa_required_at = CASE WHEN $2 THEN COALESCE(mfa_required_at, now()) END,
                mfa_required_by = CASE WHEN $2 THEN COALESCE(mfa_required_by, $3) END
          WHERE o.id = $1 RETURNING {ORG_COLUMNS}"
    ))
    .bind(access.organization_id)
    .bind(input.mfa_required)
    .bind(access.user_id)
    .fetch_one(&mut *tx)
    .await?;
    if was != input.mfa_required {
        let action = if input.mfa_required {
            actions::ORGANIZATION_MFA_REQUIRED
        } else {
            actions::ORGANIZATION_MFA_NOT_REQUIRED
        };
        kivanta_audit::record(
            &mut *tx,
            &AuditEvent::by_user(access.user_id, action)
                .organization(access.organization_id)
                .target("organization", access.organization_id)
                .context(ctx),
        )
        .await?;
        if input.mfa_required {
            kivanta_outbox::enqueue(
                &mut *tx,
                NewEvent {
                    topic: topics::ORGANIZATION_MFA_REQUIRED,
                    aggregate_type: "organization",
                    aggregate_id: access.organization_id,
                    organization_id: Some(access.organization_id),
                    payload: json!({ "organization_id": access.organization_id }),
                },
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(organization)
}

/// For the worker: who to tell that two-factor is now required. `None` when
/// the owner turned it off again before the email went.
pub struct MfaRequiredEmail {
    pub organization_name: String,
    pub organization_kind: String,
    pub required_by_name: String,
    /// `(email, full_name)` of active members still without two-factor.
    pub recipients: Vec<(String, String)>,
}

pub async fn mfa_required_email(
    pool: &PgPool,
    organization_id: Uuid,
) -> Result<Option<MfaRequiredEmail>> {
    let org: Option<(String, String, String)> = sqlx::query_as(
        "SELECT o.name, o.kind, u.full_name FROM organizations o JOIN users u ON u.id = o.mfa_required_by
          WHERE o.id = $1 AND o.mfa_required_at IS NOT NULL AND o.deleted_at IS NULL",
    )
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    let Some((organization_name, organization_kind, required_by_name)) = org else {
        return Ok(None);
    };
    let recipients = sqlx::query_as(
        "SELECT u.email, u.full_name FROM organization_members m JOIN users u ON u.id = m.user_id
          WHERE m.organization_id = $1 AND m.status = 'active' AND u.status = 'active'
            AND u.totp_enabled_at IS NULL
          ORDER BY u.email",
    )
    .bind(organization_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(MfaRequiredEmail {
        organization_name,
        organization_kind,
        required_by_name,
        recipients,
    }))
}
