use std::time::Duration;

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    token,
    users::{USER_COLUMNS, User, UserStatus},
};

/// Prefix that identifies session tokens (API keys use `kv_test_` / `kv_live_`).
pub const SESSION_TOKEN_PREFIX: &str = "kvs_";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Session {
    pub id: Uuid,
    pub user_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedSession {
    pub session: Session,
    pub user: User,
}

/// Creates a session and returns the plaintext token (shown to the client once).
pub async fn create(
    pool: &PgPool,
    user: &User,
    ttl: Duration,
    ctx: &RequestContext,
) -> Result<(String, Session)> {
    let token = token::generate(SESSION_TOKEN_PREFIX);
    let ttl = chrono::Duration::from_std(ttl).map_err(Error::internal)?;
    let mut tx = pool.begin().await?;
    let session = sqlx::query_as::<_, Session>(
        "INSERT INTO sessions (id, user_id, token_hash, ip_address, user_agent, expires_at)
         VALUES ($1, $2, $3, $4::inet, $5, now() + $6)
         RETURNING id, user_id, created_at, expires_at",
    )
    .bind(Uuid::now_v7())
    .bind(user.id)
    .bind(token::hash(&token))
    .bind(ctx.ip_address.as_deref())
    .bind(
        ctx.user_agent
            .as_deref()
            .map(|ua| ua.chars().take(512).collect::<String>()),
    )
    .bind(ttl)
    .fetch_one(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user.id, actions::USER_LOGGED_IN)
            .target("session", session.id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok((token, session))
}

#[derive(sqlx::FromRow)]
struct SessionUserRow {
    session_id: Uuid,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    #[sqlx(flatten)]
    user: User,
}

/// Resolves a presented bearer token to an active, unexpired session of an active user.
pub async fn authenticate(pool: &PgPool, presented: &str) -> Result<Option<AuthenticatedSession>> {
    if !presented.starts_with(SESSION_TOKEN_PREFIX) {
        return Ok(None);
    }
    let user_cols = USER_COLUMNS
        .split(", ")
        .map(|c| format!("u.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    let row = sqlx::query_as::<_, SessionUserRow>(&format!(
        "UPDATE sessions s SET last_seen_at = now()
           FROM users u
          WHERE s.token_hash = $1 AND u.id = s.user_id
            AND s.revoked_at IS NULL AND s.expires_at > now()
        RETURNING s.id AS session_id, s.created_at, s.expires_at, {user_cols}"
    ))
    .bind(token::hash(presented))
    .fetch_optional(pool)
    .await?;

    Ok(row
        .filter(|r| r.user.status == UserStatus::Active)
        .map(|r| AuthenticatedSession {
            session: Session {
                id: r.session_id,
                user_id: r.user.id,
                created_at: r.created_at,
                expires_at: r.expires_at,
            },
            user: r.user,
        }))
}

pub async fn revoke(pool: &PgPool, session: &Session, ctx: &RequestContext) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
        .bind(session.id)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(session.user_id, actions::USER_LOGGED_OUT)
            .target("session", session.id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes sessions that expired or were revoked more than `retention` ago.
pub async fn purge_expired(pool: &PgPool, retention: Duration) -> Result<u64> {
    let retention = chrono::Duration::from_std(retention).map_err(Error::internal)?;
    let result = sqlx::query(
        "DELETE FROM sessions
          WHERE expires_at < now() - $1
             OR (revoked_at IS NOT NULL AND revoked_at < now() - $1)",
    )
    .bind(retention)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
