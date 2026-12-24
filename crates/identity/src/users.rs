use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result,
    error::is_unique_violation,
    text_enum,
    validation::{Validator, is_valid_email, normalize_email},
};
use kivanta_outbox::{NewEvent, topics};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::password::{self, password_policy_violation};

text_enum! {
    pub enum UserStatus {
        Active => "active",
        Suspended => "suspended",
        Disabled => "disabled",
    }
}

/// A user account. Never includes the password hash.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub status: UserStatus,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// Two-factor sign-in is on.
    pub mfa_enabled: bool,
}

pub(crate) const USER_COLUMNS: &str = "id, email, full_name, phone, status, email_verified_at, last_login_at, created_at, \
     totp_enabled_at IS NOT NULL AS mfa_enabled";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct RegisterInput {
    pub email: String,
    pub full_name: String,
    #[schema(format = Password, min_length = 12)]
    pub password: String,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct LoginInput {
    pub email: String,
    #[schema(format = Password)]
    pub password: String,
}

/// Creates a user. Audit entry and `identity.user.registered` event are written in
/// the same transaction.
pub async fn register(pool: &PgPool, input: RegisterInput, ctx: &RequestContext) -> Result<User> {
    let email = normalize_email(&input.email);
    let full_name = input.full_name.trim().to_owned();
    let mut v = Validator::new();
    v.check(
        is_valid_email(&email),
        "email",
        "must be a valid email address",
    )
    .length("full_name", &full_name, 1, 200);
    if let Some(problem) = password_policy_violation(&input.password) {
        v.check(false, "password", &problem);
    }
    v.finish()?;

    let password_hash = password::hash_password(&input.password)?;
    let mut tx = pool.begin().await?;
    let user = sqlx::query_as::<_, User>(&format!(
        "INSERT INTO users (id, email, full_name, password_hash) VALUES ($1, $2, $3, $4)
         RETURNING {USER_COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(&email)
    .bind(&full_name)
    .bind(&password_hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| {
        if is_unique_violation(&e, Some("users_email_key")) {
            Error::Conflict("an account with this email already exists".into())
        } else {
            e.into()
        }
    })?;

    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user.id, actions::USER_REGISTERED)
            .target("user", user.id)
            .context(ctx),
    )
    .await?;
    kivanta_outbox::enqueue(
        &mut *tx,
        NewEvent {
            topic: topics::USER_REGISTERED,
            aggregate_type: "user",
            aggregate_id: user.id,
            organization_id: None,
            payload: json!({ "user_id": user.id }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(user)
}

#[derive(sqlx::FromRow)]
struct CredentialRow {
    id: Uuid,
    password_hash: String,
    status: UserStatus,
}

/// Verifies credentials. Returns `Unauthenticated` for unknown email, wrong password
/// or a non-active account, without revealing which one.
pub async fn verify_credentials(
    pool: &PgPool,
    input: &LoginInput,
    ctx: &RequestContext,
) -> Result<User> {
    let email = normalize_email(&input.email);
    let row = sqlx::query_as::<_, CredentialRow>(
        "SELECT id, password_hash, status FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(pool)
    .await?;

    let (user_id, ok) = match &row {
        Some(r) => (
            Some(r.id),
            password::verify_password(&input.password, &r.password_hash),
        ),
        None => {
            // Equalise timing for unknown emails.
            let _ = password::verify_password(&input.password, password::dummy_hash());
            (None, false)
        }
    };
    let active = row.as_ref().is_some_and(|r| r.status == UserStatus::Active);

    if !(ok && active) {
        if let Some(id) = user_id {
            kivanta_audit::record(
                pool,
                &AuditEvent::by_user(id, actions::USER_LOGIN_FAILED)
                    .target("user", id)
                    .context(ctx),
            )
            .await?;
        }
        return Err(Error::Unauthenticated);
    }

    let id = user_id.ok_or(Error::Unauthenticated)?;
    let user = sqlx::query_as::<_, User>(&format!(
        "UPDATE users SET last_login_at = now() WHERE id = $1 RETURNING {USER_COLUMNS}"
    ))
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(user)
}

pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<User>> {
    Ok(
        sqlx::query_as::<_, User>(&format!("SELECT {USER_COLUMNS} FROM users WHERE id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?,
    )
}

/// Platform-wide listing for administrators. Callers must authorise first.
/// Control's user list: newest first, paged with `before`.
#[derive(Debug, Clone, Default, serde::Deserialize, utoipa::IntoParams)]
pub struct UserListFilter {
    /// Name, email or user id.
    pub search: Option<String>,
    pub status: Option<UserStatus>,
    /// Only users who signed up before this (the last row's `created_at`).
    pub before: Option<DateTime<Utc>>,
    /// 1–200, default 50.
    pub limit: Option<i64>,
    /// Deprecated: use `before`.
    pub offset: Option<i64>,
}

pub async fn list_all(pool: &PgPool, filter: &UserListFilter) -> Result<Vec<User>> {
    let search = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let pattern = search.map(kivanta_core::validation::like_pattern);
    Ok(sqlx::query_as::<_, User>(&format!(
        "SELECT {USER_COLUMNS} FROM users
          WHERE ($1::text IS NULL OR email ILIKE $2 OR full_name ILIKE $2 OR id::text = $1)
            AND ($3::text IS NULL OR status = $3)
            AND ($4::timestamptz IS NULL OR created_at < $4)
          ORDER BY created_at DESC LIMIT $5 OFFSET $6"
    ))
    .bind(search)
    .bind(pattern)
    .bind(filter.status)
    .bind(filter.before)
    .bind(filter.limit.unwrap_or(50).clamp(1, 200))
    .bind(filter.offset.unwrap_or(0).max(0))
    .fetch_all(pool)
    .await?)
}
