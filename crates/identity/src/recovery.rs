//! Email verification and password reset.
//!
//! Requests only enqueue an outbox event; the worker issues the token and sends
//! the email. Confirmations consume the token in the same transaction as the
//! change they make.

use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, validation::normalize_email};
use kivanta_outbox::{NewEvent, topics};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    password::{hash_password, password_policy_violation},
    user_tokens::{self, TokenPurpose},
    users::{USER_COLUMNS, User, UserStatus},
};

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct TokenInput {
    pub token: String,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct PasswordResetRequestInput {
    pub email: String,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct PasswordResetConfirmInput {
    pub token: String,
    #[schema(format = Password, min_length = 12)]
    pub password: String,
}

/// Queues a verification email for the user. No-op when already verified.
pub async fn request_email_verification(pool: &PgPool, user: &User) -> Result<()> {
    if user.email_verified_at.is_some() {
        return Ok(());
    }
    kivanta_outbox::enqueue(
        pool,
        NewEvent {
            topic: topics::EMAIL_VERIFICATION_REQUESTED,
            aggregate_type: "user",
            aggregate_id: user.id,
            organization_id: None,
            payload: json!({ "user_id": user.id }),
        },
    )
    .await?;
    Ok(())
}

/// Marks the token's user as verified.
pub async fn confirm_email(pool: &PgPool, token: &str, ctx: &RequestContext) -> Result<User> {
    let mut tx = pool.begin().await?;
    let user_id = user_tokens::consume(&mut tx, token, TokenPurpose::EmailVerification).await?;
    let user = sqlx::query_as::<_, User>(&format!(
        "UPDATE users SET email_verified_at = coalesce(email_verified_at, now()) WHERE id = $1
         RETURNING {USER_COLUMNS}"
    ))
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user.id, actions::USER_EMAIL_VERIFIED)
            .target("user", user.id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(user)
}

/// Queues a reset email if an active account uses this email. Always succeeds
/// so the response never reveals whether an account exists.
pub async fn request_password_reset(
    pool: &PgPool,
    input: &PasswordResetRequestInput,
    ctx: &RequestContext,
) -> Result<()> {
    let email = normalize_email(&input.email);
    let user: Option<(Uuid, UserStatus)> =
        sqlx::query_as("SELECT id, status FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(pool)
            .await?;
    let Some((user_id, UserStatus::Active)) = user else {
        return Ok(());
    };
    let mut tx = pool.begin().await?;
    kivanta_outbox::enqueue(
        &mut *tx,
        NewEvent {
            topic: topics::PASSWORD_RESET_REQUESTED,
            aggregate_type: "user",
            aggregate_id: user_id,
            organization_id: None,
            payload: json!({ "user_id": user_id }),
        },
    )
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_PASSWORD_RESET_REQUESTED)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Sets a new password and signs the user out everywhere.
pub async fn confirm_password_reset(
    pool: &PgPool,
    input: PasswordResetConfirmInput,
    ctx: &RequestContext,
) -> Result<()> {
    if let Some(problem) = password_policy_violation(&input.password) {
        return Err(Error::validation("password", problem));
    }
    let password_hash = hash_password(&input.password)?;
    let mut tx = pool.begin().await?;
    let user_id = user_tokens::consume(&mut tx, &input.token, TokenPurpose::PasswordReset).await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(user_id)
        .bind(&password_hash)
        .execute(&mut *tx)
        .await?;
    // Anyone holding an old session is signed out.
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    crate::security_alerts::password_changed(
        &mut tx,
        user_id,
        crate::security_alerts::PASSWORD_RESET,
        ctx,
    )
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_PASSWORD_RESET)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
