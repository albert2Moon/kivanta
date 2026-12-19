//! Alerts to Kivanta staff about money that needs a person: a reconciliation
//! mismatch (payouts paused), or a payout or refund the network could not
//! confirm after every retry (`review`).
//!
//! Each alert is an outbox event written in the same transaction as the change
//! it reports, so an alert is never lost and never sent for a change that rolled
//! back. The worker emails every active super admin, and for live alerts also
//! texts those who set an alert phone in Control → Staff.

use kivanta_core::Result;
use kivanta_outbox::{NewEvent, topics};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Alert {
    /// `reconciliation_mismatch`, `payout_review` or `refund_review`.
    pub kind: String,
    pub environment: Environment,
    pub title: String,
    pub detail: String,
    /// Control page to open, e.g. `/admin/payouts`.
    pub path: String,
}

/// Queues `alert` in the caller's transaction.
pub async fn raise(
    conn: &mut PgConnection,
    aggregate_type: &'static str,
    aggregate_id: Uuid,
    organization_id: Option<Uuid>,
    alert: &Alert,
) -> Result<()> {
    kivanta_outbox::enqueue(
        &mut *conn,
        NewEvent {
            topic: topics::STAFF_ALERT,
            aggregate_type,
            aggregate_id,
            organization_id,
            payload: serde_json::to_value(alert).map_err(kivanta_core::Error::internal)?,
        },
    )
    .await?;
    Ok(())
}

/// Who an alert goes to.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Recipient {
    pub email: String,
    pub full_name: String,
    /// Gets live alerts by SMS too (`2567XXXXXXXX`).
    pub alert_phone: Option<String>,
}

/// Active super admins.
pub async fn recipients(pool: &PgPool) -> Result<Vec<Recipient>> {
    Ok(sqlx::query_as(
        "SELECT DISTINCT u.email, u.full_name, u.alert_phone FROM users u
           JOIN platform_role_assignments a ON a.user_id = u.id
           JOIN roles r ON r.id = a.role_id
          WHERE r.key = 'platform_super_admin' AND u.status = 'active'
          ORDER BY u.email",
    )
    .fetch_all(pool)
    .await?)
}
