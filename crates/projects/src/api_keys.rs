//! API credentials.
//!
//! Format: `kv_test_<43 chars>` (sandbox) or `kv_live_<43 chars>` (live). The
//! full secret is returned exactly once at creation; only its SHA-256 hash and a
//! short display prefix are stored.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, validation::Validator};
use kivanta_identity::token;
use kivanta_outbox::{NewEvent, topics};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::Environment;

pub const SANDBOX_PREFIX: &str = "kv_test_";
pub const LIVE_PREFIX: &str = "kv_live_";
const DISPLAY_PREFIX_CHARS: usize = 16;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiKey {
    pub id: Uuid,
    pub project_id: Uuid,
    pub environment: Environment,
    pub name: String,
    /// Non-secret leading characters, for recognising the key.
    pub key_prefix: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

const KEY_COLUMNS: &str = "id, project_id, environment, name, key_prefix, scopes, created_at, \
                           last_used_at, expires_at, revoked_at";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateApiKeyInput {
    pub name: String,
    pub environment: Environment,
}

/// Returned once at creation. `secret` is never retrievable again.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CreatedApiKey {
    pub api_key: ApiKey,
    pub secret: String,
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    input: CreateApiKeyInput,
    ctx: &RequestContext,
) -> Result<CreatedApiKey> {
    access.require(Permission::ApiKeysManage)?;
    Validator::new()
        .length("name", &input.name, 1, 80)
        .finish()?;

    let mut tx = pool.begin().await?;
    // Lock the project row so live-access state cannot change mid-creation.
    let row: Option<(Option<DateTime<Utc>>, String)> = sqlx::query_as(
        "SELECT p.live_enabled_at, o.verification_status
           FROM projects p JOIN organizations o ON o.id = p.organization_id
          WHERE p.id = $1 AND p.organization_id = $2 AND p.status = 'active'
          FOR UPDATE OF p",
    )
    .bind(project_id)
    .bind(access.organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (live_enabled_at, verification_status) = row.ok_or(Error::NotFound("project"))?;

    if input.environment == Environment::Live
        && (verification_status != "verified" || live_enabled_at.is_none())
    {
        return Err(Error::PreconditionFailed(
            "live credentials require a verified organization with live access enabled".into(),
        ));
    }

    let prefix = match input.environment {
        Environment::Sandbox => SANDBOX_PREFIX,
        Environment::Live => LIVE_PREFIX,
    };
    let secret = token::generate(prefix);
    let key = sqlx::query_as::<_, ApiKey>(&format!(
        "INSERT INTO api_credentials
            (id, project_id, organization_id, environment, name, key_prefix, secret_hash, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING {KEY_COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(project_id)
    .bind(access.organization_id)
    .bind(input.environment)
    .bind(input.name.trim())
    .bind(&secret[..DISPLAY_PREFIX_CHARS])
    .bind(token::hash(&secret))
    .bind(access.user_id)
    .fetch_one(&mut *tx)
    .await?;

    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::API_KEY_CREATED)
            .organization(access.organization_id)
            .target("api_credential", key.id)
            .context(ctx)
            .metadata(json!({ "project_id": project_id, "environment": key.environment, "key_prefix": key.key_prefix })),
    )
    .await?;
    kivanta_outbox::enqueue(
        &mut *tx,
        NewEvent {
            topic: topics::API_KEY_CREATED,
            aggregate_type: "api_credential",
            aggregate_id: key.id,
            organization_id: Some(access.organization_id),
            payload: json!({
                "project_id": project_id,
                "environment": key.environment,
                "by_user_id": access.user_id,
                "ip_address": ctx.ip_address,
                "user_agent": ctx.user_agent.as_deref().map(|ua| ua.chars().take(300).collect::<String>()),
            }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(CreatedApiKey {
        api_key: key,
        secret,
    })
}

/// Everything the "new API key" security email needs.
#[derive(Debug, Clone)]
pub struct CreatedEmail {
    pub organization_name: String,
    pub project_name: String,
    pub key_name: String,
    pub key_prefix: String,
    pub environment: Environment,
    /// Active members who can manage API keys: `(email, full name)`.
    pub recipients: Vec<(String, String)>,
}

pub async fn created_email(pool: &PgPool, id: Uuid) -> Result<Option<CreatedEmail>> {
    let row: Option<(Uuid, String, String, String, String, Environment)> = sqlx::query_as(
        "SELECT o.id, o.name, p.name, k.name, k.key_prefix, k.environment
           FROM api_credentials k JOIN projects p ON p.id = k.project_id
           JOIN organizations o ON o.id = k.organization_id
          WHERE k.id = $1 AND k.revoked_at IS NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((org_id, organization_name, project_name, key_name, key_prefix, environment)) = row
    else {
        return Ok(None);
    };
    let recipients = sqlx::query_as(
        "SELECT DISTINCT u.email, u.full_name FROM organization_members m
           JOIN users u ON u.id = m.user_id
           JOIN role_permissions rp ON rp.role_id = m.role_id
          WHERE m.organization_id = $1 AND m.status = 'active' AND u.status = 'active'
            AND rp.permission_key = 'api_keys.manage'",
    )
    .bind(org_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(CreatedEmail {
        organization_name,
        project_name,
        key_name,
        key_prefix,
        environment,
        recipients,
    }))
}

pub async fn list(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
) -> Result<Vec<ApiKey>> {
    access.require(Permission::ApiKeysRead)?;
    Ok(sqlx::query_as::<_, ApiKey>(&format!(
        "SELECT {KEY_COLUMNS} FROM api_credentials
          WHERE project_id = $1 AND organization_id = $2
          ORDER BY created_at DESC"
    ))
    .bind(project_id)
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

pub async fn revoke(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    key_id: Uuid,
    ctx: &RequestContext,
) -> Result<ApiKey> {
    access.require(Permission::ApiKeysManage)?;
    let mut tx = pool.begin().await?;
    let key = sqlx::query_as::<_, ApiKey>(&format!(
        "UPDATE api_credentials SET revoked_at = now(), revoked_by = $4
          WHERE id = $1 AND project_id = $2 AND organization_id = $3 AND revoked_at IS NULL
        RETURNING {KEY_COLUMNS}"
    ))
    .bind(key_id)
    .bind(project_id)
    .bind(access.organization_id)
    .bind(access.user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("api key"))?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::API_KEY_REVOKED)
            .organization(access.organization_id)
            .target("api_credential", key.id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(key)
}

/// The identity carried by a valid API key.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiKeyPrincipal {
    pub credential_id: Uuid,
    pub project_id: Uuid,
    pub organization_id: Uuid,
    pub environment: Environment,
    pub scopes: Vec<String>,
}

/// Returns true if the token has the shape of an API key (cheap pre-check).
pub fn looks_like_api_key(presented: &str) -> bool {
    presented.starts_with(SANDBOX_PREFIX) || presented.starts_with(LIVE_PREFIX)
}

/// Resolves a presented secret key. Revoked, expired, or archived-project keys and
/// keys of suspended/deleted organizations are rejected.
pub async fn authenticate(pool: &PgPool, presented: &str) -> Result<Option<ApiKeyPrincipal>> {
    if !looks_like_api_key(presented) {
        return Ok(None);
    }
    Ok(sqlx::query_as::<_, ApiKeyPrincipal>(
        "UPDATE api_credentials c
            SET last_used_at = now()
           FROM projects p, organizations o
          WHERE c.secret_hash = $1
            AND p.id = c.project_id AND o.id = c.organization_id
            AND c.revoked_at IS NULL
            AND (c.expires_at IS NULL OR c.expires_at > now())
            AND p.status = 'active' AND o.status = 'active' AND o.deleted_at IS NULL
            AND (c.environment = 'sandbox' OR p.live_enabled_at IS NOT NULL)
        RETURNING c.id AS credential_id, c.project_id, c.organization_id, c.environment, c.scopes",
    )
    .bind(token::hash(presented))
    .fetch_optional(pool)
    .await?)
}
