//! Webhook endpoints: where a project's payment events are sent, per environment.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_projects::Environment;
use kivanta_webhooks::SecretsKey;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::engine::ensure_project;

/// Most endpoints a project may have per environment.
const MAX_ENDPOINTS: i64 = 5;

text_enum! {
    pub enum EndpointStatus {
        Active => "active",
        Disabled => "disabled",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct WebhookEndpoint {
    pub id: Uuid,
    pub project_id: Uuid,
    pub environment: Environment,
    pub url: String,
    pub status: EndpointStatus,
    pub created_at: DateTime<Utc>,
    /// When the signing secret was last rotated; `null` if never.
    pub secret_rotated_at: Option<DateTime<Utc>>,
    /// While set, the previous secret still signs deliveries alongside the new one.
    pub previous_secret_expires_at: Option<DateTime<Utc>>,
}

const COLUMNS: &str = "id, project_id, environment, url, status, created_at, secret_rotated_at,
    CASE WHEN previous_secret_expires_at > now() THEN previous_secret_expires_at END
        AS previous_secret_expires_at";

/// Longest overlap a rotation may keep the previous secret signing.
pub const MAX_OVERLAP_HOURS: i64 = 72;

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct RotateSecretInput {
    /// How long the previous secret keeps signing alongside the new one, 0 to 72
    /// hours. 0 stops it at once (use it when the old secret has leaked).
    #[schema(minimum = 0, maximum = 72)]
    pub previous_secret_valid_hours: i64,
}

/// Returned once by a rotation. The new `secret` is not shown again.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RotatedSecret {
    pub endpoint: WebhookEndpoint,
    pub secret: String,
}

fn seal(key: &SecretsKey, endpoint_id: Uuid, secret: &str) -> Result<Vec<u8>> {
    key.seal(endpoint_id.as_bytes(), secret)
        .map_err(Error::internal)
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateEndpointInput {
    /// Must use https.
    pub url: String,
    pub environment: Environment,
}

/// Returned once at creation. The `secret` signs every delivery and is not shown again.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CreatedEndpoint {
    pub endpoint: WebhookEndpoint,
    pub secret: String,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct EndpointStatusInput {
    pub status: EndpointStatus,
}

fn validate_url(url: &str) -> Result<()> {
    let ok = url.len() <= 2000
        && url
            .strip_prefix("https://")
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .is_some_and(|host| !host.is_empty() && !host.contains('@') && !host.contains(' '));
    if ok {
        Ok(())
    } else {
        Err(Error::validation("url", "must be an https URL"))
    }
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    key: &SecretsKey,
    project_id: Uuid,
    input: CreateEndpointInput,
    ctx: &RequestContext,
) -> Result<CreatedEndpoint> {
    access.require(Permission::WebhooksManage)?;
    let url = input.url.trim().to_owned();
    validate_url(&url)?;
    ensure_project(pool, access, project_id).await?;
    crate::plan_limits::check(
        pool,
        access.organization_id,
        crate::plan_limits::Limit::WebhookEndpoints,
    )
    .await?;
    let mut tx = pool.begin().await?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM webhook_endpoints
          WHERE project_id = $1 AND environment = $2 AND status = 'active'",
    )
    .bind(project_id)
    .bind(input.environment)
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_ENDPOINTS {
        return Err(Error::Conflict(format!(
            "a project can have at most {MAX_ENDPOINTS} active endpoints per environment"
        )));
    }
    let secret = kivanta_webhooks::generate_secret();
    let id = Uuid::now_v7();
    let sealed = seal(key, id, &secret)?;
    let endpoint = sqlx::query_as::<_, WebhookEndpoint>(&format!(
        "INSERT INTO webhook_endpoints (id, organization_id, project_id, environment, url, secret_sealed, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(access.organization_id)
    .bind(project_id)
    .bind(input.environment)
    .bind(&url)
    .bind(&sealed)
    .bind(access.user_id)
    .fetch_one(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::WEBHOOK_ENDPOINT_CREATED)
            .organization(access.organization_id)
            .target("webhook_endpoint", endpoint.id)
            .context(ctx)
            .metadata(json!({ "project_id": project_id, "environment": endpoint.environment, "url": url })),
    )
    .await?;
    tx.commit().await?;
    Ok(CreatedEndpoint { endpoint, secret })
}

pub async fn list(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
) -> Result<Vec<WebhookEndpoint>> {
    access.require(Permission::WebhooksRead)?;
    ensure_project(pool, access, project_id).await?;
    Ok(sqlx::query_as::<_, WebhookEndpoint>(&format!(
        "SELECT {COLUMNS} FROM webhook_endpoints WHERE project_id = $1 ORDER BY created_at"
    ))
    .bind(project_id)
    .fetch_all(pool)
    .await?)
}

/// Disables or re-enables an endpoint. Disabled endpoints receive no new events.
pub async fn set_status(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    endpoint_id: Uuid,
    input: EndpointStatusInput,
    ctx: &RequestContext,
) -> Result<WebhookEndpoint> {
    access.require(Permission::WebhooksManage)?;
    if input.status == EndpointStatus::Active {
        crate::plan_limits::check(
            pool,
            access.organization_id,
            crate::plan_limits::Limit::WebhookEndpoints,
        )
        .await?;
    }
    let mut tx = pool.begin().await?;
    let endpoint = sqlx::query_as::<_, WebhookEndpoint>(&format!(
        "UPDATE webhook_endpoints SET status = $4
          WHERE id = $1 AND project_id = $2 AND organization_id = $3 AND status <> $4
        RETURNING {COLUMNS}"
    ))
    .bind(endpoint_id)
    .bind(project_id)
    .bind(access.organization_id)
    .bind(input.status)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("webhook endpoint"))?;
    let action = match input.status {
        EndpointStatus::Active => actions::WEBHOOK_ENDPOINT_ENABLED,
        EndpointStatus::Disabled => actions::WEBHOOK_ENDPOINT_DISABLED,
    };
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, action)
            .organization(access.organization_id)
            .target("webhook_endpoint", endpoint.id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(endpoint)
}

/// Replaces an endpoint's signing secret. The previous one keeps signing next to
/// the new one for `previous_secret_valid_hours`, so receivers can switch without
/// rejecting events. Rotating again during an overlap ends the earlier overlap:
/// only the secret being replaced is kept.
pub async fn rotate_secret(
    pool: &PgPool,
    access: &MembershipAccess,
    key: &SecretsKey,
    project_id: Uuid,
    endpoint_id: Uuid,
    input: RotateSecretInput,
    ctx: &RequestContext,
) -> Result<RotatedSecret> {
    access.require(Permission::WebhooksManage)?;
    let hours = input.previous_secret_valid_hours;
    if !(0..=MAX_OVERLAP_HOURS).contains(&hours) {
        return Err(Error::validation(
            "previous_secret_valid_hours",
            "must be between 0 and 72",
        ));
    }
    ensure_project(pool, access, project_id).await?;
    let mut tx = pool.begin().await?;
    let current: Option<(Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT secret, secret_sealed FROM webhook_endpoints
          WHERE id = $1 AND project_id = $2 AND organization_id = $3 FOR UPDATE",
    )
    .bind(endpoint_id)
    .bind(project_id)
    .bind(access.organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (clear, sealed) = current.ok_or(Error::NotFound("webhook endpoint"))?;
    let previous = match (sealed, clear) {
        _ if hours == 0 => None,
        (Some(sealed), _) => Some(sealed),
        (None, Some(clear)) => Some(seal(key, endpoint_id, &clear)?),
        (None, None) => None,
    };
    let secret = kivanta_webhooks::generate_secret();
    let new_sealed = seal(key, endpoint_id, &secret)?;
    let endpoint = sqlx::query_as::<_, WebhookEndpoint>(&format!(
        "UPDATE webhook_endpoints
            SET secret = NULL, secret_sealed = $2, secret_rotated_at = now(),
                previous_secret_sealed = $3,
                previous_secret_expires_at = CASE WHEN $3::bytea IS NULL THEN NULL
                    ELSE now() + make_interval(hours => $4::int) END
          WHERE id = $1
        RETURNING {COLUMNS}"
    ))
    .bind(endpoint_id)
    .bind(&new_sealed)
    .bind(previous.as_deref())
    .bind(i32::try_from(hours).unwrap_or(0))
    .fetch_one(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::WEBHOOK_ENDPOINT_SECRET_ROTATED)
            .organization(access.organization_id)
            .target("webhook_endpoint", endpoint.id)
            .context(ctx)
            .metadata(json!({
                "project_id": project_id,
                "previous_secret_valid_hours": hours,
            })),
    )
    .await?;
    tx.commit().await?;
    Ok(RotatedSecret { endpoint, secret })
}

/// Encrypts any secret still stored in clear (endpoints created before secrets
/// were encrypted) and empties the clear column. Safe to run repeatedly.
pub async fn seal_legacy_secrets(pool: &PgPool, key: &SecretsKey) -> Result<u64> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, secret FROM webhook_endpoints WHERE secret IS NOT NULL AND secret_sealed IS NULL",
    )
    .fetch_all(pool)
    .await?;
    let mut sealed_count = 0;
    for (id, clear) in rows {
        let sealed = seal(key, id, &clear)?;
        sealed_count += sqlx::query(
            "UPDATE webhook_endpoints SET secret_sealed = $2, secret = NULL
              WHERE id = $1 AND secret_sealed IS NULL",
        )
        .bind(id)
        .bind(&sealed)
        .execute(pool)
        .await?
        .rows_affected();
    }
    Ok(sealed_count)
}

#[cfg(test)]
mod tests {
    use super::validate_url;

    #[test]
    fn urls_must_be_https() {
        assert!(validate_url("https://example.com/hooks/kivanta").is_ok());
        for bad in [
            "http://example.com",
            "https://",
            "https://user@evil.com",
            "ftp://x",
        ] {
            assert!(validate_url(bad).is_err(), "{bad}");
        }
    }
}
