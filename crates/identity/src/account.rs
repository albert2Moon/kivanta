//! A signed-in user's own account: profile, password and sessions.
//!
//! Every change is audited in the same transaction. Changing the password
//! signs the user out everywhere except the session that made the change.

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, validation::Validator};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    password::{hash_password, password_policy_violation, verify_password},
    users::{USER_COLUMNS, User},
};

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ProfileInput {
    pub full_name: String,
    /// Optional; an empty string removes it.
    pub phone: Option<String>,
}

/// Updates the user's name and phone number.
pub async fn update_profile(
    pool: &PgPool,
    user_id: Uuid,
    input: ProfileInput,
    ctx: &RequestContext,
) -> Result<User> {
    let full_name = input.full_name.trim().to_owned();
    let phone = input
        .phone
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty());
    let mut v = Validator::new();
    v.length("full_name", &full_name, 1, 200);
    if let Some(p) = &phone {
        v.length("phone", p, 7, 20).check(
            p.chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-')),
            "phone",
            "may only contain digits, spaces, dashes and a leading +",
        );
    }
    v.finish()?;

    let mut tx = pool.begin().await?;
    let user = sqlx::query_as::<_, User>(&format!(
        "UPDATE users SET full_name = $2, phone = $3 WHERE id = $1 RETURNING {USER_COLUMNS}"
    ))
    .bind(user_id)
    .bind(&full_name)
    .bind(phone.as_deref())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("user"))?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_PROFILE_UPDATED)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(user)
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ChangePasswordInput {
    #[schema(format = Password)]
    pub current_password: String,
    #[schema(format = Password, min_length = 12)]
    pub new_password: String,
}

/// Changes the password after checking the current one. Every other session
/// is signed out; `keep_session` (the caller's) stays signed in.
/// Returns how many other sessions were signed out.
pub async fn change_password(
    pool: &PgPool,
    user_id: Uuid,
    keep_session: Uuid,
    input: &ChangePasswordInput,
    ctx: &RequestContext,
) -> Result<u64> {
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    if !verify_password(&input.current_password, &hash) {
        return Err(Error::validation(
            "current_password",
            "that password isn't right",
        ));
    }
    if let Some(problem) = password_policy_violation(&input.new_password) {
        return Err(Error::validation("new_password", problem));
    }
    if input.new_password == input.current_password {
        return Err(Error::validation(
            "new_password",
            "choose a password different from your current one",
        ));
    }
    let new_hash = hash_password(&input.new_password)?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(user_id)
        .bind(&new_hash)
        .execute(&mut *tx)
        .await?;
    let signed_out = revoke_others_in(&mut tx, user_id, keep_session).await?;
    crate::security_alerts::password_changed(
        &mut tx,
        user_id,
        crate::security_alerts::PASSWORD_CHANGED,
        ctx,
    )
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_PASSWORD_CHANGED)
            .target("user", user_id)
            .metadata(json!({ "other_sessions_signed_out": signed_out }))
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(signed_out)
}

/// One of the user's active sessions, as shown on their account page.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SessionSummary {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub expires_at: DateTime<Utc>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    /// The session making this request.
    pub current: bool,
}

/// The user's active (unrevoked, unexpired) sessions, most recently used first.
pub async fn list_sessions(
    pool: &PgPool,
    user_id: Uuid,
    current_session: Uuid,
) -> Result<Vec<SessionSummary>> {
    Ok(sqlx::query_as::<_, SessionSummary>(
        "SELECT id, created_at, last_seen_at, expires_at,
                host(ip_address) AS ip_address, user_agent, id = $2 AS current
           FROM sessions
          WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > now()
          ORDER BY COALESCE(last_seen_at, created_at) DESC
          LIMIT 50",
    )
    .bind(user_id)
    .bind(current_session)
    .fetch_all(pool)
    .await?)
}

/// Signs out one of the user's own sessions. Another user's session id is
/// reported as not found.
pub async fn revoke_session(
    pool: &PgPool,
    user_id: Uuid,
    session_id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let done = sqlx::query(
        "UPDATE sessions SET revoked_at = now()
          WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL AND expires_at > now()",
    )
    .bind(session_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if done == 0 {
        return Err(Error::NotFound("session"));
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_SESSION_REVOKED)
            .target("session", session_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Signs out every session except `keep_session`. Returns how many.
pub async fn revoke_other_sessions(
    pool: &PgPool,
    user_id: Uuid,
    keep_session: Uuid,
    ctx: &RequestContext,
) -> Result<u64> {
    let mut tx = pool.begin().await?;
    let count = revoke_others_in(&mut tx, user_id, keep_session).await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_SESSIONS_REVOKED)
            .target("user", user_id)
            .metadata(json!({ "sessions": count, "kept_current": true }))
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(count)
}

async fn revoke_others_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: Uuid,
    keep_session: Uuid,
) -> Result<u64> {
    Ok(sqlx::query(
        "UPDATE sessions SET revoked_at = now()
          WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .bind(keep_session)
    .execute(&mut **tx)
    .await?
    .rows_affected())
}
