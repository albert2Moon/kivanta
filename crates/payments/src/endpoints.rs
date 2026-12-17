//! Webhook endpoints: where a project's payment events are sent, per environment.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_projects::Environment;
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
}

const COLUMNS: &str = "id, project_id, environment, url, status, created_at";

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
    project_id: Uuid,
    input: CreateEndpointInput,
    ctx: &RequestContext,
) -> Result<CreatedEndpoint> {
    access.require(Permission::WebhooksManage)?;
    let url = input.url.trim().to_owned();
    validate_url(&url)?;
    ensure_project(pool, access, project_id).await?;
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
    let endpoint = sqlx::query_as::<_, WebhookEndpoint>(&format!(
        "INSERT INTO webhook_endpoints (id, organization_id, project_id, environment, url, secret, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(access.organization_id)
    .bind(project_id)
    .bind(input.environment)
    .bind(&url)
    .bind(&secret)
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
