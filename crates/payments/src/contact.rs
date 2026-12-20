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

/// Newest first: open messages, or all of them.
pub async fn list(pool: &PgPool, include_handled: bool) -> Result<Vec<ContactRequest>> {
    Ok(sqlx::query_as(
        "SELECT id, name, email, phone, business, topic, message, created_at, handled_at
           FROM contact_requests
          WHERE $1 OR handled_at IS NULL
          ORDER BY created_at DESC
          LIMIT 200",
    )
    .bind(include_handled)
    .fetch_all(pool)
    .await?)
}

/// Marks a message handled. Returns false when it doesn't exist.
pub async fn mark_handled(pool: &PgPool, id: Uuid, by: Uuid) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE contact_requests SET handled_at = now(), handled_by = $2
          WHERE id = $1 AND handled_at IS NULL",
    )
    .bind(id)
    .bind(by)
    .execute(pool)
    .await?;
    if done.rows_affected() == 1 {
        return Ok(true);
    }
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM contact_requests WHERE id = $1)")
            .bind(id)
            .fetch_one(pool)
            .await?,
    )
}
