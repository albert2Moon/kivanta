//! Messages from the public contact form.
//!
//! Lives beside [`crate::alerts`] because every new message is delivered to
//! staff as a staff alert (email to each active super admin, never SMS). The
//! message is stored and its alert queued in one transaction, so a message is
//! never lost.

use chrono::{DateTime, Utc};
use kivanta_core::{
    RequestContext, Result, text_enum,
    validation::{Validator, is_valid_email, normalize_email},
};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::alerts::{self, Alert};

/// Alert kind for contact messages; the worker never texts these.
pub const ALERT_KIND: &str = "contact_request";

text_enum! {
    /// What the message is about.
    pub enum ContactTopic {
        GettingStarted => "getting_started",
        Pricing => "pricing",
        Developers => "developers",
        Partnerships => "partnerships",
        Support => "support",
        Other => "other",
    }
}

impl ContactTopic {
    fn label(self) -> &'static str {
        match self {
            Self::GettingStarted => "Getting started",
            Self::Pricing => "Pricing",
            Self::Developers => "Developers and the API",
            Self::Partnerships => "Partnerships",
            Self::Support => "Help with my account",
            Self::Other => "Something else",
        }
    }
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ContactInput {
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub business: Option<String>,
    pub topic: ContactTopic,
    pub message: String,
    /// Left empty by people; bots fill it. A filled value is accepted and dropped.
    #[serde(default)]
    pub website: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ContactRequest {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub business: Option<String>,
    pub topic: ContactTopic,
    pub message: String,
    pub created_at: DateTime<Utc>,
    pub handled_at: Option<DateTime<Utc>>,
}

fn optional(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// Stores a message and alerts staff. Returns `None` for bot submissions.
pub async fn submit(
    pool: &PgPool,
    input: ContactInput,
    ctx: &RequestContext,
) -> Result<Option<Uuid>> {
    if optional(input.website).is_some() {
        return Ok(None);
    }
    let name = input.name.trim().to_owned();
    let email = normalize_email(&input.email);
    let phone = optional(input.phone);
    let business = optional(input.business);
    let message = input.message.trim().to_owned();
    let mut v = Validator::new();
    v.length("name", &name, 1, 100)
        .check(
            is_valid_email(&email),
            "email",
            "must be a valid email address",
        )
        .check(
            phone.as_deref().is_none_or(|p| {
                p.len() <= 20 && p.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c))
            }),
            "phone",
            "must be a phone number",
        )
        .check(
            business.as_deref().is_none_or(|b| b.chars().count() <= 120),
            "business",
            "must be at most 120 characters",
        )
        .length("message", &message, 10, 4000);
    v.finish()?;

    let id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO contact_requests (id, name, email, phone, business, topic, message, ip_address, user_agent)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(&name)
    .bind(&email)
    .bind(&phone)
    .bind(&business)
    .bind(input.topic)
    .bind(&message)
    .bind(&ctx.ip_address)
    .bind(&ctx.user_agent)
    .execute(&mut *tx)
    .await?;

    let mut detail = format!("{name} <{email}>");
    if let Some(p) = &phone {
        detail.push_str(&format!(", {p}"));
    }
    if let Some(b) = &business {
        detail.push_str(&format!(", {b}"));
    }
    detail.push_str(&format!("\nTopic: {}\n\n{message}", input.topic.label()));
    alerts::raise(
        &mut tx,
        "contact_request",
        id,
        None,
        &Alert {
            kind: ALERT_KIND.to_owned(),
            // Live, so the email isn't marked "(test)"; contact alerts never go by SMS.
            environment: Environment::Live,
            title: "New message from the contact form".to_owned(),
            detail,
            path: "/admin/contact-requests".to_owned(),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Some(id))
}

text_enum! {
    /// Which messages to list.
    pub enum ContactStatus {
        Open => "open",
        Handled => "handled",
        All => "all",
    }
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ContactSearch {
    /// `open` (default), `handled` or `all`.
    pub status: Option<ContactStatus>,
    pub topic: Option<ContactTopic>,
    /// Matches name, email, business or message text.
    pub q: Option<String>,
    /// 1-based, default 1.
    pub page: Option<i64>,
    /// 1-100, default 25.
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ContactCounts {
    pub open: i64,
    pub handled: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ContactPage {
    pub items: Vec<ContactRequest>,
    /// Messages matching the filters, across all pages.
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    /// Totals per status for the current topic and search, for the tabs.
    pub counts: ContactCounts,
}

/// Escapes `%`, `_` and `\` so search text matches literally.
fn like_pattern(q: &str) -> String {
    let escaped = q
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// One page of messages, newest first.
pub async fn search(pool: &PgPool, filter: &ContactSearch) -> Result<ContactPage> {
    let page_size = filter.page_size.unwrap_or(25).clamp(1, 100);
    let page = filter.page.unwrap_or(1).max(1);
    let status = filter.status.unwrap_or(ContactStatus::Open);
    let pattern = filter
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(like_pattern);

    // Topic and search narrow everything; status picks the tab.
    const MATCHES: &str = "($1::text IS NULL OR topic = $1)
          AND ($2::text IS NULL OR name ILIKE $2 OR email ILIKE $2
               OR business ILIKE $2 OR message ILIKE $2)";
    let (open, handled): (i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*) FILTER (WHERE handled_at IS NULL),
                count(*) FILTER (WHERE handled_at IS NOT NULL)
           FROM contact_requests WHERE {MATCHES}"
    ))
    .bind(filter.topic)
    .bind(&pattern)
    .fetch_one(pool)
    .await?;
    let total = match status {
        ContactStatus::Open => open,
        ContactStatus::Handled => handled,
        ContactStatus::All => open + handled,
    };
    let items = sqlx::query_as(&format!(
        "SELECT id, name, email, phone, business, topic, message, created_at, handled_at
           FROM contact_requests
          WHERE {MATCHES}
            AND ($3 = 'all' OR ($3 = 'open') = (handled_at IS NULL))
          ORDER BY created_at DESC, id DESC
          LIMIT $4 OFFSET $5"
    ))
    .bind(filter.topic)
    .bind(&pattern)
    .bind(status)
    .bind(page_size)
    .bind((page - 1) * page_size)
    .fetch_all(pool)
    .await?;
    Ok(ContactPage {
        items,
        total,
        page,
        page_size,
        counts: ContactCounts { open, handled },
    })
}

/// Open messages, for the Control sidebar.
pub async fn open_count(pool: &PgPool) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM contact_requests WHERE handled_at IS NULL")
            .fetch_one(pool)
            .await?,
    )
}

/// Marks messages handled (already handled ones are left as they were).
/// Returns how many changed.
pub async fn mark_handled(pool: &PgPool, ids: &[Uuid], by: Uuid) -> Result<u64> {
    let mut v = Validator::new();
    v.check(
        (1..=100).contains(&ids.len()),
        "ids",
        "send between 1 and 100 message IDs",
    );
    v.finish()?;
    Ok(sqlx::query(
        "UPDATE contact_requests SET handled_at = now(), handled_by = $2
          WHERE id = ANY($1) AND handled_at IS NULL",
    )
    .bind(ids)
    .bind(by)
    .execute(pool)
    .await?
    .rows_affected())
}
