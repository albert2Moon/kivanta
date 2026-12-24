//! Changing the sign-in email.
//!
//! The person asks with their password. The worker emails a confirmation link
//! to both the current and the new address (and a cancel link to the current
//! one). The email changes only once both links are used, within 24 hours,
//! so neither a stolen session nor a mistyped address can take the account.

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result,
    error::is_unique_violation,
    validation::{is_valid_email, normalize_email},
};
use kivanta_outbox::{NewEvent, topics};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{password::verify_password, token};

const TTL_HOURS: i32 = 24;

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct EmailChangeInput {
    pub new_email: String,
    #[schema(format = Password)]
    pub password: String,
}

/// A pending email change, as the account page shows it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EmailChange {
    pub id: Uuid,
    pub new_email: String,
    /// The current address confirmed.
    pub old_confirmed: bool,
    /// The new address confirmed.
    pub new_confirmed: bool,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

const COLUMNS: &str = "id, new_email, old_confirmed_at IS NOT NULL AS old_confirmed, \
     new_confirmed_at IS NOT NULL AS new_confirmed, expires_at, created_at";

/// Starts an email change (replacing any pending one) and queues the emails.
pub async fn request(
    pool: &PgPool,
    user_id: Uuid,
    input: &EmailChangeInput,
    ctx: &RequestContext,
) -> Result<EmailChange> {
    let new_email = normalize_email(&input.new_email);
    if !is_valid_email(&new_email) {
        return Err(Error::validation(
            "new_email",
            "must be a valid email address",
        ));
    }
    let (email, hash): (String, String) =
        sqlx::query_as("SELECT email, password_hash FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    if !verify_password(&input.password, &hash) {
        return Err(Error::validation("password", "that password isn't right"));
    }
    if new_email == email {
        return Err(Error::validation(
            "new_email",
            "is already your sign-in email",
        ));
    }
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE email = $1)")
        .bind(&new_email)
        .fetch_one(pool)
        .await?;
    if taken {
        return Err(Error::validation(
            "new_email",
            "is already used by another Kivanta account",
        ));
    }
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE email_changes SET status = 'cancelled', finished_at = now()
          WHERE user_id = $1 AND status = 'pending'",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    let change = sqlx::query_as::<_, EmailChange>(&format!(
        "INSERT INTO email_changes (id, user_id, old_email, new_email, expires_at)
         VALUES ($1, $2, $3, $4, now() + make_interval(hours => $5))
         RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(&email)
    .bind(&new_email)
    .bind(TTL_HOURS)
    .fetch_one(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_EMAIL_CHANGE_REQUESTED)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    kivanta_outbox::enqueue(
        &mut *tx,
        NewEvent {
            topic: topics::EMAIL_CHANGE_REQUESTED,
            aggregate_type: "user",
            aggregate_id: user_id,
            organization_id: None,
            payload: json!({ "email_change_id": change.id }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(change)
}

/// The user's pending, unexpired email change, if any.
pub async fn pending(pool: &PgPool, user_id: Uuid) -> Result<Option<EmailChange>> {
    Ok(sqlx::query_as::<_, EmailChange>(&format!(
        "SELECT {COLUMNS} FROM email_changes
          WHERE user_id = $1 AND status = 'pending' AND expires_at > now()"
    ))
    .bind(user_id)
    .fetch_optional(pool)
    .await?)
}

/// What the worker needs to send both emails. Tokens are plaintext here only.
#[derive(Debug, Clone)]
pub struct EmailChangeMessages {
    pub full_name: String,
    pub old_email: String,
    pub new_email: String,
    pub old_token: String,
    pub new_token: String,
}

/// Creates fresh tokens for a pending change (earlier links stop working).
/// `None` when it is no longer pending.
pub async fn prepare_emails(
    conn: &mut PgConnection,
    change_id: Uuid,
) -> Result<Option<EmailChangeMessages>> {
    let old_token = token::generate("");
    let new_token = token::generate("");
    let row: Option<(String, String, String)> = sqlx::query_as(
        "UPDATE email_changes c SET old_token_hash = $2, new_token_hash = $3
           FROM users u
          WHERE c.id = $1 AND u.id = c.user_id AND c.status = 'pending' AND c.expires_at > now()
        RETURNING u.full_name, c.old_email, c.new_email",
    )
    .bind(change_id)
    .bind(token::hash(&old_token))
    .bind(token::hash(&new_token))
    .fetch_optional(&mut *conn)
    .await?;
    Ok(
        row.map(|(full_name, old_email, new_email)| EmailChangeMessages {
            full_name,
            old_email,
            new_email,
            old_token,
            new_token,
        }),
    )
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct EmailChangeTokenInput {
    pub token: String,
}

/// After a link is used.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EmailChangeConfirmed {
    /// `old` (the current address) or `new`.
    pub address: String,
    /// Both addresses have confirmed and the sign-in email has changed.
    pub completed: bool,
    pub new_email: String,
}

fn link_expired() -> Error {
    Error::PreconditionFailed(
        "this link has expired or was replaced by a newer one; ask for the change again from your Account page"
            .into(),
    )
}

/// Confirms one side. When both have confirmed, the email changes (and
/// counts as verified) in the same transaction.
pub async fn confirm(
    pool: &PgPool,
    token: &str,
    ctx: &RequestContext,
) -> Result<EmailChangeConfirmed> {
    let hash = token::hash(token.trim());
    let mut tx = pool.begin().await?;
    type Row = (Uuid, Uuid, String, bool, bool, bool);
    let row: Option<Row> = sqlx::query_as(
        "SELECT id, user_id, new_email, old_token_hash = $1,
                old_confirmed_at IS NOT NULL, new_confirmed_at IS NOT NULL
           FROM email_changes
          WHERE (old_token_hash = $1 OR new_token_hash = $1)
            AND status = 'pending' AND expires_at > now()
          FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;
    let (id, user_id, new_email, is_old, old_done, new_done) = row.ok_or_else(link_expired)?;
    let column = if is_old {
        "old_confirmed_at"
    } else {
        "new_confirmed_at"
    };
    sqlx::query(&format!(
        "UPDATE email_changes SET {column} = COALESCE({column}, now()) WHERE id = $1"
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let completed = (old_done || is_old) && (new_done || !is_old);
    if completed {
        sqlx::query("UPDATE users SET email = $2, email_verified_at = now() WHERE id = $1")
            .bind(user_id)
            .bind(&new_email)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                if is_unique_violation(&e, Some("users_email_key")) {
                    Error::Conflict("that address is now used by another Kivanta account".into())
                } else {
                    e.into()
                }
            })?;
        sqlx::query(
            "UPDATE email_changes SET status = 'completed', finished_at = now() WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        kivanta_audit::record(
            &mut *tx,
            &AuditEvent::by_user(user_id, actions::USER_EMAIL_CHANGED)
                .target("user", user_id)
                .context(ctx),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(EmailChangeConfirmed {
        address: if is_old { "old" } else { "new" }.into(),
        completed,
        new_email,
    })
}

async fn cancel_where(
    pool: &PgPool,
    condition: &str,
    bind: impl for<'q> sqlx::Encode<'q, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send,
    ctx: &RequestContext,
) -> Result<bool> {
    let mut tx = pool.begin().await?;
    let user: Option<Uuid> = sqlx::query_scalar(&format!(
        "UPDATE email_changes SET status = 'cancelled', finished_at = now()
          WHERE {condition} AND status = 'pending' RETURNING user_id"
    ))
    .bind(bind)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user_id) = user else {
        return Ok(false);
    };
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_EMAIL_CHANGE_CANCELLED)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// The signed-in person cancels their pending change.
pub async fn cancel_mine(pool: &PgPool, user_id: Uuid, ctx: &RequestContext) -> Result<()> {
    if cancel_where(pool, "user_id = $1", user_id, ctx).await? {
        Ok(())
    } else {
        Err(Error::NotFound("email change"))
    }
}

/// The current address's cancel link ("this wasn't me").
pub async fn cancel_by_token(pool: &PgPool, token: &str, ctx: &RequestContext) -> Result<()> {
    if cancel_where(pool, "old_token_hash = $1", token::hash(token.trim()), ctx).await? {
        Ok(())
    } else {
        Err(link_expired())
    }
}

/// What [`purge_expired`] cleaned up.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EmailChangePurge {
    /// Pending changes past their 24 hours, now cancelled.
    pub expired: u64,
    /// Finished changes older than 90 days, deleted (they hold both addresses).
    pub deleted: u64,
}

/// Worker maintenance: cancels pending changes that ran out of time and drops
/// their link hashes, clears the hashes on finished changes, and deletes
/// finished changes after 90 days.
pub async fn purge_expired(pool: &PgPool) -> Result<EmailChangePurge> {
    let mut tx = pool.begin().await?;
    let expired = sqlx::query(
        "UPDATE email_changes SET status = 'cancelled', finished_at = now(),
                old_token_hash = NULL, new_token_hash = NULL
          WHERE status = 'pending' AND expires_at < now()",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query(
        "UPDATE email_changes SET old_token_hash = NULL, new_token_hash = NULL
          WHERE status <> 'pending' AND (old_token_hash IS NOT NULL OR new_token_hash IS NOT NULL)",
    )
    .execute(&mut *tx)
    .await?;
    let deleted = sqlx::query(
        "DELETE FROM email_changes
          WHERE status <> 'pending' AND COALESCE(finished_at, expires_at) < now() - interval '90 days'",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(EmailChangePurge { expired, deleted })
}
