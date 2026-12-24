//! Transactional outbox.
//!
//! Producers call [`enqueue`] inside the same database transaction as the state
//! change that caused the event, so an event exists if and only if the change was
//! committed. The worker claims due events with `FOR UPDATE SKIP LOCKED` (safe with
//! many worker replicas), runs the handler for the topic, and either completes the
//! event or schedules a retry with exponential backoff. Events that exhaust their
//! attempts become `dead` and need operator attention.
//!
//! Delivery is **at least once**: handlers must be idempotent.

use std::time::Duration;

use chrono::{DateTime, Utc};
use kivanta_core::Result;
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// Known topics. Format: `<domain>.<aggregate>.<event>`.
pub mod topics {
    pub const USER_REGISTERED: &str = "identity.user.registered";
    pub const EMAIL_VERIFICATION_REQUESTED: &str = "identity.email_verification.requested";
    pub const PASSWORD_RESET_REQUESTED: &str = "identity.password_reset.requested";
    /// Send the two confirmation emails for an email change. Payload: `{ "email_change_id": … }`.
    pub const EMAIL_CHANGE_REQUESTED: &str = "identity.email_change.requested";
    /// A security alert email to a user (new-device sign-in, password change).
    /// Payload: `{ "user_id", "kind", "at", "ip_address", "user_agent" }`.
    pub const SECURITY_ALERT: &str = "identity.security_alert";
    pub const ORGANIZATION_CREATED: &str = "organizations.organization.created";
    /// An owner started requiring two-factor; members without it are emailed.
    /// Payload: `{ "organization_id": … }`.
    pub const ORGANIZATION_MFA_REQUIRED: &str = "organizations.organization.mfa_required";
    pub const API_KEY_CREATED: &str = "projects.api_key.created";
    /// Send (or resend) an invitation email. Payload: `{ "invitation_id": … }`.
    pub const INVITATION_SEND_REQUESTED: &str = "organizations.invitation.send_requested";
    /// Send (or resend) a staff invitation email. Payload: `{ "invitation_id": … }`.
    pub const STAFF_INVITATION_SEND_REQUESTED: &str = "control.staff_invitation.send_requested";
    /// A verification was approved or rejected. Payload: `{ "verification_id": … }`.
    pub const VERIFICATION_DECIDED: &str = "organizations.verification.decided";
    /// Email about an unpaid Kivanta invoice. Payload: `{ "invoice_id": …, "kind": … }`.
    pub const BILLING_REMINDER_DUE: &str = "billing.invoice.reminder_due";
    /// A payout number was set or changed. Payload: `{ "payout_account_id": … }`.
    pub const PAYOUT_ACCOUNT_CHANGED: &str = "payouts.payout_account.changed";
    /// A payout reached a final state (paid or refused); owners are emailed.
    pub const PAYOUT_FINISHED: &str = "payouts.payout.finished";
    /// A refund is waiting for approval; the other owners and admins are
    /// emailed. Payload: `{ "refund_id": … }`.
    pub const REFUND_APPROVAL_NEEDED: &str = "payments.refund.approval_needed";
    /// A Control item was assigned to a staff member by someone else; they are
    /// emailed. Payload: `{ "target_type", "target_id", "assigned_to" }`.
    pub const WORK_ASSIGNED: &str = "control.work.assigned";
    /// Something about money needs Kivanta staff (see `kivanta_payments::alerts`).
    /// Build a data export ZIP, then email the person it is ready.
    pub const EXPORT_REQUESTED: &str = "exports.export.requested";
    /// Confirm to a person that their account was closed (sent to the old address).
    pub const ACCOUNT_CLOSED: &str = "identity.account.closed";
    pub const STAFF_ALERT: &str = "control.alert.raised";
}

#[derive(Debug, Clone)]
pub struct NewEvent {
    pub topic: &'static str,
    pub aggregate_type: &'static str,
    pub aggregate_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub payload: Value,
}

/// Inserts an event. Pass the open transaction of the originating change.
pub async fn enqueue<'e, E>(executor: E, event: NewEvent) -> Result<Uuid>
where
    E: sqlx::PgExecutor<'e>,
{
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO outbox_events (id, topic, aggregate_type, aggregate_id, organization_id, payload)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(event.topic)
    .bind(event.aggregate_type)
    .bind(event.aggregate_id)
    .bind(event.organization_id)
    .bind(&event.payload)
    .execute(executor)
    .await?;
    Ok(id)
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ClaimedEvent {
    pub id: Uuid,
    pub topic: String,
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub payload: Value,
    /// Attempt number of this delivery (1 for the first).
    pub attempts: i32,
    pub max_attempts: i32,
    pub created_at: DateTime<Utc>,
}

/// Claims up to `batch` due events for `worker_id`. Events stuck in `processing`
/// for longer than `lease` (e.g. after a crash) are reclaimed.
pub async fn claim_batch(
    pool: &PgPool,
    worker_id: &str,
    batch: i64,
    lease: Duration,
) -> Result<Vec<ClaimedEvent>> {
    let events = sqlx::query_as::<_, ClaimedEvent>(
        "UPDATE outbox_events
            SET status = 'processing', locked_at = now(), locked_by = $1, attempts = attempts + 1
          WHERE id IN (
                SELECT id FROM outbox_events
                 WHERE (status = 'pending' AND available_at <= now())
                    OR (status = 'processing' AND locked_at < now() - make_interval(secs => $3))
                 ORDER BY available_at
                 LIMIT $2
                 FOR UPDATE SKIP LOCKED)
        RETURNING id, topic, aggregate_type, aggregate_id, organization_id, payload,
                  attempts, max_attempts, created_at",
    )
    .bind(worker_id)
    .bind(batch)
    .bind(lease.as_secs_f64())
    .fetch_all(pool)
    .await?;
    Ok(events)
}

/// Marks an event as delivered. Guarded by `locked_by` so a worker whose lease was
/// taken over cannot overwrite the new owner's state.
pub async fn mark_completed(pool: &PgPool, id: Uuid, worker_id: &str) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE outbox_events
            SET status = 'completed', processed_at = now(), locked_at = NULL, locked_by = NULL,
                last_error = NULL
          WHERE id = $1 AND locked_by = $2 AND status = 'processing'",
    )
    .bind(id)
    .bind(worker_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureOutcome {
    RetryScheduled {
        delay: Duration,
    },
    Dead,
    /// The lease was lost to another worker; nothing was changed.
    LeaseLost,
}

/// Records a failed attempt and schedules a retry, or marks the event dead.
/// `error` must not contain secrets; it is truncated to 2000 characters.
pub async fn mark_failed(
    pool: &PgPool,
    event: &ClaimedEvent,
    worker_id: &str,
    error: &str,
) -> Result<FailureOutcome> {
    let error: String = error.chars().take(2000).collect();
    let dead = event.attempts >= event.max_attempts;
    let delay = backoff_delay(event.attempts as u32);
    let result = sqlx::query(
        "UPDATE outbox_events
            SET status = CASE WHEN $3 THEN 'dead' ELSE 'pending' END,
                available_at = now() + make_interval(secs => $4),
                locked_at = NULL, locked_by = NULL, last_error = $5
          WHERE id = $1 AND locked_by = $2 AND status = 'processing'",
    )
    .bind(event.id)
    .bind(worker_id)
    .bind(dead)
    .bind(delay.as_secs_f64())
    .bind(error)
    .execute(pool)
    .await?;
    Ok(match (result.rows_affected(), dead) {
        (0, _) => FailureOutcome::LeaseLost,
        (_, true) => FailureOutcome::Dead,
        (_, false) => FailureOutcome::RetryScheduled { delay },
    })
}

/// Exponential backoff: 5s, 10s, 20s ... capped at one hour.
pub fn backoff_delay(attempt: u32) -> Duration {
    let exp = attempt.saturating_sub(1).min(16);
    let secs = 5u64.saturating_mul(1u64 << exp);
    Duration::from_secs(secs.min(3600))
}

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct OutboxStats {
    pub pending: i64,
    pub processing: i64,
    pub completed: i64,
    pub dead: i64,
}

pub async fn stats(pool: &PgPool) -> Result<OutboxStats> {
    let rows: Vec<(String, i64)> =
        sqlx::query_as("SELECT status, count(*) FROM outbox_events GROUP BY status")
            .fetch_all(pool)
            .await?;
    let mut stats = OutboxStats::default();
    for (status, count) in rows {
        match status.as_str() {
            "pending" => stats.pending = count,
            "processing" => stats.processing = count,
            "completed" => stats.completed = count,
            "dead" => stats.dead = count,
            _ => {}
        }
    }
    Ok(stats)
}

/// An event that exhausted its retries.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DeadEvent {
    pub id: Uuid,
    pub topic: String,
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub available_at: DateTime<Utc>,
}

pub async fn dead_events(pool: &PgPool, limit: i64) -> Result<Vec<DeadEvent>> {
    Ok(sqlx::query_as::<_, DeadEvent>(
        "SELECT id, topic, aggregate_type, aggregate_id, organization_id, attempts, last_error, created_at, available_at
           FROM outbox_events WHERE status = 'dead' ORDER BY created_at DESC LIMIT $1",
    )
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await?)
}

/// Puts a dead event back in the queue with a fresh set of attempts.
/// Returns false when the event isn't dead (already retried or unknown).
pub async fn retry(pool: &PgPool, id: Uuid) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE outbox_events SET status = 'pending', attempts = 0, available_at = now(), last_error = NULL
          WHERE id = $1 AND status = 'dead'",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Worker maintenance: deletes delivered events after 30 days and dead ones
/// after 90. Payloads can hold email and IP addresses, so they aren't kept.
pub async fn purge_processed(pool: &sqlx::PgPool) -> Result<u64> {
    Ok(sqlx::query(
        "DELETE FROM outbox_events
          WHERE (status = 'completed' AND COALESCE(processed_at, created_at) < now() - interval '30 days')
             OR (status = 'dead' AND COALESCE(processed_at, created_at) < now() - interval '90 days')",
    )
    .execute(pool)
    .await?
    .rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff_delay(1), Duration::from_secs(5));
        assert_eq!(backoff_delay(2), Duration::from_secs(10));
        assert_eq!(backoff_delay(4), Duration::from_secs(40));
        assert_eq!(backoff_delay(30), Duration::from_secs(3600));
        assert_eq!(backoff_delay(0), Duration::from_secs(5));
    }
}
