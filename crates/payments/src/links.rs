//! Payment links and branch QR codes.
//!
//! A link has a public, unguessable slug (`/pay/<slug>`). A customer opens it,
//! enters their number (and the amount, for open-amount links such as a branch
//! QR code) and approves the request on their phone. The public endpoints show
//! only what the checkout needs and never reveal other payments.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum, validation::Validator};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    Currency, Money, PaymentStatus,
    business::{active_branch, business_environment},
    engine::{self, CreatePaymentInput, MAX_AMOUNT_MINOR, Origin, PaymentSource, Providers},
};

text_enum! {
    pub enum LinkStatus {
        Active => "active",
        Disabled => "disabled",
    }
}

text_enum! {
    pub enum LinkPurpose {
        Link => "link",
        BranchQr => "branch_qr",
        Invoice => "invoice",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PaymentLink {
    pub id: Uuid,
    pub slug: String,
    pub purpose: LinkPurpose,
    pub title: String,
    pub description: Option<String>,
    /// `null` means the payer enters the amount.
    pub amount_minor: Option<i64>,
    pub currency: String,
    pub branch_id: Option<Uuid>,
    pub status: LinkStatus,
    pub created_at: DateTime<Utc>,
}

const COLUMNS: &str =
    "id, slug, purpose, title, description, amount_minor, currency, branch_id, status, created_at";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateLinkInput {
    pub title: String,
    pub description: Option<String>,
    /// Fixed amount in UGX; omit to let the payer enter it.
    pub amount_minor: Option<i64>,
    pub branch_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct LinkStatusInput {
    pub status: LinkStatus,
}

fn new_slug() -> String {
    Uuid::new_v4().simple().to_string()[..16].to_owned()
}

async fn audit(
    pool: &PgPool,
    access: &MembershipAccess,
    action: &'static str,
    link: &PaymentLink,
    ctx: &RequestContext,
) -> Result<()> {
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(access.user_id, action)
            .organization(access.organization_id)
            .target("payment_link", link.id)
            .context(ctx)
            .metadata(json!({ "title": link.title, "amount_minor": link.amount_minor })),
    )
    .await?;
    Ok(())
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    input: CreateLinkInput,
    ctx: &RequestContext,
) -> Result<PaymentLink> {
    access.require(Permission::PaymentsCreate)?;
    business_environment(pool, access.organization_id).await?;
    let title = input.title.trim().to_owned();
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_owned);
    let mut v = Validator::new();
    v.length("title", &title, 2, 80);
    if let Some(d) = &description {
        v.length("description", d, 1, 160);
    }
    if let Some(amount) = input.amount_minor {
        v.check(
            (1..=MAX_AMOUNT_MINOR).contains(&amount),
            "amount_minor",
            "must be between 1 and 10000000",
        );
    }
    v.finish()?;
    if let Some(branch) = input.branch_id {
        active_branch(pool, access.organization_id, branch).await?;
    }
    crate::plan_limits::check(
        pool,
        access.organization_id,
        crate::plan_limits::Limit::ActivePaymentLinks,
    )
    .await?;
    let link = sqlx::query_as::<_, PaymentLink>(&format!(
        "INSERT INTO payment_links (id, organization_id, branch_id, slug, title, description, amount_minor, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(access.organization_id)
    .bind(input.branch_id)
    .bind(new_slug())
    .bind(&title)
    .bind(&description)
    .bind(input.amount_minor)
    .bind(access.user_id)
    .fetch_one(pool)
    .await?;
    audit(pool, access, actions::PAYMENT_LINK_CREATED, &link, ctx).await?;
    Ok(link)
}

/// The branch's QR code link (open amount), created the first time it is asked for.
pub async fn branch_qr(
    pool: &PgPool,
    access: &MembershipAccess,
    branch_id: Uuid,
    ctx: &RequestContext,
) -> Result<PaymentLink> {
    access.require(Permission::PaymentsCreate)?;
    business_environment(pool, access.organization_id).await?;
    if let Some(existing) = sqlx::query_as::<_, PaymentLink>(&format!(
        "SELECT {COLUMNS} FROM payment_links
          WHERE branch_id = $1 AND organization_id = $2 AND purpose = 'branch_qr'"
    ))
    .bind(branch_id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?
    {
        return Ok(existing);
    }
    active_branch(pool, access.organization_id, branch_id).await?;
    let name: String = sqlx::query_scalar("SELECT name FROM branches WHERE id = $1")
        .bind(branch_id)
        .fetch_one(pool)
        .await?;
    let inserted = sqlx::query_as::<_, PaymentLink>(&format!(
        "INSERT INTO payment_links (id, organization_id, branch_id, slug, purpose, title, created_by)
         VALUES ($1, $2, $3, $4, 'branch_qr', $5, $6)
         ON CONFLICT DO NOTHING RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(access.organization_id)
    .bind(branch_id)
    .bind(new_slug())
    .bind(format!("Pay at {name}").chars().take(80).collect::<String>())
    .bind(access.user_id)
    .fetch_optional(pool)
    .await?;
    match inserted {
        Some(link) => {
            audit(pool, access, actions::PAYMENT_LINK_CREATED, &link, ctx).await?;
            Ok(link)
        }
        // Created concurrently by someone else.
        None => Box::pin(branch_qr(pool, access, branch_id, ctx)).await,
    }
}

pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<PaymentLink>> {
    access.require(Permission::TransactionsRead)?;
    Ok(sqlx::query_as::<_, PaymentLink>(&format!(
        "SELECT {COLUMNS} FROM payment_links WHERE organization_id = $1 ORDER BY created_at DESC"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

/// Invoice links are opened and closed only by their invoice.
pub async fn set_status(
    pool: &PgPool,
    access: &MembershipAccess,
    link_id: Uuid,
    input: LinkStatusInput,
    ctx: &RequestContext,
) -> Result<PaymentLink> {
    access.require(Permission::PaymentsCreate)?;
    if input.status == LinkStatus::Active {
        crate::plan_limits::check(
            pool,
            access.organization_id,
            crate::plan_limits::Limit::ActivePaymentLinks,
        )
        .await?;
    }
    let link = sqlx::query_as::<_, PaymentLink>(&format!(
        "UPDATE payment_links SET status = $3
          WHERE id = $1 AND organization_id = $2 AND status <> $3 AND purpose <> 'invoice'
        RETURNING {COLUMNS}"
    ))
    .bind(link_id)
    .bind(access.organization_id)
    .bind(input.status)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("payment link"))?;
    let action = match input.status {
        LinkStatus::Active => actions::PAYMENT_LINK_ENABLED,
        LinkStatus::Disabled => actions::PAYMENT_LINK_DISABLED,
    };
    audit(pool, access, action, &link, ctx).await?;
    Ok(link)
}

// ---------------------------------------------------------------------------
// Public checkout

/// What the checkout page shows. Nothing about other payments or the business's account.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PublicLink {
    pub title: String,
    pub description: Option<String>,
    pub amount_minor: Option<i64>,
    pub currency: String,
    pub business_name: String,
    pub branch_name: Option<String>,
    /// True until the business is verified: payments go to the provider's sandbox.
    pub test_mode: bool,
    /// Set when the link belongs to an invoice.
    pub invoice: Option<crate::invoices::PublicInvoice>,
}

#[derive(sqlx::FromRow)]
struct LinkRow {
    id: Uuid,
    organization_id: Uuid,
    branch_id: Option<Uuid>,
    title: String,
    description: Option<String>,
    amount_minor: Option<i64>,
    currency: String,
    business_name: String,
    branch_name: Option<String>,
}

async fn active_link(pool: &PgPool, slug: &str) -> Result<LinkRow> {
    sqlx::query_as::<_, LinkRow>(
        "SELECT l.id, l.organization_id, l.branch_id, l.title, l.description, l.amount_minor,
                l.currency, o.name AS business_name, b.name AS branch_name
           FROM payment_links l
           JOIN organizations o ON o.id = l.organization_id
           LEFT JOIN branches b ON b.id = l.branch_id
          WHERE l.slug = $1 AND l.status = 'active' AND o.status = 'active'
            AND o.deleted_at IS NULL AND (b.id IS NULL OR b.status = 'active')",
    )
    .bind(slug)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("payment link"))
}

pub async fn public_get(pool: &PgPool, slug: &str) -> Result<PublicLink> {
    let link = active_link(pool, slug).await?;
    let environment = business_environment(pool, link.organization_id).await?;
    let invoice = crate::invoices::public_for_link(pool, link.id).await?;
    Ok(PublicLink {
        title: link.title,
        description: link.description,
        amount_minor: link.amount_minor,
        currency: link.currency,
        business_name: link.business_name,
        branch_name: link.branch_name,
        test_mode: environment == Environment::Sandbox,
        invoice,
    })
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct PublicPayInput {
    pub phone: String,
    /// Required when the link has no fixed amount; ignored otherwise.
    pub amount_minor: Option<i64>,
    /// Generated by the checkout page, so a double click doesn't charge twice.
    pub idempotency_key: String,
}

/// The status a payer sees on the checkout page.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PublicPayment {
    pub id: Uuid,
    pub status: PaymentStatus,
    pub amount: Money,
    pub failure_reason: Option<String>,
    /// A plain explanation to show the payer when the payment failed.
    pub failure_message: Option<String>,
}

fn public_view(p: &engine::Payment) -> PublicPayment {
    PublicPayment {
        id: p.id,
        status: p.status,
        amount: p.amount,
        failure_reason: p.failure_reason.clone(),
        failure_message: p.failure_message.clone(),
    }
}

pub async fn public_pay(
    pool: &PgPool,
    providers: &Providers,
    slug: &str,
    input: PublicPayInput,
) -> Result<PublicPayment> {
    let link = active_link(pool, slug).await?;
    let environment = business_environment(pool, link.organization_id).await?;
    let amount = match link.amount_minor {
        Some(fixed) => fixed,
        None => input
            .amount_minor
            .ok_or_else(|| Error::validation("amount_minor", "enter the amount to pay"))?,
    };
    let origin = Origin {
        organization_id: link.organization_id,
        environment,
        source: PaymentSource::PaymentLink,
        project_id: None,
        credential_id: None,
        branch_id: link.branch_id,
        payment_link_id: Some(link.id),
        created_by: None,
    };
    let key = format!("link:{}:{}", link.id, input.idempotency_key);
    let description = link
        .description
        .clone()
        .unwrap_or_else(|| link.title.clone());
    let (payment, _) = engine::create_from(
        pool,
        providers,
        &origin,
        Some(&key),
        CreatePaymentInput {
            amount_minor: amount,
            currency: link.currency,
            phone: input.phone,
            description: description.chars().take(160).collect(),
            provider: None,
        },
    )
    .await?;
    Ok(public_view(&payment))
}

/// Status of a payment made through this link. Payment ids are random UUIDs.
pub async fn public_status(pool: &PgPool, slug: &str, payment_id: Uuid) -> Result<PublicPayment> {
    let row: Option<(Uuid, PaymentStatus, i64, Option<String>)> = sqlx::query_as(
        "SELECT p.id, p.status, p.amount_minor, p.failure_reason
           FROM payments p JOIN payment_links l ON l.id = p.payment_link_id
          WHERE p.id = $1 AND l.slug = $2",
    )
    .bind(payment_id)
    .bind(slug)
    .fetch_optional(pool)
    .await?;
    let (id, status, amount, failure_reason) = row.ok_or(Error::NotFound("payment"))?;
    Ok(PublicPayment {
        id,
        status,
        amount: Money::new(amount, Currency::Ugx),
        failure_message: engine::failure_message(status, failure_reason.as_deref()),
        failure_reason,
    })
}
