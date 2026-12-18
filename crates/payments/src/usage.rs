//! Daily usage per project for the developer Usage page, counted from stored
//! records: API requests (request logs), payments and messages.

use chrono::NaiveDate;
use kivanta_core::Result;
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct UsageQuery {
    /// 1–30 days back, default 30. Request logs are kept 30 days.
    pub days: Option<i32>,
    pub environment: Option<Environment>,
}

/// One day of one project. Dates are Kampala dates.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct UsageDay {
    pub day: NaiveDate,
    pub project_id: Uuid,
    pub project_name: String,
    pub requests: i64,
    pub failed_requests: i64,
    pub payments: i64,
    pub succeeded_payments: i64,
    /// UGX collected by succeeded payments.
    pub collected_minor: i64,
    pub messages: i64,
    pub credits_used: i64,
}

/// Days with any activity, newest first, for every project of the organisation.
pub async fn daily(
    pool: &PgPool,
    organization_id: Uuid,
    query: &UsageQuery,
) -> Result<Vec<UsageDay>> {
    Ok(sqlx::query_as(
        "WITH r AS (
            SELECT project_id, (created_at AT TIME ZONE 'Africa/Kampala')::date AS day,
                   COUNT(*) AS requests, COUNT(*) FILTER (WHERE status >= 400) AS failed_requests
              FROM api_request_logs
             WHERE organization_id = $1 AND created_at > now() - make_interval(days => $2)
               AND ($3::text IS NULL OR environment = $3)
             GROUP BY 1, 2),
         p AS (
            SELECT project_id, (created_at AT TIME ZONE 'Africa/Kampala')::date AS day,
                   COUNT(*) AS payments, COUNT(*) FILTER (WHERE status = 'succeeded') AS succeeded,
                   COALESCE(SUM(amount_minor) FILTER (WHERE status = 'succeeded'), 0) AS collected
              FROM payments
             WHERE organization_id = $1 AND project_id IS NOT NULL
               AND created_at > now() - make_interval(days => $2)
               AND ($3::text IS NULL OR environment = $3)
             GROUP BY 1, 2),
         m AS (
            SELECT project_id, (created_at AT TIME ZONE 'Africa/Kampala')::date AS day,
                   COUNT(*) AS messages,
                   COALESCE(SUM(credits) FILTER (WHERE status <> 'failed'), 0) AS credits
              FROM messages
             WHERE organization_id = $1 AND project_id IS NOT NULL
               AND created_at > now() - make_interval(days => $2)
               AND ($3::text IS NULL OR environment = $3)
             GROUP BY 1, 2),
         k AS (SELECT project_id, day FROM r UNION SELECT project_id, day FROM p
               UNION SELECT project_id, day FROM m)
         SELECT k.day, k.project_id, pr.name AS project_name,
                COALESCE(r.requests, 0)::bigint AS requests,
                COALESCE(r.failed_requests, 0)::bigint AS failed_requests,
                COALESCE(p.payments, 0)::bigint AS payments,
                COALESCE(p.succeeded, 0)::bigint AS succeeded_payments,
                COALESCE(p.collected, 0)::bigint AS collected_minor,
                COALESCE(m.messages, 0)::bigint AS messages,
                COALESCE(m.credits, 0)::bigint AS credits_used
           FROM k JOIN projects pr ON pr.id = k.project_id
      LEFT JOIN r ON r.project_id = k.project_id AND r.day = k.day
      LEFT JOIN p ON p.project_id = k.project_id AND p.day = k.day
      LEFT JOIN m ON m.project_id = k.project_id AND m.day = k.day
          ORDER BY k.day DESC, pr.name",
    )
    .bind(organization_id)
    .bind(query.days.unwrap_or(30).clamp(1, 30))
    .bind(query.environment)
    .fetch_all(pool)
    .await?)
}
