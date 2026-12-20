//! Kivanta's own billing: a monthly plan per organisation.
//!
//! - Plans, prices, limits and fees come from `config/billing-plans.json`
//!   (see [`crate::plan_limits`]). Every organisation has one plan; the default
//!   plan is free and never invoiced.
//! - An upgrade by a verified organisation is paid first: it gets an
//!   `upgrade` invoice for the rest of the month (the full new price, or the
//!   difference if the month was already billed) and the plan changes in the
//!   same transaction in which the provider confirms that payment. Unpaid, it
//!   changes nothing, never puts live payments on hold, and lapses at the end
//!   of the month. Unverified organisations and staff changes switch at once.
//!   A downgrade (or cancelling) applies on the 1st of next month; nothing is
//!   deleted.
//! - Only verified organisations (live) are invoiced; test mode is free.
//! - One invoice per calendar month in Kampala time, issued by the worker on
//!   the first run of the month and due 7 days later. The first invoice after
//!   choosing a plan covers only the days left in that month.
//! - An invoice is paid with MTN Mobile Money or Airtel Money (the network
//!   follows the number) through the payment engine (source
//!   `billing`) and marked paid in the same transaction in which the provider
//!   confirms the payment. One payment attempt at a time per invoice.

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

pub use crate::plan_limits::PlanConfig as Plan;

/// Plans an organisation can choose itself, cheapest first.
pub fn plans() -> Vec<Plan> {
    let mut plans: Vec<Plan> = crate::plan_limits::config()
        .plans
        .iter()
        .filter(|p| !p.staff_only)
        .cloned()
        .collect();
    plans.sort_by_key(|p| p.monthly_amount_minor.unwrap_or(i64::MAX));
    plans
}

pub fn plan(code: &str) -> Option<&'static Plan> {
    crate::plan_limits::plan_config(code)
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
    /// `monthly`, or `upgrade` (pays for a plan change that waits for it).
    pub kind: String,
    /// For an upgrade invoice: the plan that starts when it is paid.
    pub upgrade_to: Option<String>,
    /// Open and past its due date.
    pub overdue: bool,
    /// The latest payment attempt, if any.
    pub payment_id: Option<Uuid>,
    pub payment_status: Option<PaymentStatus>,
    /// Why the latest payment attempt failed, in plain words.
    #[sqlx(try_from = "Option<String>")]
    #[schema(value_type = Option<String>)]
    pub payment_failure_message: crate::engine::FailureMessage,
    pub paid_at: Option<DateTime<Utc>>,
    pub void_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

const INVOICE_SELECT: &str = "SELECT i.id, i.organization_id, i.number, i.plan_code, i.plan_name,
        i.period_start, i.period_end, i.amount_minor, i.currency, i.due_date, i.status,
        i.kind, i.upgrade_to,
        (i.status = 'open' AND i.due_date < (now() AT TIME ZONE 'Africa/Kampala')::date) AS overdue,
        lp.id AS payment_id, lp.status AS payment_status,
        lp.failure_reason AS payment_failure_message, i.paid_at, i.void_reason, i.created_at
   FROM billing_invoices i
   LEFT JOIN LATERAL (
        SELECT p.id, p.status, p.failure_reason FROM billing_invoice_payments bp JOIN payments p ON p.id = bp.payment_id
         WHERE bp.invoice_id = i.id ORDER BY p.created_at DESC LIMIT 1) lp ON true";

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct BillingOverview {
    pub plans: Vec<Plan>,
    pub subscription: Option<Subscription>,
    /// The plan in force, with add-ons and any staff changes applied.
    pub plan: crate::plan_limits::Effective,
    /// Counted limits against what the plan allows.
    pub usage: Vec<crate::plan_limits::Usage>,
    /// False until the organisation is verified: nothing is invoiced before.
    pub billed: bool,
    pub invoices: Vec<BillingInvoice>,
    /// An upgrade waiting for its payment, if any.
    pub pending_upgrade: Option<BillingInvoice>,
    /// Set while live payments are paused for an invoice more than
    /// `hold_after_days` overdue.
    pub hold: Option<crate::overdue::BillingHold>,
    pub hold_after_days: i64,
    /// Set for 30 days after a downgrade that shortened a history window.
    pub hidden_history: Option<crate::plan_limits::HiddenHistory>,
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
    let invoices: Vec<BillingInvoice> = sqlx::query_as(&format!(
        "{INVOICE_SELECT} WHERE i.organization_id = $1 ORDER BY i.period_start DESC LIMIT 60"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?;
    let pending_upgrade = invoices
        .iter()
        .find(|i: &&BillingInvoice| i.kind == "upgrade" && i.status == "open")
        .cloned();
    let mut conn = pool.acquire().await?;
    Ok(BillingOverview {
        plans: plans(),
        pending_upgrade,
        subscription,
        plan: crate::plan_limits::effective(&mut conn, access.organization_id).await?,
        usage: crate::plan_limits::usage(&mut conn, access.organization_id).await?,
        billed: is_live(&mut conn, access.organization_id).await?,
        invoices,
        hold: crate::overdue::hold_for(&mut conn, access.organization_id).await?,
        hold_after_days: crate::overdue::HOLD_AFTER_DAYS,
        hidden_history: crate::plan_limits::hidden_history(&mut conn, access.organization_id)
            .await?,
    })
}

/// First day of the month after `day`.
fn next_month(day: NaiveDate) -> NaiveDate {
    month_bounds(day).1 + chrono::Duration::days(1)
}

/// Records a plan change: history row and audit entry.
async fn record_change(
    conn: &mut PgConnection,
    organization_id: Uuid,
    from: &str,
    to: &str,
    by: Option<(Uuid, &RequestContext)>,
    action: &'static str,
    extra: serde_json::Value,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO plan_changes (id, organization_id, from_plan, to_plan, changed_by)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(organization_id)
    .bind(from)
    .bind(to)
    .bind(by.map(|(u, _)| u))
    .execute(&mut *conn)
    .await?;
    let mut metadata = json!({ "from": from, "plan": to });
    if let (Some(m), Some(e)) = (metadata.as_object_mut(), extra.as_object()) {
        m.extend(e.clone());
    }
    let event = match by {
        Some((user, ctx)) => AuditEvent::by_user(user, action).context(ctx),
        None => AuditEvent::by_system(action),
    }
    .organization(organization_id)
    .target("organization", organization_id)
    .metadata(metadata);
    kivanta_audit::record(&mut *conn, &event).await?;
    Ok(())
}

/// What choosing a plan does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlanChange {
    /// Already on this plan (choosing it cancels a waiting downgrade).
    Current,
    /// Switches straight away, with nothing to pay now.
    Now,
    /// Starts once the upgrade invoice is paid.
    AfterPayment,
    /// A cheaper plan: from the 1st of next month.
    NextMonth,
}

/// The month counts as billed if it has a monthly invoice (any state) or a paid
/// upgrade invoice, which covered the rest of it.
const MONTH_BILLED: &str = "(kind = 'monthly' OR (kind = 'upgrade' AND status = 'paid'))";

async fn month_billed(
    conn: &mut PgConnection,
    organization_id: Uuid,
    today: NaiveDate,
    include_void: bool,
) -> Result<bool> {
    let (start, end) = month_bounds(today);
    let void = if include_void {
        ""
    } else {
        " AND status <> 'void'"
    };
    Ok(sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM billing_invoices WHERE organization_id = $1
                         AND period_start BETWEEN $2 AND $3 AND {MONTH_BILLED}{void})"
    ))
    .bind(organization_id)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *conn)
    .await?)
}

/// What an upgrade costs now: the rest of the month at the new price, or only
/// the difference when the month was already billed at the old one.
async fn upgrade_due_now(
    conn: &mut PgConnection,
    organization_id: Uuid,
    old_price: i64,
    new_price: i64,
    today: NaiveDate,
) -> Result<i64> {
    Ok(
        if month_billed(conn, organization_id, today, false).await? {
            prorate(new_price - old_price, today)
        } else {
            prorate(new_price, today)
        },
    )
}

/// Moves an organisation to `to`. A cheaper plan applies on the 1st of next
/// month. A dearer one applies at once, unless `pay_first` and the
/// organisation is verified: then it waits for its upgrade invoice to be paid.
/// Owners choose with `pay_first`; staff changes apply at once.
pub async fn change_plan(
    conn: &mut PgConnection,
    organization_id: Uuid,
    to: &Plan,
    by: Option<(Uuid, &RequestContext)>,
    today: NaiveDate,
    pay_first: bool,
) -> Result<PlanChange> {
    let mut current = crate::plan_limits::effective(conn, organization_id).await?;
    // The monthly price compared is the plan's own, without add-ons.
    let old_price = plan(&current.plan_code)
        .and_then(|p| p.monthly_amount_minor)
        .unwrap_or(current.monthly_amount_minor);
    let new_price = to.monthly_amount_minor.unwrap_or(old_price);
    // Any new choice replaces an upgrade still waiting for payment.
    let replaced =
        void_open_upgrade(conn, organization_id, "replaced by a new plan choice").await?;
    if to.code == current.plan_code {
        // Choosing the current plan again cancels a waiting downgrade.
        if current.pending_plan_code.take().is_some() {
            sqlx::query(
                "UPDATE subscriptions SET pending_plan_code = NULL, pending_from = NULL
                  WHERE organization_id = $1",
            )
            .bind(organization_id)
            .execute(&mut *conn)
            .await?;
            if let Some((user, ctx)) = by {
                kivanta_audit::record(
                    &mut *conn,
                    &AuditEvent::by_user(user, actions::BILLING_PLAN_CHOSEN)
                        .organization(organization_id)
                        .target("organization", organization_id)
                        .context(ctx)
                        .metadata(json!({ "plan": to.code, "downgrade_cancelled": true })),
                )
                .await?;
            }
        }
        if replaced {
            // Its month was held back for the upgrade: bill it as usual now.
            let started = started_on(conn, organization_id).await?;
            issue_for(conn, organization_id, today, started).await?;
        }
        return Ok(PlanChange::Current);
    }
    if new_price < old_price {
        let from = next_month(today);
        sqlx::query(
            "INSERT INTO subscriptions (organization_id, plan_code, pending_plan_code, pending_from, updated_by)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (organization_id) DO UPDATE
                SET pending_plan_code = $3, pending_from = $4, updated_by = $5",
        )
        .bind(organization_id)
        .bind(&current.plan_code)
        .bind(&to.code)
        .bind(from)
        .bind(by.map(|(u, _)| u))
        .execute(&mut *conn)
        .await?;
        let event = match by {
            Some((user, ctx)) => {
                AuditEvent::by_user(user, actions::BILLING_PLAN_CHOSEN).context(ctx)
            }
            None => AuditEvent::by_system(actions::BILLING_PLAN_CHOSEN),
        }
        .organization(organization_id)
        .target("organization", organization_id)
        .metadata(json!({ "from": current.plan_code, "plan": to.code, "applies_from": from }));
        kivanta_audit::record(&mut *conn, &event).await?;
        if replaced {
            let started = started_on(conn, organization_id).await?;
            issue_for(conn, organization_id, today, started).await?;
        }
        return Ok(PlanChange::NextMonth);
    }
    if pay_first && new_price > old_price && is_live(conn, organization_id).await? {
        let due = upgrade_due_now(conn, organization_id, old_price, new_price, today).await?;
        if due > 0 {
            start_upgrade(
                conn,
                organization_id,
                &current.plan_code,
                to,
                due,
                by,
                today,
            )
            .await?;
            return Ok(PlanChange::AfterPayment);
        }
    }
    switch_now(
        conn,
        organization_id,
        &current.plan_code,
        old_price,
        new_price,
        to,
        by,
        today,
        true,
    )
    .await?;
    Ok(PlanChange::Now)
}

/// Creates the invoice an upgrade waits for, replacing any earlier one.
async fn start_upgrade(
    conn: &mut PgConnection,
    organization_id: Uuid,
    from_code: &str,
    to: &Plan,
    amount: i64,
    by: Option<(Uuid, &RequestContext)>,
    today: NaiveDate,
) -> Result<()> {
    void_open_upgrade(conn, organization_id, "replaced by a new plan choice").await?;
    let (_, end) = month_bounds(today);
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO billing_invoices (id, organization_id, plan_code, plan_name, period_start,
                                       period_end, amount_minor, due_date, kind, upgrade_to)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'upgrade', $3)",
    )
    .bind(id)
    .bind(organization_id)
    .bind(&to.code)
    .bind(&to.name)
    .bind(today)
    .bind(end)
    .bind(amount)
    .bind(end)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO billing_invoice_lines (id, invoice_id, kind, description, amount_minor, position)
         VALUES ($1, $2, 'plan', $3, $4, 0)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(format!(
        "{} plan from {} to {}",
        to.name,
        today.format("%-d %b"),
        end.format("%-d %b %Y")
    ))
    .bind(amount)
    .execute(&mut *conn)
    .await?;
    let event = match by {
        Some((user, ctx)) => AuditEvent::by_user(user, actions::BILLING_PLAN_CHOSEN).context(ctx),
        None => AuditEvent::by_system(actions::BILLING_PLAN_CHOSEN),
    }
    .organization(organization_id)
    .target("organization", organization_id)
    .metadata(json!({ "from": from_code, "plan": to.code, "awaiting_payment": id, "amount_minor": amount }));
    kivanta_audit::record(&mut *conn, &event).await?;
    Ok(())
}

async fn started_on(conn: &mut PgConnection, organization_id: Uuid) -> Result<NaiveDate> {
    Ok(sqlx::query_scalar(
        "SELECT (started_at AT TIME ZONE 'Africa/Kampala')::date FROM subscriptions WHERE organization_id = $1",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_else(kampala_today))
}

/// Voids an upgrade still waiting for payment. Returns whether there was one.
async fn void_open_upgrade(
    conn: &mut PgConnection,
    organization_id: Uuid,
    reason: &str,
) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE billing_invoices SET status = 'void', voided_at = now(), void_reason = $2
          WHERE organization_id = $1 AND kind = 'upgrade' AND status = 'open'",
    )
    .bind(organization_id)
    .bind(reason)
    .execute(&mut *conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Switches plan straight away. With `bill`, a verified organisation's month
/// is billed for the change (difference on the next invoice, or this month's
/// invoice issued now); without it, the change was already paid for.
#[allow(clippy::too_many_arguments)]
async fn switch_now(
    conn: &mut PgConnection,
    organization_id: Uuid,
    from_code: &str,
    old_price: i64,
    new_price: i64,
    to: &Plan,
    by: Option<(Uuid, &RequestContext)>,
    today: NaiveDate,
    bill: bool,
) -> Result<()> {
    let from_free = old_price == 0;
    sqlx::query(
        "INSERT INTO subscriptions (organization_id, plan_code, updated_by) VALUES ($1, $2, $3)
         ON CONFLICT (organization_id) DO UPDATE
            SET plan_code = $2, updated_by = $3, status = 'active', cancelled_at = NULL,
                pending_plan_code = NULL, pending_from = NULL,
                started_at = CASE WHEN $4 THEN now() ELSE subscriptions.started_at END",
    )
    .bind(organization_id)
    .bind(&to.code)
    .bind(by.map(|(u, _)| u))
    .bind(from_free)
    .execute(&mut *conn)
    .await?;
    record_change(
        conn,
        organization_id,
        from_code,
        &to.code,
        by,
        actions::BILLING_PLAN_CHOSEN,
        json!({}),
    )
    .await?;
    if !bill {
        return Ok(());
    }
    let (_, end) = month_bounds(today);
    let invoiced = month_billed(conn, organization_id, today, false).await?;
    if invoiced && new_price > old_price {
        // This month was billed at the old price: the difference for the days
        // left goes on the next invoice.
        let difference = prorate(new_price - old_price, today);
        if difference > 0 {
            sqlx::query(
                "INSERT INTO billing_adjustments (id, organization_id, description, amount_minor)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(Uuid::now_v7())
            .bind(organization_id)
            .bind(format!(
                "Upgrade to {} from {} to {}",
                to.name,
                today.format("%-d %b"),
                end.format("%-d %b %Y")
            ))
            .bind(difference)
            .execute(&mut *conn)
            .await?;
        }
    } else if !invoiced {
        issue_for(conn, organization_id, today, today).await?;
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ChoosePlanInput {
    pub plan: String,
}

/// Owners choose a self-serve plan. Dearer: at once (a live organisation
/// without this month's invoice gets one for the days left). Cheaper: from the
/// 1st of next month.
pub async fn choose_plan(
    pool: &PgPool,
    access: &MembershipAccess,
    input: ChoosePlanInput,
    ctx: &RequestContext,
) -> Result<BillingOverview> {
    access.require(Permission::BillingManage)?;
    let plan = plan(&input.plan)
        .filter(|p| !p.staff_only)
        .ok_or_else(|| Error::validation("plan", "choose one of the plans on offer"))?;
    let mut tx = pool.begin().await?;
    change_plan(
        &mut tx,
        access.organization_id,
        plan,
        Some((access.user_id, ctx)),
        kampala_today(),
        true,
    )
    .await?;
    tx.commit().await?;
    overview(pool, access).await
}

/// What choosing `plan` would do, before the owner confirms.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PlanQuote {
    pub plan: String,
    pub plan_name: String,
    pub applies: PlanChange,
    /// Paid now, through an upgrade invoice (0 when nothing is due now).
    pub due_now_minor: i64,
    pub monthly_amount_minor: Option<i64>,
    /// When the plan starts, if not now.
    pub starts_on: Option<NaiveDate>,
    /// Unverified organisations are not billed until verified.
    pub billed: bool,
}

pub async fn quote(pool: &PgPool, access: &MembershipAccess, code: &str) -> Result<PlanQuote> {
    access.require(Permission::BillingRead)?;
    let to = plan(code)
        .filter(|p| !p.staff_only)
        .ok_or_else(|| Error::validation("plan", "choose one of the plans on offer"))?;
    let mut conn = pool.acquire().await?;
    let org = access.organization_id;
    let today = kampala_today();
    let current = crate::plan_limits::effective(&mut conn, org).await?;
    let old_price = plan(&current.plan_code)
        .and_then(|p| p.monthly_amount_minor)
        .unwrap_or(current.monthly_amount_minor);
    let new_price = to.monthly_amount_minor.unwrap_or(old_price);
    let billed = is_live(&mut conn, org).await?;
    let (applies, due_now_minor, starts_on) = if to.code == current.plan_code {
        (PlanChange::Current, 0, None)
    } else if new_price < old_price {
        (PlanChange::NextMonth, 0, Some(next_month(today)))
    } else if billed && new_price > old_price {
        let due = upgrade_due_now(&mut conn, org, old_price, new_price, today).await?;
        if due > 0 {
            (PlanChange::AfterPayment, due, None)
        } else {
            (PlanChange::Now, 0, None)
        }
    } else {
        (PlanChange::Now, 0, None)
    };
    Ok(PlanQuote {
        plan: to.code.clone(),
        plan_name: to.name.clone(),
        applies,
        due_now_minor,
        monthly_amount_minor: to.monthly_amount_minor,
        starts_on,
        billed,
    })
}

/// Drops an upgrade still waiting for payment; the plan stays as it is.
pub async fn cancel_upgrade(
    pool: &PgPool,
    access: &MembershipAccess,
    ctx: &RequestContext,
) -> Result<BillingOverview> {
    access.require(Permission::BillingManage)?;
    let mut tx = pool.begin().await?;
    let org = access.organization_id;
    if !void_open_upgrade(&mut tx, org, "cancelled by the business").await? {
        return Err(Error::Conflict(
            "there is no upgrade waiting for payment".into(),
        ));
    }
    let started = started_on(&mut tx, org).await?;
    issue_for(&mut tx, org, kampala_today(), started).await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::BILLING_PLAN_CHOSEN)
            .organization(org)
            .target("organization", org)
            .context(ctx)
            .metadata(json!({ "upgrade_cancelled": true })),
    )
    .await?;
    tx.commit().await?;
    overview(pool, access).await
}

/// Cancelling a paid plan moves to the free default plan from next month.
pub async fn cancel(
    pool: &PgPool,
    access: &MembershipAccess,
    ctx: &RequestContext,
) -> Result<BillingOverview> {
    access.require(Permission::BillingManage)?;
    let default = plan(&crate::plan_limits::config().default_plan).expect("default plan");
    let mut tx = pool.begin().await?;
    let current = crate::plan_limits::plan_code(&mut tx, access.organization_id).await?;
    if current == default.code {
        return Err(Error::Conflict("you are already on the free plan".into()));
    }
    change_plan(
        &mut tx,
        access.organization_id,
        default,
        Some((access.user_id, ctx)),
        kampala_today(),
        true,
    )
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::BILLING_PLAN_CANCELLED)
            .organization(access.organization_id)
            .target("organization", access.organization_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    overview(pool, access).await
}

/// Applies downgrades whose month has come. Returns how many.
pub async fn apply_pending(pool: &PgPool, today: NaiveDate) -> Result<u64> {
    let due: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT organization_id, plan_code, pending_plan_code FROM subscriptions
          WHERE pending_plan_code IS NOT NULL AND pending_from <= $1",
    )
    .bind(today)
    .fetch_all(pool)
    .await?;
    let mut applied = 0;
    for (organization_id, from, to) in due {
        let mut tx = pool.begin().await?;
        let done = sqlx::query(
            "UPDATE subscriptions SET plan_code = pending_plan_code, pending_plan_code = NULL,
                    pending_from = NULL, status = 'active', cancelled_at = NULL
              WHERE organization_id = $1 AND pending_plan_code = $2 AND pending_from <= $3",
        )
        .bind(organization_id)
        .bind(&to)
        .bind(today)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 1 {
            record_change(
                &mut tx,
                organization_id,
                &from,
                &to,
                None,
                actions::BILLING_PLAN_CHOSEN,
                json!({ "scheduled": true }),
            )
            .await?;
            applied += 1;
        }
        tx.commit().await?;
    }
    Ok(applied)
}

/// Issues this month's invoice for one organisation if it is live and has none.
/// A plan started during this month (`started`) is billed from that day on.
/// A free plan with no add-ons or adjustments is never invoiced.
async fn issue_for(
    conn: &mut PgConnection,
    organization_id: Uuid,
    today: NaiveDate,
    started: NaiveDate,
) -> Result<bool> {
    if !is_live(conn, organization_id).await? {
        return Ok(false);
    }
    let plan = crate::plan_limits::effective(conn, organization_id).await?;
    let (start, end) = month_bounds(today);
    // One invoice per month: the unique key is on the month's first billed day,
    // so check the whole month.
    // An upgrade still waiting for payment holds the month back: once paid it
    // covers the rest of the month at the new price.
    let exists: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM billing_invoices
                         WHERE organization_id = $1 AND period_start BETWEEN $2 AND $3
                           AND ({MONTH_BILLED} OR (kind = 'upgrade' AND status = 'open')))"
    ))
    .bind(organization_id)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *conn)
    .await?;
    if exists {
        return Ok(false);
    }
    let partial = started > start && started <= end;
    let period_start = if partial { started } else { start };
    let price = |monthly: i64| {
        if partial {
            prorate(monthly, started)
        } else {
            monthly
        }
    };
    let addons_total: i64 = plan
        .addons
        .iter()
        .map(|a| a.monthly_amount_minor * i64::from(a.quantity))
        .sum();
    let mut lines: Vec<(&str, String, i64)> = Vec::new();
    let plan_price = price(plan.monthly_amount_minor - addons_total);
    if plan_price > 0 {
        lines.push(("plan", format!("{} plan", plan.plan_name), plan_price));
    }
    for addon in &plan.addons {
        let amount = price(addon.monthly_amount_minor * i64::from(addon.quantity));
        if amount > 0 {
            lines.push((
                "addon",
                format!("{} × {}", addon.name, addon.quantity),
                amount,
            ));
        }
    }
    let adjustments: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT id, description, amount_minor FROM billing_adjustments
          WHERE organization_id = $1 AND invoice_id IS NULL ORDER BY created_at FOR UPDATE",
    )
    .bind(organization_id)
    .fetch_all(&mut *conn)
    .await?;
    for (_, description, amount) in &adjustments {
        lines.push(("adjustment", description.clone(), *amount));
    }
    let amount: i64 = lines.iter().map(|l| l.2).sum();
    if amount <= 0 {
        return Ok(false);
    }
    let id = Uuid::now_v7();
    let inserted = sqlx::query(
        "INSERT INTO billing_invoices (id, organization_id, plan_code, plan_name, period_start,
                                       period_end, amount_minor, due_date)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (organization_id, period_start) WHERE kind = 'monthly' DO NOTHING",
    )
    .bind(id)
    .bind(organization_id)
    .bind(&plan.plan_code)
    .bind(&plan.plan_name)
    .bind(period_start)
    .bind(end)
    .bind(amount)
    .bind(today + chrono::Duration::days(DAYS_TO_PAY))
    .execute(&mut *conn)
    .await?;
    if inserted.rows_affected() == 0 {
        return Ok(false);
    }
    for (position, (kind, description, amount)) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO billing_invoice_lines (id, invoice_id, kind, description, amount_minor, position)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(id)
        .bind(kind)
        .bind(description)
        .bind(amount)
        .bind(i32::try_from(position).unwrap_or(0))
        .execute(&mut *conn)
        .await?;
    }
    for (adjustment, _, _) in &adjustments {
        sqlx::query("UPDATE billing_adjustments SET invoice_id = $2 WHERE id = $1")
            .bind(adjustment)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(true)
}

/// Worker job: applies downgrades due this month, then issues this month's
/// invoice for every live organisation that owes something and has none yet.
/// Safe to run often and on several workers.
pub async fn issue_due(pool: &PgPool, today: NaiveDate) -> Result<u64> {
    apply_pending(pool, today).await?;
    // Upgrades not paid by the end of their month lapse; the owners are told.
    let mut tx = pool.begin().await?;
    let lapsed: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "UPDATE billing_invoices SET status = 'void', voided_at = now(),
                void_reason = 'upgrade not paid in time'
          WHERE kind = 'upgrade' AND status = 'open' AND period_end < $1
        RETURNING id, organization_id",
    )
    .bind(today)
    .fetch_all(&mut *tx)
    .await?;
    for (invoice_id, organization_id) in lapsed {
        crate::overdue::remind(
            &mut tx,
            invoice_id,
            organization_id,
            crate::overdue::ReminderKind::UpgradeLapsed,
        )
        .await?;
    }
    tx.commit().await?;
    let subscriptions: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT s.organization_id, (s.started_at AT TIME ZONE 'Africa/Kampala')::date
           FROM subscriptions s
           JOIN organizations o ON o.id = s.organization_id
          WHERE s.status = 'active' AND o.status = 'active' AND o.deleted_at IS NULL
            AND o.verification_status = 'verified'",
    )
    .fetch_all(pool)
    .await?;
    let mut issued = 0;
    for (organization_id, started) in subscriptions {
        let mut tx = pool.begin().await?;
        if issue_for(&mut tx, organization_id, today, started).await? {
            issued += 1;
        }
        tx.commit().await?;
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
        let (organization_id, upgrade_to): (Uuid, Option<String>) = sqlx::query_as(
            "SELECT organization_id, upgrade_to FROM billing_invoices WHERE id = $1",
        )
        .bind(invoice_id)
        .fetch_one(&mut *conn)
        .await?;
        if let Some(to) = upgrade_to.as_deref().and_then(plan) {
            // The upgrade was paid for: it starts now.
            let from = crate::plan_limits::plan_code(conn, organization_id).await?;
            let old_price = plan(&from)
                .and_then(|p| p.monthly_amount_minor)
                .unwrap_or(0);
            let new_price = to.monthly_amount_minor.unwrap_or(old_price);
            switch_now(
                conn,
                organization_id,
                &from,
                old_price,
                new_price,
                to,
                None,
                kampala_today(),
                false,
            )
            .await?;
        }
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
        plans: crate::plan_limits::config().plans.clone(),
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
    fn self_serve_plans_cheapest_first_and_default_is_free() {
        let p = plans();
        assert!(!p.is_empty() && p.iter().all(|p| !p.staff_only));
        assert!(
            p.windows(2)
                .all(|w| w[0].monthly_amount_minor <= w[1].monthly_amount_minor)
        );
        let default = plan(&crate::plan_limits::config().default_plan).expect("default");
        assert_eq!(default.monthly_amount_minor, Some(0));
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

/// What the public pricing page shows, straight from `config/billing-plans.json`.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PublicPricing {
    /// Self-serve plans cheapest first, then staff-only ones (Enterprise).
    pub plans: Vec<Plan>,
    pub payout_fee_bands: Vec<crate::plan_limits::PayoutFeeBand>,
    pub addons: Vec<crate::plan_limits::AddonConfig>,
    /// Holding period for new businesses, and once established.
    pub hold_hours_default: i64,
    pub hold_hours_established: i64,
}

pub fn public_pricing() -> PublicPricing {
    let config = crate::plan_limits::config();
    let mut plans = plans();
    plans.extend(config.plans.iter().filter(|p| p.staff_only).cloned());
    PublicPricing {
        plans,
        payout_fee_bands: config.payout_fee_bands.clone(),
        addons: config.addons.clone(),
        hold_hours_default: crate::settlement::rules().hold_hours_new,
        hold_hours_established: crate::settlement::rules().hold_hours_established,
    }
}
