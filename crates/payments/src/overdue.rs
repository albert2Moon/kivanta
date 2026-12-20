//! Unpaid Kivanta invoices: reminder emails and the billing hold.
//!
//! The worker runs [`run`] hourly. For each open invoice it sends at most one
//! email per stage, the latest stage that applies:
//!
//! | Stage          | When (Kampala dates)                       |
//! |----------------|--------------------------------------------|
//! | `issued`       | within 2 days of the invoice being issued |
//! | `due_soon`     | from 3 days before the due date           |
//! | `overdue`      | from the day after the due date           |
//! | `final_notice` | from 7 days after the due date            |
//! | `hold`         | when the billing hold starts (14 days)    |
//!
//! At [`HOLD_AFTER_DAYS`] past due the organisation is put on a billing hold:
//! new **live** payments are refused (see [`ensure_no_hold`]). Test mode, paying
//! Kivanta invoices and buying credit bundles keep working, and nothing already
//! in progress is touched. The hold lifts as soon as no invoice is that overdue
//! (paid, or voided by staff), in the same transaction.

use chrono::{DateTime, NaiveDate, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, Result, text_enum};
use kivanta_outbox::{NewEvent, topics};
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Days before the due date when the "due soon" reminder goes out.
pub const DUE_SOON_DAYS: i64 = 3;
/// Days past due for the final notice.
pub const FINAL_NOTICE_DAYS: i64 = 7;
/// Days past due when live payments are paused.
pub const HOLD_AFTER_DAYS: i64 = 14;
/// An invoice older than this never gets the "issued" email (e.g. after downtime).
const ISSUED_EMAIL_WINDOW_DAYS: i64 = 2;

text_enum! {
    pub enum ReminderKind {
        Issued => "issued",
        DueSoon => "due_soon",
        Overdue => "overdue",
        FinalNotice => "final_notice",
        Hold => "hold",
        /// An upgrade still unpaid a few days before it lapses.
        UpgradeReminder => "upgrade_reminder",
        /// An upgrade that lapsed unpaid at the end of its month.
        UpgradeLapsed => "upgrade_lapsed",
    }
}

/// Which reminder applies today, if any. Only the latest stage is sent, so a
/// worker that was down for a while doesn't send a burst of emails.
pub fn stage(today: NaiveDate, issued_on: NaiveDate, due: NaiveDate) -> Option<ReminderKind> {
    let past_due = (today - due).num_days();
    if past_due >= HOLD_AFTER_DAYS {
        // The hold email is sent when the hold starts.
        None
    } else if past_due >= FINAL_NOTICE_DAYS {
        Some(ReminderKind::FinalNotice)
    } else if past_due >= 1 {
        Some(ReminderKind::Overdue)
    } else if -past_due <= DUE_SOON_DAYS {
        Some(ReminderKind::DueSoon)
    } else if (today - issued_on).num_days() <= ISSUED_EMAIL_WINDOW_DAYS {
        Some(ReminderKind::Issued)
    } else {
        None
    }
}

/// Queues the email for `kind` unless it was already sent for this invoice.
pub(crate) async fn remind(
    conn: &mut PgConnection,
    invoice_id: Uuid,
    organization_id: Uuid,
    kind: ReminderKind,
) -> Result<bool> {
    let inserted = sqlx::query(
        "INSERT INTO billing_reminders (invoice_id, kind) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(invoice_id)
    .bind(kind)
    .execute(&mut *conn)
    .await?
    .rows_affected()
        == 1;
    if inserted {
        kivanta_outbox::enqueue(
            &mut *conn,
            NewEvent {
                topic: topics::BILLING_REMINDER_DUE,
                aggregate_type: "billing_invoice",
                aggregate_id: invoice_id,
                organization_id: Some(organization_id),
                payload: json!({ "invoice_id": invoice_id, "kind": kind }),
            },
        )
        .await?;
    }
    Ok(inserted)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RunSummary {
    pub reminders: u64,
    pub held: u64,
    pub released: u64,
}

/// Worker job: reminders, then holds, then releases. Safe to run often and on
/// several workers at once (each step is idempotent).
pub async fn run(pool: &PgPool, today: NaiveDate) -> Result<RunSummary> {
    let mut summary = RunSummary::default();
    let open: Vec<(Uuid, Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT i.id, i.organization_id,
                (i.created_at AT TIME ZONE 'Africa/Kampala')::date, i.due_date
           FROM billing_invoices i JOIN organizations o ON o.id = i.organization_id
          WHERE i.status = 'open' AND i.kind = 'monthly' AND o.deleted_at IS NULL",
    )
    .fetch_all(pool)
    .await?;
    for (invoice_id, organization_id, issued_on, due) in open {
        if let Some(kind) = stage(today, issued_on, due) {
            let mut tx = pool.begin().await?;
            if remind(&mut tx, invoice_id, organization_id, kind).await? {
                summary.reminders += 1;
            }
            tx.commit().await?;
        }
    }

    // Upgrades waiting for payment: one nudge before they lapse.
    let upgrades: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT i.id, i.organization_id FROM billing_invoices i
           JOIN organizations o ON o.id = i.organization_id
          WHERE i.status = 'open' AND i.kind = 'upgrade' AND o.deleted_at IS NULL
            AND i.due_date - $1::date BETWEEN 0 AND $2
            AND (i.created_at AT TIME ZONE 'Africa/Kampala')::date < $1::date",
    )
    .bind(today)
    .bind(i32::try_from(DUE_SOON_DAYS).unwrap_or(3))
    .fetch_all(pool)
    .await?;
    for (invoice_id, organization_id) in upgrades {
        let mut tx = pool.begin().await?;
        if remind(
            &mut tx,
            invoice_id,
            organization_id,
            ReminderKind::UpgradeReminder,
        )
        .await?
        {
            summary.reminders += 1;
        }
        tx.commit().await?;
    }

    let held: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "WITH due AS (
            SELECT DISTINCT ON (organization_id) organization_id, id
              FROM billing_invoices
             WHERE status = 'open' AND kind = 'monthly' AND due_date <= $1::date - $2::int
             ORDER BY organization_id, due_date, number)
         UPDATE organizations o SET billing_hold_since = now(), billing_hold_invoice_id = due.id
           FROM due
          WHERE o.id = due.organization_id AND o.billing_hold_since IS NULL AND o.deleted_at IS NULL
        RETURNING o.id, due.id",
    )
    .bind(today)
    .bind(i32::try_from(HOLD_AFTER_DAYS).unwrap_or(14))
    .fetch_all(pool)
    .await?;
    for (organization_id, invoice_id) in held {
        let mut tx = pool.begin().await?;
        if remind(&mut tx, invoice_id, organization_id, ReminderKind::Hold).await? {
            summary.reminders += 1;
        }
        kivanta_audit::record(
            &mut *tx,
            &AuditEvent::by_system(actions::BILLING_HOLD_PLACED)
                .organization(organization_id)
                .target("billing_invoice", invoice_id)
                .metadata(json!({ "days_past_due": HOLD_AFTER_DAYS })),
        )
        .await?;
        tx.commit().await?;
        summary.held += 1;
    }

    let orgs: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM organizations WHERE billing_hold_since IS NOT NULL")
            .fetch_all(pool)
            .await?;
    for organization_id in orgs {
        let mut conn = pool.acquire().await?;
        if release_if_settled(&mut conn, organization_id, today).await? {
            summary.released += 1;
        }
    }
    Ok(summary)
}

/// Lifts the hold when no open invoice is past the hold threshold any more.
/// Called after an invoice is paid or voided, and by [`run`].
pub(crate) async fn release_if_settled(
    conn: &mut PgConnection,
    organization_id: Uuid,
    today: NaiveDate,
) -> Result<bool> {
    let released: Option<Uuid> = sqlx::query_scalar(
        "UPDATE organizations o SET billing_hold_since = NULL, billing_hold_invoice_id = NULL
          WHERE o.id = $1 AND o.billing_hold_since IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM billing_invoices i
                             WHERE i.organization_id = o.id AND i.status = 'open'
                               AND i.kind = 'monthly' AND i.due_date <= $2::date - $3::int)
        RETURNING o.id",
    )
    .bind(organization_id)
    .bind(today)
    .bind(i32::try_from(HOLD_AFTER_DAYS).unwrap_or(14))
    .fetch_optional(&mut *conn)
    .await?;
    if released.is_some() {
        kivanta_audit::record(
            &mut *conn,
            &AuditEvent::by_system(actions::BILLING_HOLD_LIFTED).organization(organization_id),
        )
        .await?;
    }
    Ok(released.is_some())
}

/// An organisation's billing hold, as shown on its Billing page and in Control.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BillingHold {
    pub since: DateTime<Utc>,
    pub invoice_id: Uuid,
    pub invoice_number: i64,
}

pub async fn hold_for(
    conn: &mut PgConnection,
    organization_id: Uuid,
) -> Result<Option<BillingHold>> {
    Ok(sqlx::query_as(
        "SELECT o.billing_hold_since AS since, i.id AS invoice_id, i.number AS invoice_number
           FROM organizations o JOIN billing_invoices i ON i.id = o.billing_hold_invoice_id
          WHERE o.id = $1",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// Refuses a new live payment while the organisation is on a billing hold.
pub async fn ensure_no_hold(pool: &PgPool, organization_id: Uuid) -> Result<()> {
    let mut conn = pool.acquire().await?;
    match hold_for(&mut conn, organization_id).await? {
        Some(hold) => Err(Error::PreconditionFailed(format!(
            "live payments are paused because Kivanta invoice KV-{:06} is more than {HOLD_AFTER_DAYS} days overdue; pay it on the Billing page to resume",
            hold.invoice_number
        ))),
        None => Ok(()),
    }
}

/// Everything the reminder email needs. `None` when the invoice is no longer
/// open (paid or voided after the email was queued): nothing is sent.
#[derive(Debug, Clone)]
pub struct ReminderEmail {
    pub organization_name: String,
    /// `business` or `developer`: which dashboard to link to.
    pub organization_kind: String,
    pub invoice_number: i64,
    pub amount_minor: i64,
    pub due_date: NaiveDate,
    pub plan_name: String,
    /// The plan the organisation is on now (differs from `plan_name` for an upgrade).
    pub current_plan_name: String,
    /// Active owners and admins: `(email, full name)`.
    pub recipients: Vec<(String, String)>,
}

/// The email for `kind`, or `None` when it no longer applies (paid or voided
/// since; a lapse email only for an upgrade that lapsed).
pub async fn reminder_email(
    pool: &PgPool,
    invoice_id: Uuid,
    kind: ReminderKind,
) -> Result<Option<ReminderEmail>> {
    let row: Option<(Uuid, String, String, i64, i64, NaiveDate, String)> = sqlx::query_as(
        "SELECT o.id, o.name, o.kind, i.number, i.amount_minor, i.due_date, i.plan_name
           FROM billing_invoices i JOIN organizations o ON o.id = i.organization_id
          WHERE i.id = $1 AND o.deleted_at IS NULL
            AND CASE WHEN $2 = 'upgrade_lapsed'
                     THEN i.kind = 'upgrade' AND i.status = 'void' AND i.paid_at IS NULL
                          AND i.void_reason = 'upgrade not paid in time'
                     ELSE i.status = 'open' END",
    )
    .bind(invoice_id)
    .bind(kind)
    .fetch_optional(pool)
    .await?;
    let Some((
        organization_id,
        organization_name,
        organization_kind,
        invoice_number,
        amount_minor,
        due_date,
        plan_name,
    )) = row
    else {
        return Ok(None);
    };
    let current_plan_name =
        crate::plan_limits::effective(&mut *pool.acquire().await?, organization_id)
            .await?
            .plan_name;
    let recipients = sqlx::query_as(
        "SELECT u.email, u.full_name FROM organization_members m
           JOIN users u ON u.id = m.user_id JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 AND m.status = 'active' AND r.key IN ('org_owner', 'org_admin')",
    )
    .bind(organization_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(ReminderEmail {
        organization_name,
        organization_kind,
        invoice_number,
        amount_minor,
        due_date,
        plan_name,
        current_plan_name,
        recipients,
    }))
}

/// Organisations on hold, for Control.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ControlHold {
    pub organization_id: Uuid,
    pub organization_name: String,
    pub since: DateTime<Utc>,
    pub invoice_id: Uuid,
    pub invoice_number: i64,
    pub amount_minor: i64,
    pub due_date: NaiveDate,
}

pub async fn control_holds(pool: &PgPool) -> Result<Vec<ControlHold>> {
    Ok(sqlx::query_as(
        "SELECT o.id AS organization_id, o.name AS organization_name, o.billing_hold_since AS since,
                i.id AS invoice_id, i.number AS invoice_number, i.amount_minor, i.due_date
           FROM organizations o JOIN billing_invoices i ON i.id = o.billing_hold_invoice_id
          WHERE o.billing_hold_since IS NOT NULL
          ORDER BY o.billing_hold_since",
    )
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_stage_at_a_time() {
        let d = |m, day| NaiveDate::from_ymd_opt(2027, m, day).expect("date");
        let (issued, due) = (d(1, 1), d(1, 8));
        assert_eq!(stage(d(1, 1), issued, due), Some(ReminderKind::Issued));
        assert_eq!(stage(d(1, 3), issued, due), Some(ReminderKind::Issued));
        assert_eq!(stage(d(1, 4), issued, due), None);
        assert_eq!(stage(d(1, 5), issued, due), Some(ReminderKind::DueSoon));
        assert_eq!(stage(d(1, 8), issued, due), Some(ReminderKind::DueSoon));
        assert_eq!(stage(d(1, 9), issued, due), Some(ReminderKind::Overdue));
        assert_eq!(
            stage(d(1, 15), issued, due),
            Some(ReminderKind::FinalNotice)
        );
        assert_eq!(
            stage(d(1, 21), issued, due),
            Some(ReminderKind::FinalNotice)
        );
        assert_eq!(stage(d(1, 22), issued, due), None, "hold email instead");
    }
}
