//! Webhook delivery queue.
//!
//! A terminal payment change inserts one delivery per active endpoint of the
//! payment's project and environment, in the same transaction. The worker claims
//! due deliveries, POSTs the signed payload and records the result. Failed
//! attempts back off (1m, 5m, 30m, 2h, 6h, 12h, 24h); after the last one the
//! delivery is `failed`. Receivers deduplicate on the event `id`.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::{Error, Result, text_enum};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{PaymentStatus, engine::PaymentRow};

/// Delay before attempt n+1, after attempt n failed. The last entry ends retries.
const BACKOFF_SECS: [i64; 7] = [60, 300, 1800, 7200, 21_600, 43_200, 86_400];
pub const MAX_ATTEMPTS: i32 = BACKOFF_SECS.len() as i32 + 1;

text_enum! {
    pub enum DeliveryStatus {
        Pending => "pending",
        Delivered => "delivered",
        Failed => "failed",
    }
}

pub(crate) async fn enqueue_for_payment(conn: &mut PgConnection, row: &PaymentRow) -> Result<()> {
    let event_type = match row.status {
        PaymentStatus::Succeeded => "payment.succeeded",
        PaymentStatus::Failed => "payment.failed",
        PaymentStatus::Expired => "payment.expired",
        PaymentStatus::Cancelled => "payment.cancelled",
        _ => return Ok(()),
    };
    let endpoints: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM webhook_endpoints
          WHERE project_id = $1 AND environment = $2 AND status = 'active'",
    )
    .bind(row.project_id)
    .bind(row.environment)
    .fetch_all(&mut *conn)
    .await?;
    for endpoint_id in endpoints {
        let id = Uuid::now_v7();
        let payload = json!({
            "id": id,
            "type": event_type,
            "created_at": Utc::now(),
            "data": row.view(),
        });
        sqlx::query(
            "INSERT INTO webhook_deliveries (id, endpoint_id, organization_id, payment_id, event_type, payload)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(endpoint_id)
        .bind(row.organization_id)
        .bind(row.id)
        .bind(event_type)
        .bind(&payload)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// `refund.succeeded` / `refund.failed` for a refund of an API payment, to
/// the payment's project endpoints. Business payments have no endpoints.
pub(crate) async fn enqueue_for_refund(
    conn: &mut PgConnection,
    refund_id: Uuid,
    event_type: &str,
) -> Result<()> {
    let target: Option<(Uuid, Uuid, Option<Uuid>, kivanta_projects::Environment)> = sqlx::query_as(
        "SELECT r.payment_id, r.organization_id, p.project_id, r.environment
           FROM refunds r JOIN payments p ON p.id = r.payment_id WHERE r.id = $1",
    )
    .bind(refund_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((payment_id, organization_id, Some(project_id), environment)) = target else {
        return Ok(());
    };
    let data: Value = sqlx::query_scalar(
        "SELECT json_build_object(
                'id', id, 'payment_id', payment_id,
                'amount', json_build_object('amount_minor', amount_minor, 'currency', 'UGX'),
                'network_fee', json_build_object('amount_minor', mtn_fee_minor, 'currency', 'UGX'),
                'status', status, 'reason', reason, 'failure_reason', failure_reason,
                'provider_reference', provider_reference,
                'created_at', created_at, 'completed_at', completed_at)
           FROM refunds WHERE id = $1",
    )
    .bind(refund_id)
    .fetch_one(&mut *conn)
    .await?;
    let endpoints: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM webhook_endpoints
          WHERE project_id = $1 AND environment = $2 AND status = 'active'",
    )
    .bind(project_id)
    .bind(environment)
    .fetch_all(&mut *conn)
    .await?;
    for endpoint_id in endpoints {
        let id = Uuid::now_v7();
        let payload = json!({
            "id": id,
            "type": event_type,
            "created_at": Utc::now(),
            "data": data,
        });
        sqlx::query(
            "INSERT INTO webhook_deliveries (id, endpoint_id, organization_id, payment_id, refund_id,
                    event_type, payload)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(endpoint_id)
        .bind(organization_id)
        .bind(payment_id)
        .bind(refund_id)
        .bind(event_type)
        .bind(&payload)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// A delivery ready to send, with its endpoint's URL and sealed signing secrets.
#[derive(Clone, sqlx::FromRow)]
pub struct DueDelivery {
    pub id: Uuid,
    pub endpoint_id: Uuid,
    pub url: String,
    /// Only for endpoints not yet migrated to sealed secrets.
    pub legacy_secret: Option<String>,
    pub secret_sealed: Option<Vec<u8>>,
    /// Set only while a rotation overlap is running.
    pub previous_secret_sealed: Option<Vec<u8>>,
    pub payload: Value,
    /// Attempt number of this send (1 for the first).
    pub attempts: i32,
}

impl std::fmt::Debug for DueDelivery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DueDelivery")
            .field("id", &self.id)
            .field("endpoint_id", &self.endpoint_id)
            .field("attempts", &self.attempts)
            .finish_non_exhaustive()
    }
}

impl DueDelivery {
    /// The secrets that sign this delivery: the current one, then the previous
    /// one while its rotation overlap lasts.
    pub fn signing_secrets(
        &self,
        key: &kivanta_webhooks::SecretsKey,
    ) -> std::result::Result<Vec<String>, kivanta_webhooks::SealError> {
        let aad = self.endpoint_id.as_bytes();
        let mut secrets = Vec::with_capacity(2);
        match (&self.secret_sealed, &self.legacy_secret) {
            (Some(sealed), _) => secrets.push(key.open(aad, sealed)?),
            (None, Some(clear)) => secrets.push(clear.clone()),
            (None, None) => return Err(kivanta_webhooks::SealError::Open),
        }
        if let Some(previous) = &self.previous_secret_sealed {
            secrets.push(key.open(aad, previous)?);
        }
        Ok(secrets)
    }
}

/// Claims due deliveries for two minutes, so other workers skip them.
pub async fn claim_due(pool: &PgPool, batch: i64) -> Result<Vec<DueDelivery>> {
    Ok(sqlx::query_as::<_, DueDelivery>(
        "WITH due AS (
            SELECT d.id FROM webhook_deliveries d
             WHERE d.status = 'pending' AND d.next_attempt_at <= now()
               AND (d.locked_until IS NULL OR d.locked_until < now())
             ORDER BY d.next_attempt_at LIMIT $1
             FOR UPDATE SKIP LOCKED)
         UPDATE webhook_deliveries d
            SET locked_until = now() + interval '2 minutes', attempts = d.attempts + 1
           FROM due, webhook_endpoints e
          WHERE d.id = due.id AND e.id = d.endpoint_id
        RETURNING d.id, e.id AS endpoint_id, e.url, e.secret AS legacy_secret, e.secret_sealed,
                  CASE WHEN e.previous_secret_expires_at > now() THEN e.previous_secret_sealed END
                      AS previous_secret_sealed,
                  d.payload, d.attempts",
    )
    .bind(batch)
    .fetch_all(pool)
    .await?)
}

pub async fn mark_delivered(pool: &PgPool, id: Uuid, status_code: u16) -> Result<()> {
    sqlx::query(
        "UPDATE webhook_deliveries
            SET status = 'delivered', delivered_at = now(), last_status_code = $2,
                last_error = NULL, locked_until = NULL
          WHERE id = $1",
    )
    .bind(id)
    .bind(i32::from(status_code))
    .execute(pool)
    .await?;
    Ok(())
}

/// Records a failed attempt; schedules the next one or gives up.
pub async fn mark_attempt_failed(
    pool: &PgPool,
    delivery: &DueDelivery,
    status_code: Option<u16>,
    error: &str,
) -> Result<()> {
    let next = BACKOFF_SECS.get(usize::try_from(delivery.attempts - 1).unwrap_or(0));
    sqlx::query(
        "UPDATE webhook_deliveries
            SET status = CASE WHEN $2::bigint IS NULL THEN 'failed' ELSE 'pending' END,
                next_attempt_at = now() + make_interval(secs => COALESCE($2::bigint, 0)::double precision),
                last_status_code = $3, last_error = left($4, 500), locked_until = NULL
          WHERE id = $1",
    )
    .bind(delivery.id)
    .bind(next.copied())
    .bind(status_code.map(i32::from))
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Delivery {
    pub id: Uuid,
    pub payment_id: Uuid,
    pub event_type: String,
    pub status: DeliveryStatus,
    pub attempts: i32,
    pub last_status_code: Option<i32>,
    pub last_error: Option<String>,
    pub next_attempt_at: DateTime<Utc>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Dashboard: the latest deliveries to one endpoint.
pub async fn list_for_endpoint(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    endpoint_id: Uuid,
) -> Result<Vec<Delivery>> {
    access.require(Permission::WebhooksRead)?;
    let owned: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM webhook_endpoints WHERE id = $1 AND project_id = $2 AND organization_id = $3",
    )
    .bind(endpoint_id)
    .bind(project_id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?;
    owned.ok_or(Error::NotFound("webhook endpoint"))?;
    Ok(sqlx::query_as::<_, Delivery>(
        "SELECT id, payment_id, event_type, status, attempts, last_status_code, last_error,
                next_attempt_at, delivered_at, created_at
           FROM webhook_deliveries WHERE endpoint_id = $1
          ORDER BY created_at DESC LIMIT 100",
    )
    .bind(endpoint_id)
    .fetch_all(pool)
    .await?)
}
