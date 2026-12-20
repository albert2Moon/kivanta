//! Requests made with API keys, for the developer's Request logs page.
//! Metadata only: method, route template, status, duration and request id.
//! No headers or bodies are stored, so secrets and personal data never are.

use chrono::{DateTime, Utc};
use kivanta_core::Result;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{Environment, api_keys::ApiKeyPrincipal};

pub struct NewRequestLog<'a> {
    pub principal: &'a ApiKeyPrincipal,
    pub method: &'a str,
    pub route: &'a str,
    pub status: u16,
    pub duration_ms: u32,
    pub request_id: Option<&'a str>,
}

pub async fn record(pool: &PgPool, log: NewRequestLog<'_>) -> Result<()> {
    sqlx::query(
        "INSERT INTO api_request_logs (id, organization_id, project_id, credential_id, environment,
                                       method, route, status, duration_ms, request_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(Uuid::now_v7())
    .bind(log.principal.organization_id)
    .bind(log.principal.project_id)
    .bind(log.principal.credential_id)
    .bind(log.principal.environment)
    .bind(log.method)
    .bind(log.route)
    .bind(i32::from(log.status))
    .bind(log.duration_ms as i32)
    .bind(log.request_id)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct RequestLogFilter {
    pub environment: Option<Environment>,
    /// `success` (2xx), `client_error` (4xx) or `server_error` (5xx).
    pub outcome: Option<String>,
    pub credential_id: Option<Uuid>,
    /// Exact request id (the `x-request-id` response header).
    pub request_id: Option<String>,
    /// 1–200, default 100.
    pub limit: Option<i64>,
    pub before: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RequestLog {
    pub id: Uuid,
    pub credential_id: Uuid,
    /// Name of the key used, if it still exists.
    pub key_name: Option<String>,
    /// Masked prefix of the key, e.g. `sk_test_ab12…`.
    pub key_prefix: Option<String>,
    pub environment: Environment,
    pub method: String,
    pub route: String,
    pub status: i32,
    pub duration_ms: i32,
    pub request_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// A project's logs within the last `retention_days` (the plan's; older ones
/// are hidden). The caller must have checked access to the project.
pub async fn list(
    pool: &PgPool,
    project_id: Uuid,
    filter: &RequestLogFilter,
    retention_days: i64,
) -> Result<Vec<RequestLog>> {
    let (min, max) = match filter.outcome.as_deref() {
        Some("success") => (200, 299),
        Some("client_error") => (400, 499),
        Some("server_error") => (500, 599),
        _ => (0, 999),
    };
    Ok(sqlx::query_as(
        "SELECT l.id, l.credential_id, c.name AS key_name, c.key_prefix AS key_prefix,
                l.environment, l.method, l.route, l.status, l.duration_ms, l.request_id, l.created_at
           FROM api_request_logs l
      LEFT JOIN api_credentials c ON c.id = l.credential_id
          WHERE l.project_id = $1
            AND ($2::text IS NULL OR l.environment = $2)
            AND l.status BETWEEN $3 AND $4
            AND ($5::uuid IS NULL OR l.credential_id = $5)
            AND ($6::text IS NULL OR l.request_id = $6)
            AND ($7::timestamptz IS NULL OR l.created_at < $7)
            AND l.created_at >= now() - make_interval(days => $9::int)
          ORDER BY l.created_at DESC LIMIT $8",
    )
    .bind(project_id)
    .bind(filter.environment)
    .bind(min)
    .bind(max)
    .bind(filter.credential_id)
    .bind(filter.request_id.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(filter.before)
    .bind(filter.limit.unwrap_or(100).clamp(1, 200))
    .bind(i32::try_from(retention_days).unwrap_or(i32::MAX))
    .fetch_all(pool)
    .await?)
}
