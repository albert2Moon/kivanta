//! Single-use tokens delivered by email (email verification, password reset).

use std::time::Duration;

use kivanta_core::{Error, Result, text_enum};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::token;

text_enum! {
    pub enum TokenPurpose {
        EmailVerification => "email_verification",
        PasswordReset => "password_reset",
        /// Password checked; waiting for the authenticator code.
        MfaLogin => "mfa_login",
    }
}

impl TokenPurpose {
    /// How long a token stays valid after it is sent.
    pub const fn ttl(self) -> Duration {
        match self {
            TokenPurpose::EmailVerification => Duration::from_secs(24 * 3600),
            TokenPurpose::PasswordReset => Duration::from_secs(3600),
            TokenPurpose::MfaLogin => Duration::from_secs(300),
        }
    }
}

/// Creates a token and returns its plaintext (to put in the email link). Earlier
/// unused tokens of the same purpose stop working, so only the latest email does.
pub async fn issue(
    conn: &mut PgConnection,
    user_id: Uuid,
    purpose: TokenPurpose,
) -> Result<String> {
    let token = token::generate("");
    let ttl = chrono::Duration::from_std(purpose.ttl()).map_err(Error::internal)?;
    sqlx::query(
        "DELETE FROM user_tokens WHERE user_id = $1 AND purpose = $2 AND consumed_at IS NULL",
    )
    .bind(user_id)
    .bind(purpose)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO user_tokens (id, user_id, purpose, token_hash, expires_at)
         VALUES ($1, $2, $3, $4, now() + $5)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(purpose)
    .bind(token::hash(&token))
    .bind(ttl)
    .execute(&mut *conn)
    .await?;
    Ok(token)
}

/// Consumes a valid, unexpired, unused token atomically and returns its user.
/// Unknown, expired and already-used tokens are indistinguishable to callers.
pub async fn consume(
    conn: &mut PgConnection,
    presented: &str,
    purpose: TokenPurpose,
) -> Result<Uuid> {
    let presented = presented.trim();
    if presented.is_empty() || presented.len() > 128 {
        return Err(invalid_link());
    }
    sqlx::query_scalar(
        "UPDATE user_tokens SET consumed_at = now()
          WHERE token_hash = $1 AND purpose = $2 AND consumed_at IS NULL AND expires_at > now()
        RETURNING user_id",
    )
    .bind(token::hash(presented))
    .bind(purpose)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(invalid_link)
}

fn invalid_link() -> Error {
    Error::PreconditionFailed("this link is invalid or has expired; request a new one".into())
}

/// Deletes tokens that expired more than a day ago (worker maintenance).
pub async fn purge_expired(conn: &mut PgConnection) -> Result<u64> {
    Ok(
        sqlx::query("DELETE FROM user_tokens WHERE expires_at < now() - interval '1 day'")
            .execute(&mut *conn)
            .await?
            .rows_affected(),
    )
}
