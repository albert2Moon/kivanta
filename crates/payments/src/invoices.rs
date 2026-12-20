//! Invoices: itemised bills, numbered per business, each paid through its own
//! payment link. [`settle`] runs inside the transaction that confirms a payment.

use chrono::{DateTime, NaiveDate, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum, validation::Validator};
use kivanta_providers::Msisdn;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    business::{active_branch, business_environment},
    engine::MAX_AMOUNT_MINOR,
};

text_enum! {
    pub enum InvoiceStatus {
        Open => "open",
        Paid => "paid",
        Void => "void",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct InvoiceItem {
    pub description: String,
    pub quantity: i64,
    /// UGX per unit.
    pub unit_amount_minor: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Invoice {
    pub id: Uuid,
    /// Shown as `INV-0001`.
    pub number: i32,
    pub customer_name: String,
    /// Masked, e.g. `256*******456`.
    pub customer_phone: Option<String>,
    pub customer_email: Option<String>,
    #[sqlx(json)]
    pub items: Vec<InvoiceItem>,
    pub total_minor: i64,
    pub currency: String,
    pub due_date: Option<NaiveDate>,
    pub note: Option<String>,
    pub status: InvoiceStatus,
    pub branch_id: Option<Uuid>,
    /// Public checkout slug: `/pay/<slug>`.
    pub link_slug: String,
    pub paid_payment_id: Option<Uuid>,
    pub paid_at: Option<DateTime<Utc>>,
    /// A payment that arrived after the invoice was voided.
    pub late_payment_id: Option<Uuid>,
    /// `awaiting` (an owner decides), `kept`, `refunding`, `refunded` or
    /// `refund_failed` (the money is back with the business).
    pub late_payment_state: Option<String>,
    pub created_at: DateTime<Utc>,
}

const SELECT: &str = "SELECT i.id, i.number, i.customer_name,
        CASE WHEN i.customer_phone IS NULL THEN NULL ELSE '256*******' || right(i.customer_phone, 3) END AS customer_phone,
        i.customer_email, i.items, i.total_minor, i.currency, i.due_date, i.note, i.status,
        i.branch_id, l.slug AS link_slug, i.paid_payment_id, i.paid_at,
        i.late_payment_id, i.late_payment_state, i.created_at
   FROM invoices i JOIN payment_links l ON l.id = i.payment_link_id";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateInvoiceInput {
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub customer_email: Option<String>,
    pub items: Vec<InvoiceItem>,
    pub due_date: Option<NaiveDate>,
    pub note: Option<String>,
    pub branch_id: Option<Uuid>,
}

fn non_empty(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    input: CreateInvoiceInput,
    ctx: &RequestContext,
) -> Result<Invoice> {
    access.require(Permission::PaymentsCreate)?;
    business_environment(pool, access.organization_id).await?;
    crate::plan_limits::check(
        pool,
        access.organization_id,
        crate::plan_limits::Limit::InvoicesPerMonth,
    )
    .await?;
    let name = input.customer_name.trim().to_owned();
    let email = non_empty(&input.customer_email);
    let note = non_empty(&input.note);
    let phone = non_empty(&input.customer_phone);
    let mut v = Validator::new();
    v.length("customer_name", &name, 2, 120);
    let parsed_phone = phone.as_deref().map(Msisdn::parse_ug);
    v.check(
        !matches!(parsed_phone, Some(Err(_))),
        "customer_phone",
        "must be a Ugandan mobile number",
    );
    if let Some(e) = &email {
        v.check(
            e.contains('@') && e.len() <= 254,
            "customer_email",
            "must be an email address",
        );
    }
    if let Some(n) = &note {
        v.length("note", n, 1, 500);
    }
    v.check(
        (1..=50).contains(&input.items.len()),
        "items",
        "add between 1 and 50 items",
    );
    let mut total: i64 = 0;
    let mut items = Vec::with_capacity(input.items.len());
    for (i, item) in input.items.iter().enumerate() {
        let description = item.description.trim().to_owned();
        v.length(&format!("items[{i}].description"), &description, 1, 120)
            .check(
                (1..=10_000).contains(&item.quantity),
                &format!("items[{i}].quantity"),
                "must be between 1 and 10000",
            )
            .check(
                (1..=MAX_AMOUNT_MINOR).contains(&item.unit_amount_minor),
                &format!("items[{i}].unit_amount_minor"),
                "must be between 1 and 10000000",
            );
        total = total.saturating_add(item.quantity.saturating_mul(item.unit_amount_minor));
        items.push(InvoiceItem {
            description,
            quantity: item.quantity,
            unit_amount_minor: item.unit_amount_minor,
        });
    }
    v.check(
        total <= MAX_AMOUNT_MINOR,
        "items",
        "the total must be at most UGX 10,000,000",
    );
    v.finish()?;
    if let Some(branch) = input.branch_id {
        active_branch(pool, access.organization_id, branch).await?;
    }
    let phone = match parsed_phone {
        Some(Ok(m)) => Some(m.as_str().to_owned()),
        _ => None,
    };

    let mut tx = pool.begin().await?;
    // Serialise numbering per business.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 7))")
        .bind(access.organization_id)
        .execute(&mut *tx)
        .await?;
    let number: i32 = sqlx::query_scalar(
        "SELECT COALESCE(max(number), 0) + 1 FROM invoices WHERE organization_id = $1",
    )
    .bind(access.organization_id)
    .fetch_one(&mut *tx)
    .await?;
    let link_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO payment_links (id, organization_id, branch_id, slug, purpose, title, description, amount_minor, created_by)
         VALUES ($1, $2, $3, $4, 'invoice', $5, $6, $7, $8)",
    )
    .bind(link_id)
    .bind(access.organization_id)
    .bind(input.branch_id)
    .bind(Uuid::new_v4().simple().to_string()[..16].to_owned())
    .bind(format!("Invoice INV-{number:04}"))
    .bind(format!("Invoice INV-{number:04} for {name}").chars().take(160).collect::<String>())
    .bind(total)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO invoices (id, organization_id, branch_id, number, customer_name, customer_phone,
            customer_email, items, total_minor, due_date, note, payment_link_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(access.organization_id)
    .bind(input.branch_id)
    .bind(number)
    .bind(&name)
    .bind(&phone)
    .bind(&email)
    .bind(sqlx::types::Json(&items))
    .bind(total)
    .bind(input.due_date)
    .bind(&note)
    .bind(link_id)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::INVOICE_CREATED)
            .organization(access.organization_id)
            .target("invoice", id)
            .context(ctx)
            .metadata(json!({ "number": number, "total_minor": total })),
    )
    .await?;
    tx.commit().await?;
    get(pool, access, id).await
}

pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<Invoice>> {
    access.require(Permission::TransactionsRead)?;
    Ok(sqlx::query_as::<_, Invoice>(&format!(
        "{SELECT} WHERE i.organization_id = $1 ORDER BY i.number DESC LIMIT 500"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &PgPool, access: &MembershipAccess, invoice_id: Uuid) -> Result<Invoice> {
    access.require(Permission::TransactionsRead)?;
    sqlx::query_as::<_, Invoice>(&format!(
        "{SELECT} WHERE i.id = $1 AND i.organization_id = $2"
    ))
    .bind(invoice_id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("invoice"))
}

/// Cancels an open invoice and closes its payment link. Paid invoices can't be voided.
pub async fn void(
    pool: &PgPool,
    access: &MembershipAccess,
    invoice_id: Uuid,
    ctx: &RequestContext,
) -> Result<Invoice> {
    access.require(Permission::PaymentsCreate)?;
    let mut tx = pool.begin().await?;
    let link: Option<Uuid> = sqlx::query_scalar(
        "UPDATE invoices SET status = 'void', voided_at = now()
          WHERE id = $1 AND organization_id = $2 AND status = 'open' RETURNING payment_link_id",
    )
    .bind(invoice_id)
    .bind(access.organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let link = link.ok_or_else(|| Error::Conflict("only open invoices can be voided".into()))?;
    sqlx::query("UPDATE payment_links SET status = 'disabled' WHERE id = $1")
        .bind(link)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::INVOICE_VOIDED)
            .organization(access.organization_id)
            .target("invoice", invoice_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    get(pool, access, invoice_id).await
}

/// Marks the invoice behind `payment_link_id` paid and closes its link. Called in
/// the transaction that records a provider-confirmed payment.
pub(crate) async fn settle(
    conn: &mut PgConnection,
    payment_link_id: Uuid,
    payment_id: Uuid,
) -> Result<()> {
    let settled = sqlx::query(
        "UPDATE invoices SET status = 'paid', paid_at = now(), paid_payment_id = $2
          WHERE payment_link_id = $1 AND status = 'open'",
    )
    .bind(payment_link_id)
    .bind(payment_id)
    .execute(&mut *conn)
    .await?;
    if settled.rows_affected() == 1 {
        sqlx::query("UPDATE payment_links SET status = 'disabled' WHERE id = $1")
            .bind(payment_link_id)
            .execute(&mut *conn)
            .await?;
        return Ok(());
    }
    // Paid after it was voided: the money is collected as usual and an owner
    // decides whether to keep it or refund it (see `crate::refunds`).
    sqlx::query(
        "UPDATE invoices SET late_payment_id = $2, late_payment_state = 'awaiting'
          WHERE payment_link_id = $1 AND status = 'void' AND late_payment_id IS NULL",
    )
    .bind(payment_link_id)
    .bind(payment_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// What the public checkout shows for an invoice.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PublicInvoice {
    pub number: i32,
    pub customer_name: String,
    pub items: Vec<InvoiceItem>,
    pub due_date: Option<NaiveDate>,
    pub note: Option<String>,
}

#[derive(sqlx::FromRow)]
struct PublicInvoiceRow {
    number: i32,
    customer_name: String,
    items: sqlx::types::Json<Vec<InvoiceItem>>,
    due_date: Option<NaiveDate>,
    note: Option<String>,
}

pub(crate) async fn public_for_link(pool: &PgPool, link_id: Uuid) -> Result<Option<PublicInvoice>> {
    let row = sqlx::query_as::<_, PublicInvoiceRow>(
        "SELECT number, customer_name, items, due_date, note FROM invoices WHERE payment_link_id = $1",
    )
    .bind(link_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| PublicInvoice {
        number: r.number,
        customer_name: r.customer_name,
        items: r.items.0,
        due_date: r.due_date,
        note: r.note,
    }))
}
