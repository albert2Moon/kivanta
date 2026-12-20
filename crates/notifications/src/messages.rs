//! Messages to customers and end users, sent by the worker.
//!
//! A message is written as `queued` and its credits are taken in the same
//! transaction. The worker hands it to the provider (`sent`); the provider may
//! later report it `delivered` or `failed`. A message the provider refuses is
//! `failed` and its credits are given back. Every change is recorded in
//! `message_events`, which the dashboard shows as a step trail.

use chrono::{DateTime, Utc};
use kivanta_core::{
    Error, Result, text_enum,
    validation::{Validator, is_valid_email, normalize_email},
};
use kivanta_observability::mask_email;
use kivanta_projects::Environment;
use kivanta_providers::Msisdn;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    Channel, CreditKind,
    credits::{self, Cause},
    sms_segments,
};

/// Attempts before a message the provider could not take is given up.
pub const MAX_ATTEMPTS: i32 = 5;
pub const MAX_BODY_CHARS: usize = 1600;

text_enum! {
    pub enum MessageStatus {
        Queued => "queued",
        Sent => "sent",
        Delivered => "delivered",
        Failed => "failed",
    }
}

text_enum! {
    pub enum MessageSource {
        /// A developer's server, with an API key.
        Api => "api",
        /// A business user, from the dashboard.
        Dashboard => "dashboard",
        /// Sent automatically when a payment succeeded.
        Receipt => "receipt",
        /// A reminder to a customer about an open invoice.
        Reminder => "reminder",
    }
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct SendMessageInput {
    pub channel: Channel,
    /// A Ugandan mobile number for SMS, an email address for email.
    pub to: String,
    /// Email only; 1–150 characters. Leave out when using a template.
    pub subject: Option<String>,
    /// 1–1600 characters. Long SMS use several credits (one per segment).
    /// Leave out when using a template.
    #[serde(default)]
    pub body: String,
    /// Send one of the organisation's templates instead of `subject` and `body`.
    /// Its channel must match `channel`.
    pub template_id: Option<Uuid>,
    /// Values for the template's placeholders, e.g. `{"customer_name": "Jane"}`.
    #[serde(default)]
    pub variables: std::collections::HashMap<String, String>,
}

#[allow(clippy::derivable_impls)] // Channel comes from text_enum!, which has no #[default]
impl Default for Channel {
    fn default() -> Self {
        Self::Sms
    }
}

/// Who a new message belongs to.
#[derive(Debug, Clone)]
pub struct Sender {
    pub organization_id: Uuid,
    pub environment: Environment,
    pub source: MessageSource,
    pub project_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub payment_id: Option<Uuid>,
}

const COLUMNS: &str = "id, organization_id, environment, project_id, source, channel, recipient, \
    subject, body, credits, payment_id, status, provider, provider_message_id, failure_reason, \
    attempts, created_at, updated_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MessageRow {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub environment: Environment,
    pub project_id: Option<Uuid>,
    pub source: MessageSource,
    pub channel: Channel,
    /// Unmasked: only the worker reads this.
    pub recipient: String,
    pub subject: Option<String>,
    pub body: String,
    pub credits: i32,
    pub payment_id: Option<Uuid>,
    pub status: MessageStatus,
    pub provider: Option<String>,
    pub provider_message_id: Option<String>,
    pub failure_reason: Option<String>,
    pub attempts: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A message as shown to API clients and the dashboard. The recipient is masked.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Message {
    pub id: Uuid,
    pub environment: Environment,
    pub source: MessageSource,
    pub channel: Channel,
    /// Masked, e.g. `256*******456` or `j***@example.com`.
    pub recipient: String,
    pub subject: Option<String>,
    pub body: String,
    /// Credits used: one per email, one per SMS segment.
    pub credits: i32,
    pub payment_id: Option<Uuid>,
    pub status: MessageStatus,
    pub failure_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl MessageRow {
    pub fn view(&self) -> Message {
        Message {
            id: self.id,
            environment: self.environment,
            source: self.source,
            channel: self.channel,
            recipient: match self.channel {
                Channel::Sms => format!(
                    "256*******{}",
                    &self.recipient[self.recipient.len().saturating_sub(3)..]
                ),
                Channel::Email => mask_email(&self.recipient),
            },
            subject: self.subject.clone(),
            body: self.body.clone(),
            credits: self.credits,
            payment_id: self.payment_id,
            status: self.status,
            failure_reason: self.failure_reason.clone(),
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }

    pub fn kind(&self) -> CreditKind {
        match self.channel {
            Channel::Sms => CreditKind::Sms,
            Channel::Email => CreditKind::Email,
        }
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MessageEvent {
    pub status: MessageStatus,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MessageDetail {
    #[serde(flatten)]
    pub message: Message,
    /// Oldest first.
    pub events: Vec<MessageEvent>,
}

/// Checks the input and returns `(recipient, subject, body, credits)`.
fn validate(input: &SendMessageInput) -> Result<(String, Option<String>, String, i32)> {
    let mut v = Validator::new();
    let body = input.body.trim().to_owned();
    v.length("body", &body, 1, MAX_BODY_CHARS);
    let (recipient, subject, credits) = match input.channel {
        Channel::Sms => {
            let to = Msisdn::parse_ug(&input.to);
            v.check(to.is_ok(), "to", "must be a Ugandan mobile number");
            v.check(input.subject.is_none(), "subject", "is only used for email");
            let segments = sms_segments(&body).max(1);
            (
                to.map(|m| m.as_str().to_owned()).unwrap_or_default(),
                None,
                segments as i32,
            )
        }
        Channel::Email => {
            let to = normalize_email(&input.to);
            v.check(is_valid_email(&to), "to", "must be a valid email address");
            let subject = input.subject.as_deref().unwrap_or("").trim().to_owned();
            v.length("subject", &subject, 1, 150);
            (to, Some(subject), 1)
        }
    };
    v.finish()?;
    Ok((recipient, subject, body, credits))
}

/// Queues a message and takes its credits, in the caller's transaction.
pub async fn queue(
    conn: &mut PgConnection,
    sender: &Sender,
    input: &SendMessageInput,
) -> Result<MessageRow> {
    let rendered;
    let input = match input.template_id {
        None => input,
        Some(id) => {
            let mut v = Validator::new();
            v.check(
                input.body.trim().is_empty(),
                "body",
                "leave out when using a template",
            );
            v.check(
                input.subject.is_none(),
                "subject",
                "leave out when using a template",
            );
            v.finish()?;
            let template = crate::templates::load(conn, sender.organization_id, id).await?;
            if template.channel != input.channel {
                return Err(Error::validation(
                    "template_id",
                    format!("is a {} template", template.channel),
                ));
            }
            rendered = SendMessageInput {
                body: crate::templates::render(&template.body, &input.variables)?,
                subject: template
                    .subject
                    .as_deref()
                    .map(|s| crate::templates::render(s, &input.variables))
                    .transpose()?,
                ..input.clone()
            };
            &rendered
        }
    };
    let (recipient, subject, body, credits) = validate(input)?;
    // Test credits cost nothing, so in test mode email only goes to the
    // organisation's own team. (Test SMS go to the provider's simulator.)
    if sender.environment == Environment::Sandbox && input.channel == Channel::Email {
        let member: Option<Uuid> = sqlx::query_scalar(
            "SELECT u.id FROM organization_members m JOIN users u ON u.id = m.user_id
              WHERE m.organization_id = $1 AND m.status = 'active' AND lower(u.email) = $2",
        )
        .bind(sender.organization_id)
        .bind(&recipient)
        .fetch_optional(&mut *conn)
        .await?;
        if member.is_none() {
            return Err(Error::validation(
                "to",
                "in test mode, email can only be sent to members of your team",
            ));
        }
    }
    let kind = match input.channel {
        Channel::Sms => CreditKind::Sms,
        Channel::Email => CreditKind::Email,
    };
    let pool = credits::pool_for(conn, sender.project_id, sender.environment, kind).await?;
    let included = credits::change_balance(
        conn,
        sender.organization_id,
        sender.environment,
        kind,
        -credits,
        pool,
    )
    .await?;
    let row: MessageRow = sqlx::query_as(&format!(
        "INSERT INTO messages (id, organization_id, environment, project_id, source, channel,
                               recipient, subject, body, credits, payment_id, created_by, template_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(sender.organization_id)
    .bind(sender.environment)
    .bind(sender.project_id)
    .bind(sender.source)
    .bind(input.channel)
    .bind(&recipient)
    .bind(&subject)
    .bind(&body)
    .bind(credits)
    .bind(sender.payment_id)
    .bind(sender.created_by)
    .bind(input.template_id)
    .fetch_one(&mut *conn)
    .await?;
    credits::record_included(
        conn,
        sender.organization_id,
        sender.environment,
        kind,
        -credits,
        included,
        Cause::Message(row.id),
        pool,
    )
    .await?;
    record_event(conn, row.id, MessageStatus::Queued, None).await?;
    Ok(row)
}

/// Queues an SMS receipt for a successful payment if the business has turned
/// receipts on. Never fails the payment: a missing balance only skips it.
pub async fn queue_payment_receipt(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    payment_id: Uuid,
    payer_msisdn: &str,
    amount_minor: i64,
    reference: &str,
) -> Result<Option<Uuid>> {
    let settings: Option<(bool, String)> = sqlx::query_as(
        "SELECT s.sms_receipts, o.name FROM notification_settings s
           JOIN organizations o ON o.id = s.organization_id
          WHERE s.organization_id = $1",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((true, business)) = settings else {
        return Ok(None);
    };
    let input = SendMessageInput {
        channel: Channel::Sms,
        to: payer_msisdn.to_owned(),
        subject: None,
        body: receipt_text(&business, amount_minor, reference),
        ..Default::default()
    };
    let sender = Sender {
        organization_id,
        environment,
        source: MessageSource::Receipt,
        project_id: None,
        created_by: None,
        payment_id: Some(payment_id),
    };
    // A savepoint, so a refused receipt leaves the payment's transaction intact.
    let mut sp = sqlx::Connection::begin(&mut *conn).await?;
    match queue(&mut sp, &sender, &input).await {
        Ok(row) => {
            sp.commit().await?;
            Ok(Some(row.id))
        }
        Err(Error::PreconditionFailed(_) | Error::Validation(_)) => {
            tracing::warn!(%payment_id, "payment receipt skipped: no SMS credits or invalid number");
            sp.rollback().await?;
            Ok(None)
        }
        Err(err) => Err(err),
    }
}

pub fn receipt_text(business: &str, amount_minor: i64, reference: &str) -> String {
    let business: String = business.chars().take(60).collect();
    format!(
        "{business}: payment of UGX {} received. Ref {reference}. Thank you.",
        group_thousands(amount_minor)
    )
}

pub fn group_thousands(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

async fn record_event(
    conn: &mut PgConnection,
    message_id: Uuid,
    status: MessageStatus,
    detail: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO message_events (id, message_id, status, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(message_id)
    .bind(status)
    .bind(detail)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct MessageFilter {
    pub channel: Option<Channel>,
    pub status: Option<MessageStatus>,
    /// Only this project's messages (developer pages).
    pub project_id: Option<Uuid>,
    /// 1–100, default 50.
    pub limit: Option<i64>,
    /// Only messages created before this time (paging).
    pub before: Option<DateTime<Utc>>,
}

pub async fn list(
    pool: &PgPool,
    organization_id: Uuid,
    environment: Option<Environment>,
    filter: &MessageFilter,
) -> Result<Vec<Message>> {
    let rows: Vec<MessageRow> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM messages
          WHERE organization_id = $1
            AND ($2::text IS NULL OR environment = $2)
            AND ($3::text IS NULL OR channel = $3)
            AND ($4::text IS NULL OR status = $4)
            AND ($5::uuid IS NULL OR project_id = $5)
            AND ($6::timestamptz IS NULL OR created_at < $6)
          ORDER BY created_at DESC LIMIT $7"
    ))
    .bind(organization_id)
    .bind(environment)
    .bind(filter.channel)
    .bind(filter.status)
    .bind(filter.project_id)
    .bind(filter.before)
    .bind(filter.limit.unwrap_or(50).clamp(1, 100))
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(MessageRow::view).collect())
}

/// One message with its step trail. `project_id` narrows to an API key's project.
pub async fn detail(
    pool: &PgPool,
    organization_id: Uuid,
    project_id: Option<Uuid>,
    id: Uuid,
) -> Result<MessageDetail> {
    let row: MessageRow = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM messages
          WHERE id = $1 AND organization_id = $2 AND ($3::uuid IS NULL OR project_id = $3)"
    ))
    .bind(id)
    .bind(organization_id)
    .bind(project_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("message"))?;
    let events = sqlx::query_as(
        "SELECT status, detail, created_at FROM message_events
          WHERE message_id = $1 ORDER BY created_at, id",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(MessageDetail {
        message: row.view(),
        events,
    })
}

// ---- Worker side -----------------------------------------------------------

/// Claims queued messages that are due, leasing them for a minute.
pub async fn claim_due(pool: &PgPool, limit: i64) -> Result<Vec<MessageRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE messages SET next_attempt_at = now() + interval '1 minute', attempts = attempts + 1
          WHERE id IN (SELECT id FROM messages
                        WHERE status = 'queued' AND next_attempt_at <= now()
                        ORDER BY next_attempt_at LIMIT $1
                        FOR UPDATE SKIP LOCKED)
        RETURNING {COLUMNS}"
    ))
    .bind(limit)
    .fetch_all(pool)
    .await?)
}

/// The provider accepted the message.
pub async fn mark_sent(
    pool: &PgPool,
    id: Uuid,
    provider: &str,
    provider_message_id: Option<&str>,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE messages SET status = 'sent', provider = $2, provider_message_id = $3
          WHERE id = $1 AND status = 'queued'",
    )
    .bind(id)
    .bind(provider)
    .bind(provider_message_id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 1 {
        record_event(
            &mut tx,
            id,
            MessageStatus::Sent,
            Some(&format!("accepted by {provider}")),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The provider refused the message for good: fail it and give the credits back.
pub async fn mark_failed(pool: &PgPool, row: &MessageRow, reason: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE messages SET status = 'failed', failure_reason = $2
          WHERE id = $1 AND status = 'queued'",
    )
    .bind(row.id)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 1 {
        // Back to the pool the credits came from; to the organisation if that
        // project pool has since been closed.
        let project: Option<Uuid> = sqlx::query_scalar(
            "SELECT t.project_id FROM credit_transactions t
               JOIN project_credit_accounts p
                 ON p.project_id = t.project_id AND p.environment = t.environment AND p.kind = t.kind
              WHERE t.message_id = $1 AND t.reason = 'message'",
        )
        .bind(row.id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        let pool = project.map_or(credits::Pool::Organization, credits::Pool::Project);
        credits::apply(
            &mut tx,
            row.organization_id,
            row.environment,
            row.kind(),
            row.credits,
            Cause::Refund(row.id),
            pool,
        )
        .await?;
        record_event(&mut tx, row.id, MessageStatus::Failed, Some(reason)).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// A temporary problem: try again later, or give up after [`MAX_ATTEMPTS`].
pub async fn retry_later(pool: &PgPool, row: &MessageRow, reason: &str) -> Result<()> {
    if row.attempts >= MAX_ATTEMPTS {
        return mark_failed(pool, row, reason).await;
    }
    let delay_secs = 30 * 2_i64.pow(row.attempts.clamp(0, 6) as u32);
    sqlx::query(
        "UPDATE messages SET next_attempt_at = now() + make_interval(secs => $2)
          WHERE id = $1 AND status = 'queued'",
    )
    .bind(row.id)
    .bind(delay_secs as f64)
    .execute(pool)
    .await?;
    Ok(())
}

/// A delivery report from the provider. Reports are not signed, so they only
/// update the shown status of a message that was sent; credits never change.
pub async fn delivery_report(
    pool: &PgPool,
    provider: &str,
    provider_message_id: &str,
    delivered: bool,
    detail: &str,
) -> Result<bool> {
    let mut tx = pool.begin().await?;
    let to = if delivered {
        MessageStatus::Delivered
    } else {
        MessageStatus::Failed
    };
    let id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE messages SET status = $3,
                failure_reason = CASE WHEN $3 = 'failed' THEN $4 ELSE failure_reason END
          WHERE provider = $1 AND provider_message_id = $2 AND status = 'sent'
        RETURNING id",
    )
    .bind(provider)
    .bind(provider_message_id)
    .bind(to)
    .bind(detail)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = id {
        record_event(&mut tx, id, to, Some(detail)).await?;
    }
    tx.commit().await?;
    Ok(id.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_text_is_one_segment() {
        let text = receipt_text(&"A".repeat(80), 10_000_000, "0f8e1c2a");
        assert!(text.contains("UGX 10,000,000"));
        assert_eq!(sms_segments(&text), 1);
    }

    #[test]
    fn validates_channels() {
        let sms = SendMessageInput {
            channel: Channel::Sms,
            to: "0772123456".into(),
            subject: None,
            body: "a".repeat(161),
            ..Default::default()
        };
        let (to, subject, _, credits) = validate(&sms).expect("valid sms");
        assert_eq!((to.as_str(), subject, credits), ("256772123456", None, 2));
        let email = SendMessageInput {
            channel: Channel::Email,
            to: "Someone@Example.com".into(),
            subject: None,
            body: "hi".into(),
            ..Default::default()
        };
        assert!(validate(&email).is_err());
    }
}
