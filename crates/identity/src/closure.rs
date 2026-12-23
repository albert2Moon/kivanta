//! Closing your own account.
//!
//! Needs the password (and a two-factor code when it is on). Refused while
//! the person is the only owner of an open organisation, so no organisation
//! is left without an owner. Closing signs out every session and anonymises
//! the account at once: name, email and phone are replaced, so the email can
//! sign up again. Audit logs and payments keep the user id, now shown as
//! "Closed account". A confirmation goes to the old address.

use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, sealed::SecretsKey};
use kivanta_outbox::{NewEvent, topics};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

/// What a closed account is renamed to.
pub const CLOSED_NAME: &str = "Closed account";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CloseAccountInput {
    pub password: String,
    /// Required when two-factor sign-in is on: an authenticator or recovery code.
    pub code: Option<String>,
}

pub async fn close(
    pool: &PgPool,
    key: &SecretsKey,
    user_id: Uuid,
    input: &CloseAccountInput,
    ctx: &RequestContext,
) -> Result<()> {
    let (hash, email, full_name, mfa_on): (String, String, String, bool) = sqlx::query_as(
        "SELECT password_hash, email, full_name, totp_enabled_at IS NOT NULL FROM users
          WHERE id = $1 AND closed_at IS NULL",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("user"))?;
    if !crate::password::verify_password(&input.password, &hash) {
        return Err(Error::validation("password", "that password isn't right"));
    }
    let only_owner: Option<String> = sqlx::query_scalar(
        "SELECT o.name FROM organization_members m
           JOIN organizations o ON o.id = m.organization_id JOIN roles r ON r.id = m.role_id
          WHERE m.user_id = $1 AND m.status = 'active' AND r.key = 'org_owner' AND o.deleted_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM organization_members m2 JOIN roles r2 ON r2.id = m2.role_id
                             WHERE m2.organization_id = m.organization_id AND m2.user_id <> $1
                               AND m2.status = 'active' AND r2.key = 'org_owner')
          ORDER BY o.name LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    if let Some(name) = only_owner {
        return Err(Error::PreconditionFailed(format!(
            "you're the only owner of {name}; close {name} or make someone else an owner first"
        )));
    }
    let mut tx = pool.begin().await?;
    if mfa_on {
        let code = input
            .code
            .as_deref()
            .filter(|c| !c.trim().is_empty())
            .ok_or_else(|| Error::validation("code", "enter a code from your authenticator app"))?;
        crate::mfa::check(&mut tx, key, user_id, code, ctx).await?;
    }
    // Queued before the details are replaced; the worker sends it as is.
    kivanta_outbox::enqueue(
        &mut *tx,
        NewEvent {
            topic: topics::ACCOUNT_CLOSED,
            aggregate_type: "user",
            aggregate_id: user_id,
            organization_id: None,
            payload: json!({ "email": email, "full_name": full_name }),
        },
    )
    .await?;
    for sql in [
        "UPDATE organization_members SET status = 'removed' WHERE user_id = $1 AND status <> 'removed'",
        "DELETE FROM sessions WHERE user_id = $1",
        "DELETE FROM user_tokens WHERE user_id = $1",
        "DELETE FROM user_recovery_codes WHERE user_id = $1",
        "DELETE FROM user_notification_preferences WHERE user_id = $1",
        "DELETE FROM data_exports WHERE requested_by = $1 AND scope = 'personal'",
        "UPDATE email_changes SET status = 'cancelled' WHERE user_id = $1 AND status = 'pending'",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *tx).await?;
    }
    sqlx::query(
        "UPDATE users SET email = 'closed-' || id || '@closed.kivanta.invalid', full_name = $2,
                phone = NULL, password_hash = '!', totp_secret = NULL, totp_pending_secret = NULL,
                totp_enabled_at = NULL, totp_last_step = NULL, status = 'disabled', closed_at = now()
          WHERE id = $1",
    )
    .bind(user_id)
    .bind(CLOSED_NAME)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_CLOSED)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
