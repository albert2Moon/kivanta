//! Kivanta's own billing: a monthly plan per organisation.
//!
//! - Plans and prices come from `config/billing-plans.json`.
//! - Only verified organisations (live) are invoiced; test mode is free.
//! - One invoice per calendar month in Kampala time, issued by the worker on
//!   the first run of the month and due 7 days later. The first invoice after
//!   choosing a plan covers only the days left in that month.
//! - A changed plan applies from the next invoice.
//! - An invoice is paid with mobile money through the payment engine (source
//!   `billing`) and marked paid in the same transaction in which the provider
//!   confirms the payment. One payment attempt at a time per invoice.

use std::sync::OnceLock;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    PaymentStatus,
    engine::{self, CreatePaymentInput, Origin, PaymentSource, Providers},
};

const DAYS_TO_PAY: i64 = 7;

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Plan {
    pub code: String,
    pub name: String,
    /// UGX per month, whole shillings.
    pub monthly_amount_minor: i64,
    pub description: String,
    /// Optional features this plan includes, e.g. `custom_message_templates`.
    #[serde(default)]
    pub features: Vec<String>,
}

/// Lets an organisation write its own message templates.
pub const FEATURE_CUSTOM_TEMPLATES: &str = "custom_message_templates";

/// Whether the organisation's active plan includes `feature`.
pub async fn has_feature(pool: &PgPool, organization_id: Uuid, feature: &str) -> Result<bool> {
    let code: Option<String> = sqlx::query_scalar(
        "SELECT plan_code FROM subscriptions WHERE organization_id = $1 AND status = 'active'",
    )
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    Ok(code
        .and_then(|c| plan(&c))
        .is_some_and(|p| p.features.iter().any(|f| f == feature)))
}

/// Names of the plans that include `feature`, cheapest first.
pub fn plans_with(feature: &str) -> Vec<String> {
    let mut found: Vec<&Plan> = plans()
        .iter()
        .filter(|p| p.features.iter().any(|f| f == feature))
        .collect();
    found.sort_by_key(|p| p.monthly_amount_minor);
    found.into_iter().map(|p| p.name.clone()).collect()
}

#[derive(Deserialize)]
struct PlanFile {
    plans: Vec<Plan>,
}

pub fn plans() -> &'static [Plan] {
    static PLANS: OnceLock<Vec<Plan>> = OnceLock::new();
    PLANS.get_or_init(|| {
        let file: PlanFile =
            serde_json::from_str(include_str!("../../../config/billing-plans.json"))
                .expect("config/billing-plans.json is invalid");
        file.plans
    })
}

pub fn plan(code: &str) -> Option<&'static Plan> {
    plans().iter().find(|p| p.code == code)
}

/// Today's date in Kampala.
pub fn kampala_today() -> NaiveDate {
    // Africa/Kampala is UTC+3 all year (no daylight saving).
    (Utc::now() + chrono::Duration::hours(3)).date_naive()
}

fn month_bounds(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let start = day.with_day(1).expect("first of month");
    let next = if start.month() == 12 {
        NaiveDate::from_ymd_opt(start.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(start.year(), start.month() + 1, 1)
    }
    .expect("next month");
    (start, next.pred_opt().expect("last of month"))
}

/// The amount for the part of `start..=end`'s month from `from` on, rounded
/// to the nearest shilling.
pub fn prorate(monthly: i64, from: NaiveDate) -> i64 {
    let (start, end) = month_bounds(from);
    let days = (end - start).num_days() + 1;
    let billed = (end - from).num_days() + 1;
    ((monthly * billed) as f64 / days as f64).round() as i64
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Subscription {
    pub plan_code: String,
    /// `active` or `cancelled`.
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub cancelled_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BillingInvoice {
    pub id: Uuid,
    pub organization_id: Uuid,
    /// Shown as `KV-000123`.
    pub number: i64,
    pub plan_code: String,
    pub plan_name: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub amount_minor: i64,
    pub currency: String,
    pub due_date: NaiveDate,
    /// `open`, `paid` or `void`.
    pub status: String,
    /// Open and past its due date.
    pub overdue: bool,
    /// The latest payment attempt, if any.
    pub payment_id: Option<Uuid>,
    pub payment_status: Option<PaymentStatus>,
    pub paid_at: Option<DateTime<Utc>>,
    pub void_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

const INVOICE_SELECT: &str = "SELECT i.id, i.organization_id, i.number, i.plan_code, i.plan_name,
        i.period_start, i.period_end, i.amount_minor, i.currency, i.due_date, i.status,
        (i.status = 'open' AND i.due_date < (now() AT TIME ZONE 'Africa/Kampala')::date) AS overdue,
        lp.id AS payment_id, lp.status AS payment_status, i.paid_at, i.void_reason, i.created_at
   FROM billing_invoices i
   LEFT JOIN LATERAL (
        SELECT p.id, p.status FROM billing_invoice_payments bp JOIN payments p ON p.id = bp.payment_id
         WHERE bp.invoice_id = i.id ORDER BY p.created_at DESC LIMIT 1) lp ON true";

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct BillingOverview {
    pub plans: Vec<Plan>,
    pub subscription: Option<Subscription>,
    /// False until the organisation is verified: nothing is invoiced before.
    pub billed: bool,
    pub invoices: Vec<BillingInvoice>,
    /// Set while live payments are paused for an invoice more than
    /// `hold_after_days` overdue.
    pub hold: Option<crate::overdue::BillingHold>,
    pub hold_after_days: i64,
}

async fn is_live(conn: &mut PgConnection, organization_id: Uuid) -> Result<bool> {
    let verified: Option<String> = sqlx::query_scalar(
        "SELECT verification_status FROM organizations WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(verified.as_deref() == Some("verified"))
}

pub async fn overview(pool: &PgPool, access: &MembershipAccess) -> Result<BillingOverview> {
    access.require(Permission::BillingRead)?;
    let subscription = sqlx::query_as(
        "SELECT plan_code, status, started_at, cancelled_at FROM subscriptions WHERE organization_id = $1",
    )
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?;
    let invoices = sqlx::query_as(&format!(
        "{INVOICE_SELECT} WHERE i.organization_id = $1 ORDER BY i.period_start DESC LIMIT 60"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    Ok(BillingOverview {
        plans: plans().to_vec(),
        subscription,
        billed: is_live(&mut conn, access.organization_id).await?,
        invoices,
        hold: crate::overdue::hold_for(&mut conn, access.organization_id).await?,
        hold_after_days: crate::overdue::HOLD_AFTER_DAYS,
    })
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ChoosePlanInput {
    pub plan: String,
}

/// Starts or changes the plan. A live organisation without an invoice for this
/// month gets one at once, for the days left in it.
pub async fn choose_plan(
    pool: &PgPool,
    access: &MembershipAccess,
    input: ChoosePlanInput,
    ctx: &RequestContext,
) -> Result<BillingOverview> {
    access.require(Permission::BillingManage)?;
    let plan = plan(&input.plan)
        .ok_or_else(|| Error::validation("plan", "choose one of the plans on offer"))?;
    let mut tx = pool.begin().await?;
    let restarted: bool = sqlx::query_scalar(
        "INSERT INTO subscriptions (organization_id, plan_code, updated_by) VALUES ($1, $2, $3)
         ON CONFLICT (organization_id) DO UPDATE
            SET plan_code = $2, updated_by = $3,
                started_at = CASE WHEN subscriptions.status = 'cancelled' THEN now() ELSE subscriptions.started_at END,
                status = 'active', cancelled_at = NULL
         RETURNING started_at > now() - interval '1 minute'",
    )
    .bind(access.organization_id)
    .bind(&plan.code)
    .bind(access.user_id)
    .fetch_one(&mut *tx)
    .await?;
    if restarted {
        let today = kampala_today();
        issue_for(&mut tx, access.organization_id, plan, today, today).await?;
    }
    tx.commit().await?;
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(access.user_id, actions::BILLING_PLAN_CHOSEN)
            .organization(access.organization_id)
            .target("organization", access.organization_id)
            .context(ctx)
            .metadata(json!({ "plan": plan.code })),
    )
    .await?;
    overview(pool, access).await
}

pub async fn cancel(
    pool: &PgPool,
    access: &MembershipAccess,
    ctx: &RequestContext,
) -> Result<BillingOverview> {
    access.require(Permission::BillingManage)?;
    let updated = sqlx::query(
        "UPDATE subscriptions SET status = 'cancelled', cancelled_at = now(), updated_by = $2
          WHERE organization_id = $1 AND status = 'active'",
    )
    .bind(access.organization_id)
    .bind(access.user_id)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::Conflict("there is no active plan to cancel".into()));
    }
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(access.user_id, actions::BILLING_PLAN_CANCELLED)
            .organization(access.organization_id)
            .target("organization", access.organization_id)
            .context(ctx),
    )
    .await?;
    overview(pool, access).await
}

/// Issues this month's invoice for one organisation if it is live and has none.
/// A plan started during this month (`started`) is billed from that day on.
async fn issue_for(
    conn: &mut PgConnection,
    organization_id: Uuid,
    plan: &Plan,
    today: NaiveDate,
    started: NaiveDate,
) -> Result<bool> {
    if !is_live(conn, organization_id).await? {
        return Ok(false);
    }
    let (start, end) = month_bounds(today);
    let (period_start, amount) = if started > start && started <= end {
        (started, prorate(plan.monthly_amount_minor, started))
    } else {
        (start, plan.monthly_amount_minor)
    };
    if amount <= 0 {
        return Ok(false);
    }
    // One invoice per month: the unique key is on the month's first billed day,
    // so check the whole month.
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM billing_invoices
                         WHERE organization_id = $1 AND period_start BETWEEN $2 AND $3)",
    )
    .bind(organization_id)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *conn)
    .await?;
    if exists {
        return Ok(false);
    }
    let inserted = sqlx::query(
        "INSERT INTO billing_invoices (id, organization_id, plan_code, plan_name, period_start,
                                       period_end, amount_minor, due_date)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (organization_id, period_start) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(organization_id)
    .bind(&plan.code)
    .bind(&plan.name)
    .bind(period_start)
    .bind(end)
    .bind(amount)
    .bind(today + chrono::Duration::days(DAYS_TO_PAY))
    .execute(&mut *conn)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

/// Worker job: issues this month's invoice for every active, live subscription
/// that has none yet. Safe to run often and on several workers.
pub async fn issue_due(pool: &PgPool, today: NaiveDate) -> Result<u64> {
    let subscriptions: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
        "SELECT s.organization_id, s.plan_code, (s.started_at AT TIME ZONE 'Africa/Kampala')::date
           FROM subscriptions s
           JOIN organizations o ON o.id = s.organization_id
          WHERE s.status = 'active' AND o.status = 'active' AND o.deleted_at IS NULL
            AND o.verification_status = 'verified'",
    )
    .fetch_all(pool)
    .await?;
    let mut issued = 0;
    for (organization_id, code, started) in subscriptions {
        let Some(plan) = plan(&code) else {
            tracing::warn!(%organization_id, plan = %code, "subscription to a plan that no longer exists");
            continue;
        };
        let mut conn = pool.acquire().await?;
        if issue_for(&mut conn, organization_id, plan, today, started).await? {
            issued += 1;
        }
    }
    Ok(issued)
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct PayInvoiceInput {
    /// The MTN Mobile Money number that pays.
    pub phone: String,
}

pub async fn pay(
    pool: &PgPool,
    providers: &Providers,
    access: &MembershipAccess,
    idempotency_key: Option<&str>,
    invoice_id: Uuid,
    input: PayInvoiceInput,
    ctx: &RequestContext,
) -> Result<BillingInvoice> {
    access.require(Permission::BillingManage)?;
    let invoice = get(pool, access.organization_id, invoice_id).await?;
    if invoice.status != "open" {
        return Err(Error::Conflict(format!(
            "this invoice is {}",
            invoice.status
        )));
    }
    if matches!(
        invoice.payment_status,
        Some(PaymentStatus::Created | PaymentStatus::Pending)
    ) {
        return Err(Error::Conflict(
            "a payment for this invoice is already waiting for approval".into(),
        ));
    }
    let origin = Origin {
        organization_id: access.organization_id,
        environment: Environment::Live,
        source: PaymentSource::Billing,
        project_id: None,
        credential_id: None,
        branch_id: None,
        payment_link_id: None,
        created_by: Some(access.user_id),
    };
    let (payment, created) = engine::create_from(
        pool,
        providers,
        &origin,
        idempotency_key,
        CreatePaymentInput {
            amount_minor: invoice.amount_minor,
            currency: invoice.currency.clone(),
            phone: input.phone,
            description: format!("Kivanta invoice KV-{:06}", invoice.number),
            provider: None,
        },
    )
    .await?;
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO billing_invoice_payments (payment_id, invoice_id) VALUES ($1, $2)
         ON CONFLICT (payment_id) DO NOTHING",
    )
    .bind(payment.id)
    .bind(invoice.id)
    .execute(&mut *tx)
    .await?;
    // The provider may have confirmed before the link existed.
    let status: PaymentStatus =
        sqlx::query_scalar("SELECT status FROM payments WHERE id = $1 FOR UPDATE")
            .bind(payment.id)
            .fetch_one(&mut *tx)
            .await?;
    if status == PaymentStatus::Succeeded {
        settle(&mut tx, payment.id).await?;
    }
    tx.commit().await?;
    if created {
        kivanta_audit::record(
            pool,
            &AuditEvent::by_user(access.user_id, actions::BILLING_PAYMENT_STARTED)
                .organization(access.organization_id)
                .target("billing_invoice", invoice.id)
                .context(ctx)
                .metadata(json!({ "payment_id": payment.id })),
        )
        .await?;
    }
    get(pool, access.organization_id, invoice.id).await
}

/// Marks the invoice paid once its payment is confirmed. Runs inside the
/// payment's transition.
pub(crate) async fn settle(conn: &mut PgConnection, payment_id: Uuid) -> Result<()> {
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE billing_invoices SET status = 'paid', paid_at = now(), paid_payment_id = $1
          WHERE id = (SELECT invoice_id FROM billing_invoice_payments WHERE payment_id = $1)
            AND status = 'open'
        RETURNING id",
    )
    .bind(payment_id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(invoice_id) = updated {
        let organization_id: Uuid =
            sqlx::query_scalar("SELECT organization_id FROM billing_invoices WHERE id = $1")
                .bind(invoice_id)
                .fetch_one(&mut *conn)
                .await?;
        // Paying the overdue invoice resumes live payments straight away.
        crate::overdue::release_if_settled(conn, organization_id, kampala_today()).await?;
    } else {
        let linked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM billing_invoice_payments WHERE payment_id = $1)",
        )
        .bind(payment_id)
        .fetch_one(&mut *conn)
        .await?;
        if linked {
            // Paid after the invoice was voided or already paid: needs a refund by staff.
            tracing::warn!(%payment_id, "billing payment confirmed for an invoice that is not open");
        }
    }
    Ok(())
}

async fn get(pool: &PgPool, organization_id: Uuid, id: Uuid) -> Result<BillingInvoice> {
    sqlx::query_as(&format!(
        "{INVOICE_SELECT} WHERE i.id = $1 AND i.organization_id = $2"
    ))
    .bind(id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("invoice"))
}

pub async fn invoice(pool: &PgPool, access: &MembershipAccess, id: Uuid) -> Result<BillingInvoice> {
    access.require(Permission::BillingRead)?;
    get(pool, access.organization_id, id).await
}

// ---- Control -------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ControlBillingInvoice {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub invoice: BillingInvoice,
    pub organization_name: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PlanCount {
    pub plan_code: String,
    pub active: i64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ControlBillingOverview {
    pub plans: Vec<Plan>,
    pub subscriptions: Vec<PlanCount>,
    /// Open invoices, UGX.
    pub open_minor: i64,
    /// Open and past due, UGX.
    pub overdue_minor: i64,
    /// Paid in the current Kampala month, UGX.
    pub paid_this_month_minor: i64,
    pub invoices: Vec<ControlBillingInvoice>,
    /// Organisations whose live payments are paused for an overdue invoice.
    pub holds: Vec<crate::overdue::ControlHold>,
    pub hold_after_days: i64,
}

pub async fn control_overview(pool: &PgPool) -> Result<ControlBillingOverview> {
    let subscriptions = sqlx::query_as(
        "SELECT plan_code, COUNT(*) AS active FROM subscriptions
          WHERE status = 'active' GROUP BY plan_code ORDER BY plan_code",
    )
    .fetch_all(pool)
    .await?;
    let (open_minor, overdue_minor, paid_this_month_minor): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount_minor) FILTER (WHERE status = 'open'), 0)::bigint,
                COALESCE(SUM(amount_minor) FILTER (WHERE status = 'open'
                    AND due_date < (now() AT TIME ZONE 'Africa/Kampala')::date), 0)::bigint,
                COALESCE(SUM(amount_minor) FILTER (WHERE status = 'paid'
                    AND date_trunc('month', paid_at AT TIME ZONE 'Africa/Kampala')
                      = date_trunc('month', now() AT TIME ZONE 'Africa/Kampala')), 0)::bigint
           FROM billing_invoices",
    )
    .fetch_one(pool)
    .await?;
    let invoices = sqlx::query_as(&format!(
        "SELECT x.*, o.name AS organization_name FROM ({INVOICE_SELECT}) x
           JOIN organizations o ON o.id = x.organization_id
          ORDER BY x.created_at DESC LIMIT 200"
    ))
    .fetch_all(pool)
    .await?;
    Ok(ControlBillingOverview {
        plans: plans().to_vec(),
        subscriptions,
        open_minor,
        overdue_minor,
        paid_this_month_minor,
        invoices,
        holds: crate::overdue::control_holds(pool).await?,
        hold_after_days: crate::overdue::HOLD_AFTER_DAYS,
    })
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct VoidBillingInvoiceInput {
    /// Why it is voided; 3–300 characters. Shown to the organisation.
    pub reason: String,
}

pub async fn control_void(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    input: VoidBillingInvoiceInput,
    ctx: &RequestContext,
) -> Result<()> {
    let reason = input.reason.trim();
    let n = reason.chars().count();
    if !(3..=300).contains(&n) {
        return Err(Error::validation("reason", "must be 3 to 300 characters"));
    }
    let org: Option<Uuid> = sqlx::query_scalar(
        "UPDATE billing_invoices SET status = 'void', voided_at = now(), void_reason = $2
          WHERE id = $1 AND status = 'open'
            AND NOT EXISTS (SELECT 1 FROM billing_invoice_payments bp JOIN payments p ON p.id = bp.payment_id
                             WHERE bp.invoice_id = $1 AND p.status IN ('created', 'pending'))
        RETURNING organization_id",
    )
    .bind(id)
    .bind(reason)
    .fetch_optional(pool)
    .await?;
    let organization_id = org.ok_or_else(|| {
        Error::Conflict("only open invoices with no payment waiting can be voided".into())
    })?;
    let mut conn = pool.acquire().await?;
    crate::overdue::release_if_settled(&mut conn, organization_id, kampala_today()).await?;
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(staff_id, actions::BILLING_INVOICE_VOIDED)
            .organization(organization_id)
            .target("billing_invoice", id)
            .context(ctx)
            .metadata(json!({ "reason": reason })),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_are_valid() {
        assert!(!plans().is_empty());
        assert!(plans().iter().all(|p| p.monthly_amount_minor > 0));
    }

    #[test]
    fn prorates_by_days_left() {
        let d = |m, day| NaiveDate::from_ymd_opt(2027, m, day).expect("date");
        assert_eq!(prorate(31_000, d(1, 1)), 31_000);
        assert_eq!(prorate(31_000, d(1, 31)), 1_000);
        assert_eq!(prorate(28_000, d(2, 15)), 14_000);
        assert_eq!(month_bounds(d(12, 9)).1, d(12, 31));
    }
}
