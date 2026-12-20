//! Message templates: Kivanta's defaults, which every organisation can use,
//! and an organisation's own, which need a plan with custom templates.
//!
//! Template text may use `{{placeholders}}` (see
//! [`kivanta_notifications::templates`]); they are filled in when a message is
//! sent with the template. Deleting keeps the row (sent messages point at it)
//! but hides it and frees its name. [`preview`] shows a message exactly as the
//! customer will get it.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, error::is_unique_violation};
use kivanta_notifications::{Channel, messages, sms_segments, templates};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    billing, invoice_reminders,
    plan_limits::{self, Feature},
};

#[derive(Debug, Clone, Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct MessageTemplate {
    pub id: Uuid,
    pub name: String,
    pub channel: Channel,
    /// Email subject; absent for SMS.
    pub subject: Option<String>,
    pub body: String,
    /// Made by Kivanta and available to every organisation (read only).
    pub kivanta_default: bool,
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

/// The templates an organisation can use, and whether it can write its own.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct TemplateLibrary {
    /// Kivanta's defaults first, then the organisation's own.
    pub templates: Vec<MessageTemplate>,
    /// The organisation's plan includes its own templates.
    pub custom_templates: bool,
    /// Plans that include custom templates, cheapest first.
    pub plans_with_custom_templates: Vec<String>,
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
    if is_unique_violation(&e, Some("message_templates_name"))
        || is_unique_violation(&e, Some("message_templates_platform_name"))
    {
        Error::Conflict("a template with this name already exists".into())
    } else {
        e.into()
    }
}

const COLUMNS: &str =
    "id, name, channel, subject, body, organization_id IS NULL AS kivanta_default,
    created_at, updated_at";

pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<TemplateLibrary> {
    access.require(Permission::NotificationsRead)?;
    let rows: Vec<MessageTemplate> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM message_templates
          WHERE (organization_id = $1 OR organization_id IS NULL) AND deleted_at IS NULL
          ORDER BY organization_id IS NULL DESC, lower(name)"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?;
    Ok(TemplateLibrary {
        templates: rows
            .into_iter()
            .map(MessageTemplate::with_placeholders)
            .collect(),
        custom_templates: plan_limits::has_feature(
            &mut *pool.acquire().await?,
            access.organization_id,
            Feature::CustomMessageTemplates,
        )
        .await?,
        plans_with_custom_templates: billing::plans()
            .iter()
            .filter(|p| {
                plan_limits::combine(&p.code, None, &[], None).has(Feature::CustomMessageTemplates)
            })
            .map(|p| p.name.clone())
            .collect(),
    })
}

async fn require_custom(pool: &PgPool, organization_id: Uuid) -> Result<()> {
    plan_limits::require_feature(
        &mut *pool.acquire().await?,
        organization_id,
        Feature::CustomMessageTemplates,
    )
    .await
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    access.require(Permission::NotificationsManage)?;
    require_custom(pool, access.organization_id).await?;
    create_in(
        pool,
        Some(access.organization_id),
        access.user_id,
        input,
        ctx,
    )
    .await
}

pub async fn update(
    pool: &PgPool,
    access: &MembershipAccess,
    id: Uuid,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    access.require(Permission::NotificationsManage)?;
    require_custom(pool, access.organization_id).await?;
    update_in(
        pool,
        Some(access.organization_id),
        access.user_id,
        id,
        input,
        ctx,
    )
    .await
}

/// Deleting an own template is always allowed, whatever the plan.
pub async fn delete(
    pool: &PgPool,
    access: &MembershipAccess,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    access.require(Permission::NotificationsManage)?;
    delete_in(pool, Some(access.organization_id), access.user_id, id, ctx).await
}

async fn create_in(
    pool: &PgPool,
    organization_id: Option<Uuid>,
    actor_id: Uuid,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    let c = clean(input)?;
    let row: MessageTemplate = sqlx::query_as(&format!(
        "INSERT INTO message_templates (id, organization_id, name, channel, subject, body, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(organization_id)
    .bind(&c.name)
    .bind(c.channel)
    .bind(&c.subject)
    .bind(&c.body)
    .bind(actor_id)
    .fetch_one(pool)
    .await
    .map_err(duplicate)?;
    audit(
        pool,
        organization_id,
        actor_id,
        actions::MESSAGE_TEMPLATE_CREATED,
        &row,
        ctx,
    )
    .await?;
    Ok(row.with_placeholders())
}

async fn update_in(
    pool: &PgPool,
    organization_id: Option<Uuid>,
    actor_id: Uuid,
    id: Uuid,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    let c = clean(input)?;
    let row: MessageTemplate = sqlx::query_as(&format!(
        "UPDATE message_templates SET name = $3, channel = $4, subject = $5, body = $6
          WHERE id = $1 AND organization_id IS NOT DISTINCT FROM $2 AND deleted_at IS NULL
          RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(organization_id)
    .bind(&c.name)
    .bind(c.channel)
    .bind(&c.subject)
    .bind(&c.body)
    .fetch_optional(pool)
    .await
    .map_err(duplicate)?
    .ok_or(Error::NotFound("template"))?;
    audit(
        pool,
        organization_id,
        actor_id,
        actions::MESSAGE_TEMPLATE_UPDATED,
        &row,
        ctx,
    )
    .await?;
    Ok(row.with_placeholders())
}

async fn delete_in(
    pool: &PgPool,
    organization_id: Option<Uuid>,
    actor_id: Uuid,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    let row: MessageTemplate = sqlx::query_as(&format!(
        "UPDATE message_templates SET deleted_at = now()
          WHERE id = $1 AND organization_id IS NOT DISTINCT FROM $2 AND deleted_at IS NULL
          RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("template"))?;
    audit(
        pool,
        organization_id,
        actor_id,
        actions::MESSAGE_TEMPLATE_DELETED,
        &row,
        ctx,
    )
    .await
}

async fn audit(
    pool: &PgPool,
    organization_id: Option<Uuid>,
    actor_id: Uuid,
    action: &'static str,
    row: &MessageTemplate,
    ctx: &RequestContext,
) -> Result<()> {
    let mut event = AuditEvent::by_user(actor_id, action)
        .target("message_template", row.id)
        .context(ctx)
        .metadata(json!({
            "name": row.name,
            "channel": row.channel,
            "kivanta_default": row.kivanta_default,
        }));
    if let Some(org) = organization_id {
        event = event.organization(org);
    }
    kivanta_audit::record(pool, &event).await?;
    Ok(())
}

// ---- Previews ------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutomaticMessage {
    /// The SMS receipt a payer gets when a payment succeeds.
    PaymentReceipt,
    /// A reminder about an open invoice (the business's chosen wording).
    InvoiceReminder,
}

/// What to preview: text being written, a saved template, or one of the
/// messages Kivanta sends for the business. Placeholders without a value get
/// example values.
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct PreviewInput {
    #[serde(default)]
    pub channel: Channel,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub template_id: Option<Uuid>,
    #[serde(default)]
    pub variables: HashMap<String, String>,
    #[serde(default)]
    pub automatic: Option<AutomaticMessage>,
}

/// A message as the customer will receive it.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MessagePreview {
    pub channel: Channel,
    /// Email subject.
    pub subject: Option<String>,
    pub body: String,
    /// Credits one message like this uses.
    pub credits: i32,
    /// SMS characters (counted as the network counts them).
    pub characters: usize,
}

fn examples(business: &str, base_url: &str) -> HashMap<String, String> {
    let today = billing::kampala_today();
    HashMap::from([
        ("customer_name".into(), "Nakato Grace".into()),
        ("invoice_number".into(), "INV-0042".into()),
        ("amount".into(), "25,000".into()),
        (
            "due_date".into(),
            invoice_reminders::date_text_for(today + chrono::Duration::days(3)),
        ),
        ("pay_link".into(), format!("{base_url}/pay/example")),
        ("business".into(), business.to_owned()),
    ])
}

/// Renders a preview for an organisation (`organization_id`) or, from Control,
/// for Kivanta's defaults (`None`; the business is shown as "Your business").
pub async fn preview(
    pool: &PgPool,
    organization_id: Option<Uuid>,
    input: PreviewInput,
    base_url: &str,
) -> Result<MessagePreview> {
    let business: String = match organization_id {
        Some(id) => {
            sqlx::query_scalar("SELECT name FROM organizations WHERE id = $1")
                .bind(id)
                .fetch_one(pool)
                .await?
        }
        None => "Your business".into(),
    };
    let mut values = examples(&business, base_url);
    for (k, v) in &input.variables {
        if !v.trim().is_empty() {
            values.insert(k.clone(), v.clone());
        }
    }
    let template = |id: Uuid| async move {
        sqlx::query_as::<_, (Channel, Option<String>, String)>(
            "SELECT channel, subject, body FROM message_templates
              WHERE id = $1 AND deleted_at IS NULL
                AND (organization_id IS NULL OR organization_id IS NOT DISTINCT FROM $2)",
        )
        .bind(id)
        .bind(organization_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| Error::validation("template_id", "is not a template you can use"))
    };
    let (channel, subject, body) = match (input.automatic, input.template_id) {
        (Some(AutomaticMessage::PaymentReceipt), _) => (
            Channel::Sms,
            None,
            messages::receipt_text(&business, 25_000, "MP241218.1530.A12345"),
        ),
        (Some(AutomaticMessage::InvoiceReminder), _) => {
            let chosen: Option<Uuid> = match organization_id {
                Some(org) => sqlx::query_scalar(
                    "SELECT invoice_reminder_template_id FROM notification_settings
                      WHERE organization_id = $1",
                )
                .bind(org)
                .fetch_optional(pool)
                .await?
                .flatten(),
                None => None,
            };
            let custom = match chosen {
                Some(id) => template(id).await.ok().filter(|t| t.0 == input.channel),
                None => None,
            };
            match custom {
                Some(t) => t,
                None => {
                    let today = billing::kampala_today();
                    let body = invoice_reminders::standard_wording(
                        &business,
                        42,
                        25_000,
                        Some(today + chrono::Duration::days(3)),
                        today,
                        &format!("{base_url}/pay/example"),
                    );
                    let subject = (input.channel == Channel::Email)
                        .then(|| invoice_reminders::standard_subject(&business, 42));
                    (input.channel, subject, body)
                }
            }
        }
        (None, Some(id)) => template(id).await?,
        (None, None) => (
            input.channel,
            input.subject.clone(),
            input.body.clone().unwrap_or_default(),
        ),
    };
    let body = templates::fill_for_preview(&body, &values);
    let subject = subject.map(|s| templates::fill_for_preview(&s, &values));
    let characters = body.chars().count();
    let credits = match channel {
        Channel::Sms => sms_segments(&body).max(1) as i32,
        Channel::Email => 1,
    };
    Ok(MessagePreview {
        channel,
        subject,
        body,
        credits,
        characters,
    })
}

// ---- Control (platform staff) -------------------------------------------------
// Callers check the platform permission first.

/// A template with the organisation it belongs to (none for Kivanta's defaults).
#[derive(Debug, Clone, Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct ControlMessageTemplate {
    #[sqlx(flatten)]
    #[serde(flatten)]
    pub template: MessageTemplate,
    pub organization_id: Option<Uuid>,
    pub organization_name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct ControlTemplateFilter {
    /// Only this organisation's templates.
    pub organization_id: Option<Uuid>,
    /// Matches the template or organisation name.
    pub q: Option<String>,
}

/// Kivanta's defaults, then every organisation's live templates (at most 500).
pub async fn control_list(
    pool: &PgPool,
    filter: &ControlTemplateFilter,
) -> Result<Vec<ControlMessageTemplate>> {
    let q = filter
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(|q| format!("%{}%", q.replace(['%', '_', '\\'], "")));
    let rows: Vec<ControlMessageTemplate> = sqlx::query_as(
        "SELECT t.id, t.name, t.channel, t.subject, t.body,
                t.organization_id IS NULL AS kivanta_default, t.created_at, t.updated_at,
                t.organization_id, o.name AS organization_name
           FROM message_templates t LEFT JOIN organizations o ON o.id = t.organization_id
          WHERE t.deleted_at IS NULL
            AND ($1::uuid IS NULL OR t.organization_id = $1)
            AND ($2::text IS NULL OR t.name ILIKE $2 OR o.name ILIKE $2)
          ORDER BY t.organization_id IS NULL DESC, lower(o.name), lower(t.name) LIMIT 500",
    )
    .bind(filter.organization_id)
    .bind(q)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|mut r| {
            r.template = r.template.with_placeholders();
            r
        })
        .collect())
}

/// Staff add one of Kivanta's default templates.
pub async fn control_create(
    pool: &PgPool,
    staff_id: Uuid,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    create_in(pool, None, staff_id, input, ctx).await
}

async fn owner_of(pool: &PgPool, id: Uuid) -> Result<Option<Uuid>> {
    sqlx::query_scalar::<_, Option<Uuid>>(
        "SELECT organization_id FROM message_templates WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("template"))
}

/// Staff edit a default or an organisation's template (for example, to remove
/// misleading text). Audited by the staff member.
pub async fn control_update(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    input: MessageTemplateInput,
    ctx: &RequestContext,
) -> Result<MessageTemplate> {
    let organization_id = owner_of(pool, id).await?;
    update_in(pool, organization_id, staff_id, id, input, ctx).await
}

pub async fn control_delete(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    let organization_id = owner_of(pool, id).await?;
    delete_in(pool, organization_id, staff_id, id, ctx).await
}
