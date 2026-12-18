//! Saving, editing and deleting an organisation's message templates.
//!
//! Template text may use `{{placeholders}}` (see
//! [`kivanta_notifications::templates`]); they are filled in when a message is
//! sent with the template. Deleting keeps the row (sent messages point at it)
//! but hides it and frees its name.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, error::is_unique_violation};
use kivanta_notifications::{Channel, templates};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct MessageTemplate {
    pub id: Uuid,
    pub name: String,
    pub channel: Channel,
    /// Email subject; absent for SMS.
    pub subject: Option<String>,
    pub body: String,
    /// Placeholders used in the subject and body, in order of first use.
    #[sqlx(skip)]
    pub placeholders: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl MessageTemplate {
    fn with_placeholders(mut self) -> Self {
        let text = format!("{} {}", self.subject.as_deref().unwrap_or(""), self.body);
        self.placeholders = templates::placeholders(&text);
        self
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct MessageTemplateInput {
    pub name: String,
    pub channel: Channel,
    /// Required for email, not allowed for SMS.
    #[serde(default)]
    pub subject: Option<String>,
    pub body: String,
}

struct Clean {
    name: String,
    channel: Channel,
    subject: Option<String>,
    body: String,
}

fn clean(input: MessageTemplateInput) -> Result<Clean> {
    let name = input.name.trim().to_owned();
    let body = input.body.trim().to_owned();
    let subject = input
        .subject
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let mut errors = Vec::new();
    if !(1..=80).contains(&name.chars().count()) {
        errors.push(("name", "must be 1 to 80 characters".to_owned()));
    }
    if !(1..=1600).contains(&body.chars().count()) {
        errors.push(("body", "must be 1 to 1,600 characters".to_owned()));
    }
    match (input.channel, &subject) {
        (Channel::Email, None) => errors.push(("subject", "is required for email".to_owned())),
        (Channel::Email, Some(s)) if s.chars().count() > 150 => {
            errors.push(("subject", "must be at most 150 characters".to_owned()));
        }
        (Channel::Sms, Some(_)) => errors.push(("subject", "is only used for email".to_owned())),
        _ => {}
    }
    if let Some((field, message)) = errors.into_iter().next() {
        return Err(Error::validation(field, message));
    }
    templates::check_text("body", &body)?;
    if let Some(s) = &subject {
        templates::check_text("subject", s)?;
    }
    Ok(Clean {
        name,
        channel: input.channel,
        subject,
        body,
    })
}

fn duplicate(e: sqlx::Error) -> Error {
    if is_unique_violation(&e, Some("message_templates_name")) {
        Error::Conflict("you already have a template with this name".into())
    } else {
        e.into()
    }
}

const COLUMNS: &str = "id, name, channel, subject, body, created_at, updated_at";

pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<MessageTemplate>> {
    access.require(Permission::NotificationsRead)?;
    let rows: Vec<MessageTemplate> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM message_templates
          WHERE organization_id = $1 AND deleted_at IS NULL ORDER BY lower(name)"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(MessageTemplate::with_placeholders)
        .collect())
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    access.require(Permission::NotificationsManage)?;
    let c = clean(input)?;
    let row: MessageTemplate = sqlx::query_as(&format!(
        "INSERT INTO message_templates (id, organization_id, name, channel, subject, body, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(access.organization_id)
    .bind(&c.name)
    .bind(c.channel)
    .bind(&c.subject)
    .bind(&c.body)
    .bind(access.user_id)
    .fetch_one(pool)
    .await
    .map_err(duplicate)?;
    audit(pool, access, actions::MESSAGE_TEMPLATE_CREATED, &row, ctx).await?;
    Ok(row.with_placeholders())
}

pub async fn update(
    pool: &PgPool,
    access: &MembershipAccess,
    id: Uuid,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    access.require(Permission::NotificationsManage)?;
    let c = clean(input)?;
    let row: MessageTemplate = sqlx::query_as(&format!(
        "UPDATE message_templates SET name = $3, channel = $4, subject = $5, body = $6
          WHERE id = $1 AND organization_id = $2 AND deleted_at IS NULL RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(access.organization_id)
    .bind(&c.name)
    .bind(c.channel)
    .bind(&c.subject)
    .bind(&c.body)
    .fetch_optional(pool)
    .await
    .map_err(duplicate)?
    .ok_or(Error::NotFound("template"))?;
    audit(pool, access, actions::MESSAGE_TEMPLATE_UPDATED, &row, ctx).await?;
    Ok(row.with_placeholders())
}

pub async fn delete(
    pool: &PgPool,
    access: &MembershipAccess,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    access.require(Permission::NotificationsManage)?;
    let row: MessageTemplate = sqlx::query_as(&format!(
        "UPDATE message_templates SET deleted_at = now()
          WHERE id = $1 AND organization_id = $2 AND deleted_at IS NULL RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("template"))?;
    audit(pool, access, actions::MESSAGE_TEMPLATE_DELETED, &row, ctx).await
}

async fn audit(
    pool: &PgPool,
    access: &MembershipAccess,
    action: &'static str,
    row: &MessageTemplate,
    ctx: &RequestContext,
) -> Result<()> {
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(access.user_id, action)
            .organization(access.organization_id)
            .target("message_template", row.id)
            .context(ctx)
            .metadata(json!({ "name": row.name, "channel": row.channel })),
    )
    .await?;
    Ok(())
}
