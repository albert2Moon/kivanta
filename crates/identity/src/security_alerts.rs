//! Security alert emails: a sign-in from a new device, password changes, and
//! two-factor sign-in being turned off.
//!
//! Queued in the outbox (the worker sends them). A sign-in alerts only when
//! the browser (user agent) hasn't been used on the account in the last 90
//! days, so people are told about strangers without an email per sign-in.

use chrono::Utc;
use kivanta_core::{RequestContext, Result};
use kivanta_outbox::{NewEvent, topics};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// `password_changed` (from the Account page) or `password_reset` (forgot password).
pub const PASSWORD_CHANGED: &str = "password_changed";
pub const PASSWORD_RESET: &str = "password_reset";
pub const NEW_SIGN_IN: &str = "new_sign_in";
pub const MFA_DISABLED: &str = "mfa_disabled";

async fn enqueue(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: &str,
    ctx: &RequestContext,
) -> Result<()> {
    kivanta_outbox::enqueue(
        &mut *conn,
        NewEvent {
            topic: topics::SECURITY_ALERT,
            aggregate_type: "user",
            aggregate_id: user_id,
            organization_id: None,
            payload: json!({
                "user_id": user_id,
                "kind": kind,
                "at": Utc::now(),
                "ip_address": ctx.ip_address,
                "user_agent": ctx.user_agent.as_deref().map(|ua| ua.chars().take(300).collect::<String>()),
            }),
        },
    )
    .await?;
    Ok(())
}

/// After a successful sign-in: alert when this browser is new to the account.
pub async fn sign_in(
    pool: &PgPool,
    user_id: Uuid,
    session_id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sessions
                 WHERE user_id = $1 AND id <> $2 AND user_agent IS NOT DISTINCT FROM $3
                   AND created_at > now() - interval '90 days')",
    )
    .bind(user_id)
    .bind(session_id)
    .bind(
        ctx.user_agent
            .as_deref()
            .map(|ua| ua.chars().take(512).collect::<String>()),
    )
    .fetch_one(pool)
    .await?;
    if known {
        return Ok(());
    }
    let mut conn = pool.acquire().await?;
    enqueue(&mut conn, user_id, NEW_SIGN_IN, ctx).await
}

/// In the transaction that changes the password.
pub async fn password_changed(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: &str,
    ctx: &RequestContext,
) -> Result<()> {
    enqueue(conn, user_id, kind, ctx).await
}

/// In the transaction that turns two-factor sign-in off.
pub async fn mfa_disabled(
    conn: &mut PgConnection,
    user_id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    enqueue(conn, user_id, MFA_DISABLED, ctx).await
}
