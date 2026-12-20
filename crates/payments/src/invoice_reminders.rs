//! Reminders to a business's customers about open invoices.
//!
//! When turned on in the notification settings, [`run_due`] reminds the
//! customer 3 days before the due date, on it, and 3 days after, each at most
//! once per invoice (from 09:00 Kampala time). A team member can also send one
//! from the invoice with [`send_now`]. A reminder goes by SMS when the invoice
//! has a phone number, otherwise by email, and uses the business's credits. It
//! uses the business's chosen template when that template's channel matches;
//! otherwise Kivanta's own wording.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_notifications::{
    Channel,
    messages::{self, MessageSource, SendMessageInput, Sender},
};
use kivanta_projects::Environment;
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::business::business_environment;

text_enum! {
    pub enum ReminderKind {
        BeforeDue => "before_due",
        DueToday => "due_today",
        Overdue => "overdue",
        Manual => "manual",
    }
}

/// Automatic reminders start at this hour, Kampala time.
const SEND_FROM_HOUR_EAT: u32 = 9;
/// A team member can send another reminder for an invoice after this long.
const MANUAL_GAP: Duration = Duration::hours(1);

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InvoiceReminder {
    pub id: Uuid,
    pub kind: ReminderKind,
    pub message_id: Option<Uuid>,
    /// The message's channel, when one was sent.
    pub channel: Option<Channel>,
    /// The message's delivery status, when one was sent.
    pub message_status: Option<String>,
    /// Why nothing was sent (for example, no credits left).
    pub skipped_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// What a reminder needs to know about an invoice.
#[derive(Debug, sqlx::FromRow)]
struct Target {
    id: Uuid,
    organization_id: Uuid,
    number: i32,
    customer_name: String,
    customer_phone: Option<String>,
    customer_email: Option<String>,
    total_minor: i64,
    due_date: Option<NaiveDate>,
    slug: String,
    business: String,
    template_id: Option<Uuid>,
}

const TARGET: &str = "SELECT i.id, i.organization_id, i.number, i.customer_name, i.customer_phone,
        i.customer_email, i.total_minor, i.due_date, l.slug, o.name AS business,
        s.invoice_reminder_template_id AS template_id
   FROM invoices i
   JOIN payment_links l ON l.id = i.payment_link_id
   JOIN organizations o ON o.id = i.organization_id
   LEFT JOIN notification_settings s ON s.organization_id = i.organization_id";

fn kampala(now: DateTime<Utc>) -> DateTime<Utc> {
    // Africa/Kampala is UTC+3 all year.
    now + Duration::hours(3)
}

fn date_text(d: NaiveDate) -> String {
    d.format("%-d %b %Y").to_string()
}

fn default_text(t: &Target, link: &str, today: NaiveDate) -> String {
    standard_wording(
        &t.business,
        t.number,
        t.total_minor,
        t.due_date,
        today,
        link,
    )
}

/// Kivanta's wording for a reminder SMS or email body.
pub fn standard_wording(
    business: &str,
    number: i32,
    total_minor: i64,
    due_date: Option<NaiveDate>,
    today: NaiveDate,
    link: &str,
) -> String {
    let business: String = business.chars().take(60).collect();
    let amount = messages::group_thousands(total_minor);
    let when = match due_date {
        None => "is waiting to be paid".to_owned(),
        Some(d) if d == today => "is due today".to_owned(),
        Some(d) if d < today => format!("was due on {}", date_text(d)),
        Some(d) => format!("is due on {}", date_text(d)),
    };
    format!("{business}: invoice INV-{number:04} for UGX {amount} {when}. Pay here: {link}")
}

/// The email subject Kivanta uses for a reminder.
pub fn standard_subject(business: &str, number: i32) -> String {
    format!("Invoice INV-{number:04} from {business}")
}

pub fn date_text_for(d: NaiveDate) -> String {
    date_text(d)
}

/// Queues the reminder message. Errors are returned for the caller to record.
async fn queue(
    conn: &mut PgConnection,
    t: &Target,
    environment: Environment,
    base_url: &str,
    created_by: Option<Uuid>,
    today: NaiveDate,
) -> Result<Uuid> {
    let (channel, to) = match (&t.customer_phone, &t.customer_email) {
        (Some(phone), _) => (Channel::Sms, phone.clone()),
        (None, Some(email)) => (Channel::Email, email.clone()),
        (None, None) => {
            return Err(Error::validation(
                "invoice",
                "has no customer phone number or email",
            ));
        }
    };
    let link = format!("{base_url}/pay/{}", t.slug);
    let template: Option<Uuid> = match t.template_id {
        Some(id) => {
            sqlx::query_scalar(
                "SELECT id FROM message_templates
              WHERE id = $1 AND (organization_id = $2 OR organization_id IS NULL)
                AND channel = $3 AND deleted_at IS NULL",
            )
            .bind(id)
            .bind(t.organization_id)
            .bind(channel)
            .fetch_optional(&mut *conn)
            .await?
        }
        None => None,
    };
    let input = match template {
        Some(id) => SendMessageInput {
            channel,
            to,
            template_id: Some(id),
            variables: HashMap::from([
                ("customer_name".into(), t.customer_name.clone()),
                ("invoice_number".into(), format!("INV-{:04}", t.number)),
                ("amount".into(), messages::group_thousands(t.total_minor)),
                (
                    "due_date".into(),
                    t.due_date.map(date_text).unwrap_or_default(),
                ),
                ("pay_link".into(), link),
                ("business".into(), t.business.clone()),
            ]),
            ..Default::default()
        },
        None => SendMessageInput {
            channel,
            to,
            subject: (channel == Channel::Email).then(|| standard_subject(&t.business, t.number)),
            body: default_text(t, &link, today),
            ..Default::default()
        },
    };
    let sender = Sender {
        organization_id: t.organization_id,
        environment,
        source: MessageSource::Reminder,
        project_id: None,
        created_by,
        payment_id: None,
    };
    Ok(messages::queue(conn, &sender, &input).await?.id)
}

/// Sends the automatic reminders due now. Returns how many messages were queued.
pub async fn run_due(pool: &PgPool, now: DateTime<Utc>, base_url: &str) -> Result<usize> {
    let local = kampala(now);
    if local.hour() < SEND_FROM_HOUR_EAT {
        return Ok(0);
    }
    let today = local.date_naive();
    let due: Vec<Target> = sqlx::query_as(&format!(
        "{TARGET} WHERE i.status = 'open' AND s.invoice_reminders
            AND i.due_date IN ($1, $2, $3)
            AND (i.customer_phone IS NOT NULL OR i.customer_email IS NOT NULL)
          ORDER BY i.created_at LIMIT 500"
    ))
    .bind(today + Duration::days(3))
    .bind(today)
    .bind(today - Duration::days(3))
    .fetch_all(pool)
    .await?;
    let mut sent = 0;
    for t in due {
        let Some(due_date) = t.due_date else { continue };
        // Automatic reminders are a plan feature; manual ones are on every plan.
        if !crate::plan_limits::has_feature(
            &mut *pool.acquire().await?,
            t.organization_id,
            crate::plan_limits::Feature::AutoInvoiceReminders,
        )
        .await?
        {
            continue;
        }
        let kind = if due_date > today {
            ReminderKind::BeforeDue
        } else if due_date == today {
            ReminderKind::DueToday
        } else {
            ReminderKind::Overdue
        };
        let environment = business_environment(pool, t.organization_id).await?;
        let mut tx = pool.begin().await?;
        // Claim the reminder first, so two workers never both send it.
        let id = Uuid::now_v7();
        let claimed = sqlx::query(
            "INSERT INTO invoice_reminders (id, organization_id, invoice_id, kind, skipped_reason)
             VALUES ($1, $2, $3, $4, 'sending') ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(t.organization_id)
        .bind(t.id)
        .bind(kind)
        .execute(&mut *tx)
        .await?;
        if claimed.rows_affected() == 0 {
            continue;
        }
        let mut sp = sqlx::Connection::begin(&mut *tx).await?;
        let outcome = queue(&mut sp, &t, environment, base_url, None, today).await;
        match outcome {
            Ok(message_id) => {
                sp.commit().await?;
                record(&mut tx, id, Ok(message_id)).await?;
                sent += 1;
            }
            Err(err @ (Error::PreconditionFailed(_) | Error::Validation(_))) => {
                sp.rollback().await?;
                tracing::warn!(invoice_id = %t.id, error = %err, "invoice reminder skipped");
                record(&mut tx, id, Err(skip_reason(&err))).await?;
            }
            Err(err) => return Err(err),
        }
        tx.commit().await?;
    }
    Ok(sent)
}

fn skip_reason(err: &Error) -> String {
    match err {
        Error::PreconditionFailed(m) => m.clone(),
        Error::Validation(fields) => fields
            .iter()
            .map(|f| format!("{} {}", f.field, f.message))
            .collect::<Vec<_>>()
            .join("; "),
        other => other.to_string(),
    }
}

async fn record(
    conn: &mut PgConnection,
    id: Uuid,
    outcome: std::result::Result<Uuid, String>,
) -> Result<()> {
    let (message, reason) = match outcome {
        Ok(m) => (Some(m), None),
        Err(r) => (None, Some(r)),
    };
    sqlx::query("UPDATE invoice_reminders SET message_id = $2, skipped_reason = $3 WHERE id = $1")
        .bind(id)
        .bind(message)
        .bind(reason)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// A team member reminds the customer now. Uses one credit (SMS segments) or
/// one email credit; fails with 409 when there are no credits left.
pub async fn send_now(
    pool: &PgPool,
    access: &MembershipAccess,
    invoice_id: Uuid,
    base_url: &str,
    ctx: &RequestContext,
) -> Result<InvoiceReminder> {
    access.require(Permission::NotificationsManage)?;
    let mut tx = pool.begin().await?;
    let t: Target = sqlx::query_as(&format!(
        "{TARGET} WHERE i.id = $1 AND i.organization_id = $2 FOR UPDATE OF i"
    ))
    .bind(invoice_id)
    .bind(access.organization_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("invoice"))?;
    let status: String = sqlx::query_scalar("SELECT status FROM invoices WHERE id = $1")
        .bind(invoice_id)
        .fetch_one(&mut *tx)
        .await?;
    if status != "open" {
        return Err(Error::Conflict("only open invoices can be reminded".into()));
    }
    let recent: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM invoice_reminders
          WHERE invoice_id = $1 AND message_id IS NOT NULL AND created_at > now() - $2::interval)",
    )
    .bind(invoice_id)
    .bind(format!("{} minutes", MANUAL_GAP.num_minutes()))
    .fetch_one(&mut *tx)
    .await?;
    if recent {
        return Err(Error::Conflict(
            "a reminder was sent less than an hour ago".into(),
        ));
    }
    let environment = business_environment(pool, access.organization_id).await?;
    let today = kampala(Utc::now()).date_naive();
    let message_id = queue(
        &mut tx,
        &t,
        environment,
        base_url,
        Some(access.user_id),
        today,
    )
    .await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO invoice_reminders (id, organization_id, invoice_id, kind, message_id, created_by)
         VALUES ($1, $2, $3, 'manual', $4, $5)",
    )
    .bind(id)
    .bind(access.organization_id)
    .bind(invoice_id)
    .bind(message_id)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::INVOICE_REMINDER_SENT)
            .organization(access.organization_id)
            .target("invoice", invoice_id)
            .context(ctx)
            .metadata(json!({ "message_id": message_id })),
    )
    .await?;
    tx.commit().await?;
    list(pool, access, invoice_id)
        .await?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or(Error::NotFound("reminder"))
}

/// An invoice's reminders, newest first.
pub async fn list(
    pool: &PgPool,
    access: &MembershipAccess,
    invoice_id: Uuid,
) -> Result<Vec<InvoiceReminder>> {
    access.require(Permission::TransactionsRead)?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM invoices WHERE id = $1 AND organization_id = $2)",
    )
    .bind(invoice_id)
    .bind(access.organization_id)
    .fetch_one(pool)
    .await?;
    if !exists {
        return Err(Error::NotFound("invoice"));
    }
    Ok(sqlx::query_as(
        "SELECT r.id, r.kind, r.message_id, m.channel, m.status AS message_status,
                r.skipped_reason, r.created_at
           FROM invoice_reminders r LEFT JOIN messages m ON m.id = r.message_id
          WHERE r.invoice_id = $1 AND r.skipped_reason IS DISTINCT FROM 'sending'
          ORDER BY r.created_at DESC",
    )
    .bind(invoice_id)
    .fetch_all(pool)
    .await?)
}
