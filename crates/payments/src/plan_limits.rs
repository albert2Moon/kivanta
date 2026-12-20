//! What an organisation's plan allows, and the one place limits are checked.
//!
//! The effective plan is the organisation's plan from `config/billing-plans.json`
//! (a plan with `base_plan` starts from that plan's limits and features), then
//! its add-ons, then any staff override (Enterprise). Business logic never names
//! a plan: it asks for a [`Limit`] or a [`Feature`].
//!
//! When a limit is reached on create, or a feature is missing, the error is
//! [`Error::PlanLimit`] (`plan_limit_reached`) with the limit, the current count,
//! the maximum and the cheapest plan that allows more. Items already over a
//! limit (after a downgrade) are kept; only new ones are refused.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use chrono::{DateTime, NaiveDate, Utc};
use kivanta_core::{Error, PlanLimitError, Result};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

/// A countable limit. Its config key is [`Limit::key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Limit {
    Branches,
    TeamMembers,
    ActivePaymentLinks,
    InvoicesPerMonth,
    Projects,
    WebhookEndpoints,
    RequestLogRetentionDays,
    ReportHistoryDays,
    CsvExportDays,
    ApiRatePerMinute,
    IncludedSmsCreditsPerMonth,
    FreePayoutsOnRequestPerDay,
}

impl Limit {
    pub const ALL: [Limit; 12] = [
        Limit::Branches,
        Limit::TeamMembers,
        Limit::ActivePaymentLinks,
        Limit::InvoicesPerMonth,
        Limit::Projects,
        Limit::WebhookEndpoints,
        Limit::RequestLogRetentionDays,
        Limit::ReportHistoryDays,
        Limit::CsvExportDays,
        Limit::ApiRatePerMinute,
        Limit::IncludedSmsCreditsPerMonth,
        Limit::FreePayoutsOnRequestPerDay,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Limit::Branches => "branches",
            Limit::TeamMembers => "team_members",
            Limit::ActivePaymentLinks => "active_payment_links",
            Limit::InvoicesPerMonth => "invoices_per_month",
            Limit::Projects => "projects",
            Limit::WebhookEndpoints => "webhook_endpoints",
            Limit::RequestLogRetentionDays => "request_log_retention_days",
            Limit::ReportHistoryDays => "report_history_days",
            Limit::CsvExportDays => "csv_export_days",
            Limit::ApiRatePerMinute => "api_rate_per_minute",
            Limit::IncludedSmsCreditsPerMonth => "included_sms_credits_per_month",
            Limit::FreePayoutsOnRequestPerDay => "free_payouts_on_request_per_day",
        }
    }

    /// How the limit reads in a message ("5 branches").
    fn noun(self) -> &'static str {
        match self {
            Limit::Branches => "active branches",
            Limit::TeamMembers => "team members, counting pending invitations",
            Limit::ActivePaymentLinks => "active payment links",
            Limit::InvoicesPerMonth => "invoices a month",
            Limit::Projects => "active projects",
            Limit::WebhookEndpoints => "webhook endpoints",
            Limit::RequestLogRetentionDays => "days of request logs",
            Limit::ReportHistoryDays => "days of report history",
            Limit::CsvExportDays => "days in a CSV export",
            Limit::ApiRatePerMinute => "API requests a minute",
            Limit::IncludedSmsCreditsPerMonth => "included SMS credits a month",
            Limit::FreePayoutsOnRequestPerDay => "free payouts on request a day",
        }
    }

    /// Limits counted from stored items (checked on create).
    pub fn counted(self) -> bool {
        matches!(
            self,
            Limit::Branches
                | Limit::TeamMembers
                | Limit::ActivePaymentLinks
                | Limit::InvoicesPerMonth
                | Limit::Projects
                | Limit::WebhookEndpoints
        )
    }
}

/// An on/off capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    CustomMessageTemplates,
    AutoInvoiceReminders,
    PayoutOnRequest,
    FreeDailyPayout,
}

impl Feature {
    pub fn key(self) -> &'static str {
        match self {
            Feature::CustomMessageTemplates => "custom_message_templates",
            Feature::AutoInvoiceReminders => "auto_invoice_reminders",
            Feature::PayoutOnRequest => "payout_on_request",
            Feature::FreeDailyPayout => "free_daily_payout",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Feature::CustomMessageTemplates => "Your own message templates",
            Feature::AutoInvoiceReminders => "Automatic invoice reminders",
            Feature::PayoutOnRequest => "Payouts on request",
            Feature::FreeDailyPayout => "Free daily payouts",
        }
    }
}

// ---- Configuration ------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PlanConfig {
    pub code: String,
    pub name: String,
    pub description: String,
    /// UGX a month, excluding VAT. `None`: set per organisation (Enterprise).
    pub monthly_amount_minor: Option<i64>,
    /// UGX a year, excluding VAT. Shown only: billing is monthly.
    pub annual_amount_minor: Option<i64>,
    /// Kivanta's fee on each collection, in basis points (100 = 1%).
    pub collection_fee_bps: Option<i64>,
    /// Only staff can put an organisation on it.
    #[serde(default)]
    pub staff_only: bool,
    /// Starts from this plan's limits and features.
    #[serde(default)]
    pub base_plan: Option<String>,
    /// `None` is unlimited.
    #[serde(default)]
    pub limits: BTreeMap<String, Option<i64>>,
    #[serde(default)]
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PayoutFeeBand {
    /// Up to and including this payout amount; `None` for everything above.
    pub up_to_minor: Option<i64>,
    pub fee_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AddonConfig {
    pub code: String,
    pub name: String,
    pub monthly_amount_minor: i64,
    /// Plans it can be added to.
    pub plans: Vec<String>,
    /// Limit key → how much one unit adds.
    pub raises: BTreeMap<String, i64>,
}

#[derive(Debug, Deserialize)]
pub struct PlanFile {
    pub default_plan: String,
    pub plans: Vec<PlanConfig>,
    pub payout_fee_bands: Vec<PayoutFeeBand>,
    #[serde(default)]
    pub addons: Vec<AddonConfig>,
}

pub fn config() -> &'static PlanFile {
    static FILE: OnceLock<PlanFile> = OnceLock::new();
    FILE.get_or_init(|| {
        let file: PlanFile =
            serde_json::from_str(include_str!("../../../config/billing-plans.json"))
                .expect("config/billing-plans.json is invalid");
        assert!(
            file.plans.iter().any(|p| p.code == file.default_plan),
            "default_plan is not a plan"
        );
        assert!(
            file.payout_fee_bands
                .last()
                .is_some_and(|b| b.up_to_minor.is_none()),
            "the last payout fee band must have no upper bound"
        );
        file
    })
}

pub fn plan_config(code: &str) -> Option<&'static PlanConfig> {
    config().plans.iter().find(|p| p.code == code)
}

pub fn addon_config(code: &str) -> Option<&'static AddonConfig> {
    config().addons.iter().find(|a| a.code == code)
}

/// Limit key → value (`None` = unlimited).
type Limits = BTreeMap<String, Option<i64>>;

/// A plan with its base plan applied.
fn resolved(code: &str) -> Option<(Limits, BTreeSet<String>)> {
    let plan = plan_config(code)?;
    let (mut limits, mut features) = match &plan.base_plan {
        Some(base) if base != code => resolved(base)?,
        _ => (BTreeMap::new(), BTreeSet::new()),
    };
    limits.extend(plan.limits.clone());
    features.extend(plan.features.iter().cloned());
    Some((limits, features))
}

/// Kivanta's fee on a payout of `amount`, from the configured bands.
pub fn payout_fee(amount: i64) -> i64 {
    config()
        .payout_fee_bands
        .iter()
        .find(|b| b.up_to_minor.is_none_or(|up| amount <= up))
        .map_or(0, |b| b.fee_minor)
}

// ---- Effective plan -------------------------------------------------------------------

/// Staff's per-organisation changes (Enterprise, or a one-off).
#[derive(Debug, Clone, Default, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Overrides {
    pub monthly_amount_minor: Option<i64>,
    pub annual_amount_minor: Option<i64>,
    pub collection_fee_bps: Option<i64>,
    /// Limit key → value (`null` = unlimited).
    #[schema(value_type = Object)]
    pub limits: sqlx::types::Json<BTreeMap<String, Option<i64>>>,
    /// Feature key → on or off.
    #[schema(value_type = Object)]
    pub features: sqlx::types::Json<BTreeMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AddonQuantity {
    pub code: String,
    pub name: String,
    pub quantity: i32,
    pub monthly_amount_minor: i64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Effective {
    pub plan_code: String,
    pub plan_name: String,
    /// UGX a month including add-ons. 0 for a free plan.
    pub monthly_amount_minor: i64,
    pub annual_amount_minor: Option<i64>,
    pub collection_fee_bps: i64,
    /// Limit key → value (`null` = unlimited), after add-ons and overrides.
    pub limits: BTreeMap<String, Option<i64>>,
    pub features: Vec<String>,
    pub addons: Vec<AddonQuantity>,
    /// A downgrade waiting for the next billing period.
    pub pending_plan_code: Option<String>,
    pub pending_from: Option<NaiveDate>,
    /// Staff have changed something for this organisation.
    pub overridden: bool,
}

impl Effective {
    pub fn limit(&self, limit: Limit) -> Option<i64> {
        self.limits.get(limit.key()).copied().flatten()
    }

    pub fn has(&self, feature: Feature) -> bool {
        self.features.iter().any(|f| f == feature.key())
    }
}

/// The plan an organisation is on: its subscription, or the default plan.
pub async fn plan_code(conn: &mut PgConnection, organization_id: Uuid) -> Result<String> {
    let code: Option<String> = sqlx::query_scalar(
        "SELECT plan_code FROM subscriptions WHERE organization_id = $1 AND status = 'active'",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(code
        .filter(|c| plan_config(c).is_some())
        .unwrap_or_else(|| config().default_plan.clone()))
}

/// Builds the effective plan from its parts (no database).
pub fn combine(
    code: &str,
    overrides: Option<&Overrides>,
    addons: &[(String, i32)],
    pending: Option<(String, NaiveDate)>,
) -> Effective {
    let plan = plan_config(code)
        .or_else(|| plan_config(&config().default_plan))
        .expect("default plan exists");
    let (mut limits, mut features) = resolved(&plan.code).unwrap_or_default();
    let mut monthly = plan.monthly_amount_minor.unwrap_or(0);
    let mut annual = plan.annual_amount_minor;
    let base_fee = plan
        .collection_fee_bps
        .or_else(|| {
            plan.base_plan
                .as_deref()
                .and_then(plan_config)
                .and_then(|b| b.collection_fee_bps)
        })
        .unwrap_or(0);
    let mut fee = base_fee;

    let mut addon_rows = Vec::new();
    for (code, quantity) in addons {
        let Some(addon) = addon_config(code) else {
            continue;
        };
        if *quantity <= 0 || !addon.plans.iter().any(|p| p == &plan.code) {
            continue;
        }
        for (key, by) in &addon.raises {
            if let Some(Some(v)) = limits.get_mut(key) {
                *v += by * i64::from(*quantity);
            }
        }
        monthly += addon.monthly_amount_minor * i64::from(*quantity);
        addon_rows.push(AddonQuantity {
            code: addon.code.clone(),
            name: addon.name.clone(),
            quantity: *quantity,
            monthly_amount_minor: addon.monthly_amount_minor,
        });
    }

    let overridden = overrides.is_some();
    if let Some(o) = overrides {
        if let Some(m) = o.monthly_amount_minor {
            monthly = m;
        }
        if o.annual_amount_minor.is_some() {
            annual = o.annual_amount_minor;
        }
        if let Some(f) = o.collection_fee_bps {
            fee = f;
        }
        for (key, value) in o.limits.iter() {
            limits.insert(key.clone(), *value);
        }
        for (key, on) in o.features.iter() {
            if *on {
                features.insert(key.clone());
            } else {
                features.remove(key);
            }
        }
    }
    Effective {
        plan_code: plan.code.clone(),
        plan_name: plan.name.clone(),
        monthly_amount_minor: monthly,
        annual_amount_minor: annual,
        collection_fee_bps: fee,
        limits,
        features: features.into_iter().collect(),
        addons: addon_rows,
        pending_plan_code: pending.as_ref().map(|(c, _)| c.clone()),
        pending_from: pending.map(|(_, d)| d),
        overridden,
    }
}

pub async fn effective(conn: &mut PgConnection, organization_id: Uuid) -> Result<Effective> {
    let code = plan_code(conn, organization_id).await?;
    let pending: Option<(Option<String>, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT pending_plan_code, pending_from FROM subscriptions WHERE organization_id = $1",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    let pending = match pending {
        Some((Some(c), Some(d))) => Some((c, d)),
        _ => None,
    };
    let overrides: Option<Overrides> = sqlx::query_as(
        "SELECT monthly_amount_minor, annual_amount_minor, collection_fee_bps::bigint AS collection_fee_bps, limits, features
           FROM organization_plan_overrides WHERE organization_id = $1",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    let addons: Vec<(String, i32)> = sqlx::query_as(
        "SELECT addon_code, quantity FROM organization_addons WHERE organization_id = $1",
    )
    .bind(organization_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(combine(&code, overrides.as_ref(), &addons, pending))
}

// ---- Checks ---------------------------------------------------------------------------

/// Kampala's current calendar month, as UTC bounds.
fn this_month_utc(now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    use chrono::Datelike;
    let local = (now + chrono::Duration::hours(3)).date_naive();
    let start = local.with_day(1).expect("first");
    let next = if start.month() == 12 {
        NaiveDate::from_ymd_opt(start.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(start.year(), start.month() + 1, 1)
    }
    .expect("next month");
    let utc = |d: NaiveDate| {
        d.and_hms_opt(0, 0, 0).expect("midnight").and_utc() - chrono::Duration::hours(3)
    };
    (utc(start), utc(next))
}

/// How many of `limit`'s items the organisation has now.
pub async fn count(conn: &mut PgConnection, organization_id: Uuid, limit: Limit) -> Result<i64> {
    let sql = match limit {
        Limit::Branches => {
            "SELECT COUNT(*) FROM branches WHERE organization_id = $1 AND status = 'active'"
        }
        Limit::TeamMembers => {
            "SELECT (SELECT COUNT(*) FROM organization_members
                      WHERE organization_id = $1 AND status IN ('invited', 'active'))
                  + (SELECT COUNT(*) FROM organization_invitations
                      WHERE organization_id = $1 AND status = 'pending' AND expires_at > now())"
        }
        Limit::ActivePaymentLinks => {
            "SELECT COUNT(*) FROM payment_links WHERE organization_id = $1 AND status = 'active'
                AND purpose = 'link'"
        }
        Limit::InvoicesPerMonth => {
            let (start, end) = this_month_utc(Utc::now());
            return Ok(sqlx::query_scalar(
                "SELECT COUNT(*) FROM invoices
                  WHERE organization_id = $1 AND created_at >= $2 AND created_at < $3",
            )
            .bind(organization_id)
            .bind(start)
            .bind(end)
            .fetch_one(&mut *conn)
            .await?);
        }
        Limit::Projects => {
            "SELECT COUNT(*) FROM projects WHERE organization_id = $1 AND status = 'active'"
        }
        Limit::WebhookEndpoints => {
            "SELECT COUNT(*) FROM webhook_endpoints WHERE organization_id = $1 AND status = 'active'"
        }
        _ => return Ok(0),
    };
    Ok(sqlx::query_scalar(sql)
        .bind(organization_id)
        .fetch_one(&mut *conn)
        .await?)
}

/// The cheapest self-serve plan whose `limit` allows at least `needed`.
pub fn cheapest_allowing(limit: Limit, needed: i64) -> Option<String> {
    let mut plans: Vec<&PlanConfig> = config().plans.iter().filter(|p| !p.staff_only).collect();
    plans.sort_by_key(|p| p.monthly_amount_minor.unwrap_or(i64::MAX));
    plans
        .into_iter()
        .find(|p| {
            resolved(&p.code)
                .and_then(|(l, _)| l.get(limit.key()).copied())
                .is_some_and(|v| v.is_none_or(|max| max >= needed))
        })
        .map(|p| p.name.clone())
}

/// The cheapest self-serve plan with `feature`.
pub fn cheapest_with(feature: Feature) -> Option<String> {
    let mut plans: Vec<&PlanConfig> = config().plans.iter().filter(|p| !p.staff_only).collect();
    plans.sort_by_key(|p| p.monthly_amount_minor.unwrap_or(i64::MAX));
    plans
        .into_iter()
        .find(|p| resolved(&p.code).is_some_and(|(_, f)| f.contains(feature.key())))
        .map(|p| p.name.clone())
}

fn limit_error(limit: Limit, current: i64, max: i64, upgrade_to: Option<String>) -> Error {
    let upgrade = upgrade_to
        .as_deref()
        .map(|p| format!(" Upgrade to {p} for more."))
        .unwrap_or_else(|| " Contact Kivanta for more.".into());
    Error::PlanLimit(Box::new(PlanLimitError {
        limit: limit.key().into(),
        current,
        max: Some(max),
        upgrade_to,
        message: format!("Your plan allows {max} {}.{upgrade}", limit.noun()),
    }))
}

/// Refuses one more `limit` item when the organisation is at or over its limit.
pub async fn ensure_room(
    conn: &mut PgConnection,
    organization_id: Uuid,
    limit: Limit,
) -> Result<()> {
    let plan = effective(conn, organization_id).await?;
    let Some(max) = plan.limit(limit) else {
        return Ok(());
    };
    let current = count(conn, organization_id, limit).await?;
    if current < max {
        return Ok(());
    }
    Err(limit_error(
        limit,
        current,
        max,
        cheapest_allowing(limit, current + 1),
    ))
}

/// After a downgrade nothing is deleted: the oldest items up to the limit
/// stay editable and the newer ones over it become read-only until the
/// organisation upgrades or archives others. Refuses editing `item_id` when it
/// is one of those. Archiving, removing, revoking keys and taking payments are
/// never refused, so an organisation can always get back under its limit.
pub async fn ensure_editable(
    conn: &mut PgConnection,
    organization_id: Uuid,
    limit: Limit,
    item_id: Uuid,
) -> Result<()> {
    let plan = effective(conn, organization_id).await?;
    let Some(max) = plan.limit(limit) else {
        return Ok(());
    };
    let sql = match limit {
        Limit::Branches => {
            "SELECT r FROM (SELECT id, row_number() OVER (ORDER BY created_at, id) AS r
                              FROM branches WHERE organization_id = $1 AND status = 'active') x
              WHERE id = $2"
        }
        Limit::Projects => {
            "SELECT r FROM (SELECT id, row_number() OVER (ORDER BY created_at, id) AS r
                              FROM projects WHERE organization_id = $1 AND status = 'active') x
              WHERE id = $2"
        }
        Limit::TeamMembers => {
            "SELECT r FROM (SELECT user_id AS id, row_number() OVER (ORDER BY created_at, user_id) AS r
                              FROM organization_members
                             WHERE organization_id = $1 AND status IN ('invited', 'active')) x
              WHERE id = $2"
        }
        _ => return Ok(()),
    };
    let rank: Option<i64> = sqlx::query_scalar(sql)
        .bind(organization_id)
        .bind(item_id)
        .fetch_optional(&mut *conn)
        .await?;
    let Some(rank) = rank else {
        return Ok(());
    };
    if rank <= max {
        return Ok(());
    }
    let current = count(conn, organization_id, limit).await?;
    let upgrade_to = cheapest_allowing(limit, current);
    let next = upgrade_to
        .as_ref()
        .map(|p| format!(" Upgrade to {p}, or archive or remove others, to change it."))
        .unwrap_or_else(|| " Archive or remove others to change it.".into());
    Err(Error::PlanLimit(Box::new(PlanLimitError {
        limit: limit.key().into(),
        current,
        max: Some(max),
        upgrade_to,
        message: format!(
            "Your plan allows {max} {}, so this one is read-only.{next}",
            limit.noun()
        ),
    })))
}

/// [`ensure_editable`] on a pooled connection.
pub async fn check_editable(
    pool: &sqlx::PgPool,
    organization_id: Uuid,
    limit: Limit,
    item_id: Uuid,
) -> Result<()> {
    ensure_editable(&mut *pool.acquire().await?, organization_id, limit, item_id).await
}

/// [`ensure_room`] on a pooled connection.
pub async fn check(pool: &sqlx::PgPool, organization_id: Uuid, limit: Limit) -> Result<()> {
    ensure_room(&mut *pool.acquire().await?, organization_id, limit).await
}

/// Refuses when the plan lacks `feature`.
pub async fn require_feature(
    conn: &mut PgConnection,
    organization_id: Uuid,
    feature: Feature,
) -> Result<()> {
    if effective(conn, organization_id).await?.has(feature) {
        return Ok(());
    }
    let upgrade_to = cheapest_with(feature);
    let upgrade = upgrade_to
        .as_deref()
        .map(|p| format!(" Upgrade to {p} to use it."))
        .unwrap_or_default();
    Err(Error::PlanLimit(Box::new(PlanLimitError {
        limit: feature.key().into(),
        current: 0,
        max: Some(0),
        upgrade_to,
        message: format!("{} are not part of your plan.{upgrade}", feature.noun()),
    })))
}

pub async fn has_feature(
    conn: &mut PgConnection,
    organization_id: Uuid,
    feature: Feature,
) -> Result<bool> {
    Ok(effective(conn, organization_id).await?.has(feature))
}

/// Refuses a date range reaching further back than `limit` days (report
/// history or CSV export). `from` is a Kampala date.
pub async fn ensure_window(
    conn: &mut PgConnection,
    organization_id: Uuid,
    limit: Limit,
    from: NaiveDate,
    today: NaiveDate,
) -> Result<()> {
    let plan = effective(conn, organization_id).await?;
    let Some(days) = plan.limit(limit) else {
        return Ok(());
    };
    let back = (today - from).num_days() + 1;
    if back <= days {
        return Ok(());
    }
    let mut err = limit_error(limit, back, days, cheapest_allowing(limit, back));
    if let Error::PlanLimit(e) = &mut err {
        e.message
            .push_str(" Older history is kept and shows again if you upgrade.");
    }
    Err(err)
}

/// History limited by plan: report history, CSV range and request logs.
const HISTORY_LIMITS: [Limit; 3] = [
    Limit::ReportHistoryDays,
    Limit::CsvExportDays,
    Limit::RequestLogRetentionDays,
];

/// History hidden by a recent downgrade: kept, not deleted, and shown again if
/// the organisation moves back up before `until`.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct HiddenHistory {
    pub from_plan_name: String,
    /// Request logs older than the current plan's window are deleted after this.
    /// Reports and CSV exports keep their data; only the window shrinks.
    pub until: DateTime<Utc>,
}

/// The most recent plan change in the last 30 days that shortened any history
/// window, if any.
pub async fn hidden_history(
    conn: &mut PgConnection,
    organization_id: Uuid,
) -> Result<Option<HiddenHistory>> {
    let now = effective(conn, organization_id).await?;
    let changes: Vec<(String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT from_plan, changed_at FROM plan_changes
          WHERE organization_id = $1 AND changed_at > now() - interval '30 days'
          ORDER BY changed_at DESC",
    )
    .bind(organization_id)
    .fetch_all(&mut *conn)
    .await?;
    let longer = |old: Option<i64>, new: Option<i64>| match (old, new) {
        (None, Some(_)) => true,
        (Some(o), Some(n)) => o > n,
        _ => false,
    };
    for (from, at) in changes {
        let before = combine(&from, None, &[], None);
        if HISTORY_LIMITS
            .iter()
            .any(|&l| longer(before.limit(l), now.limit(l)))
        {
            return Ok(Some(HiddenHistory {
                from_plan_name: before.plan_name,
                until: at + chrono::Duration::days(30),
            }));
        }
    }
    Ok(None)
}

/// Days of request logs shown for an organisation: its plan's. `None` (no
/// limit) falls back to the longest any plan keeps.
pub async fn retention_days(pool: &sqlx::PgPool, organization_id: Uuid) -> Result<i64> {
    let mut conn = pool.acquire().await?;
    let plan = effective(&mut conn, organization_id).await?;
    Ok(plan
        .limit(Limit::RequestLogRetentionDays)
        .unwrap_or_else(longest_retention))
}

fn retentions() -> impl Iterator<Item = i64> {
    config()
        .plans
        .iter()
        .filter_map(|p| resolved(&p.code))
        .filter_map(|(l, _)| {
            l.get(Limit::RequestLogRetentionDays.key())
                .copied()
                .flatten()
        })
}

/// Longest retention of any plan.
pub fn longest_retention() -> i64 {
    retentions().max().unwrap_or(30)
}

/// Worker job: deletes request logs past each organisation's retention. For
/// 30 days after a plan change the longer of the old and new retention applies
/// (older logs are hidden, not purged, in that time).
pub async fn purge_request_logs(pool: &sqlx::PgPool) -> Result<u64> {
    let shortest = retentions().min().unwrap_or(30);
    let orgs: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT organization_id FROM api_request_logs
          WHERE created_at < now() - make_interval(days => $1::int)",
    )
    .bind(i32::try_from(shortest).unwrap_or(30))
    .fetch_all(pool)
    .await?;
    let mut deleted = 0;
    for org in orgs {
        let mut days = retention_days(pool, org).await?;
        let recent: Vec<String> = sqlx::query_scalar(
            "SELECT from_plan FROM plan_changes
              WHERE organization_id = $1 AND changed_at > now() - interval '30 days'",
        )
        .bind(org)
        .fetch_all(pool)
        .await?;
        for from in recent {
            let old = combine(&from, None, &[], None)
                .limit(Limit::RequestLogRetentionDays)
                .unwrap_or_else(longest_retention);
            days = days.max(old);
        }
        deleted += sqlx::query(
            "DELETE FROM api_request_logs
              WHERE organization_id = $1 AND created_at < now() - make_interval(days => $2::int)",
        )
        .bind(org)
        .bind(i32::try_from(days).unwrap_or(i32::MAX))
        .execute(pool)
        .await?
        .rows_affected();
    }
    Ok(deleted)
}

/// Usage against each counted limit, for the Billing page.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Usage {
    pub limit: Limit,
    pub current: i64,
    /// `None` is unlimited.
    pub max: Option<i64>,
}

pub async fn usage(conn: &mut PgConnection, organization_id: Uuid) -> Result<Vec<Usage>> {
    let plan = effective(conn, organization_id).await?;
    let mut out = Vec::new();
    for limit in Limit::ALL.into_iter().filter(|l| l.counted()) {
        out.push(Usage {
            limit,
            current: count(conn, organization_id, limit).await?,
            max: plan.limit(limit),
        });
    }
    Ok(out)
}

/// Grants each live organisation the SMS credits its plan includes for the
/// month of `today` (Kampala), removing what was left of last month's. Safe to
/// run any number of times: a month is granted once per organisation. An
/// organisation that upgrades mid-month gets the new amount next month, unless
/// this is its first month with included credits. Returns how many were granted.
pub async fn grant_included_sms(pool: &sqlx::PgPool, today: chrono::NaiveDate) -> Result<u64> {
    use chrono::Datelike;
    use kivanta_notifications::{CreditKind, credits};
    use kivanta_projects::Environment;
    let period = today.with_day(1).unwrap_or(today);
    // Organisations with credits to grant, or included credits still to expire.
    let organizations: Vec<Uuid> = sqlx::query_scalar(
        "SELECT o.id FROM organizations o
          WHERE o.deleted_at IS NULL AND o.status = 'active' AND o.verification_status = 'verified'
            AND NOT EXISTS (SELECT 1 FROM credit_accounts a
                             WHERE a.organization_id = o.id AND a.environment = 'live'
                               AND a.kind = 'sms' AND a.included_period = $1)
          ORDER BY o.id",
    )
    .bind(period)
    .fetch_all(pool)
    .await?;
    let mut granted = 0;
    for organization_id in organizations {
        let mut tx = pool.begin().await?;
        let amount = effective(&mut tx, organization_id)
            .await?
            .limit(Limit::IncludedSmsCreditsPerMonth)
            .unwrap_or(0)
            .clamp(0, i64::from(i32::MAX)) as i32;
        let has_account: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM credit_accounts WHERE organization_id = $1
                AND environment = 'live' AND kind = 'sms' AND included_period IS NOT NULL)",
        )
        .bind(organization_id)
        .fetch_one(&mut *tx)
        .await?;
        if amount == 0 && !has_account {
            continue;
        }
        if credits::grant_included(
            &mut tx,
            organization_id,
            Environment::Live,
            CreditKind::Sms,
            amount,
            period,
        )
        .await?
        {
            granted += 1;
        }
        tx.commit().await?;
    }
    Ok(granted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_has_every_limit_for_self_serve_plans() {
        for plan in config().plans.iter().filter(|p| !p.staff_only) {
            for limit in Limit::ALL {
                assert!(
                    plan.limits.contains_key(limit.key()),
                    "{} lacks {}",
                    plan.code,
                    limit.key()
                );
            }
            assert!(plan.monthly_amount_minor.is_some() && plan.collection_fee_bps.is_some());
        }
    }

    #[test]
    fn payout_fee_bands() {
        assert_eq!(payout_fee(10_000), 1_000);
        assert_eq!(payout_fee(60_000), 1_000);
        assert_eq!(payout_fee(60_001), 1_500);
        assert_eq!(payout_fee(500_000), 1_500);
        assert_eq!(payout_fee(500_001), 2_500);
        assert_eq!(payout_fee(1_000_000), 2_500);
        assert_eq!(payout_fee(1_000_001), 3_500);
        assert_eq!(payout_fee(50_000_000), 3_500);
    }

    #[test]
    fn enterprise_starts_from_scale_and_overrides_win() {
        let scale = combine("scale", None, &[], None);
        let ent = combine("enterprise", None, &[], None);
        assert_eq!(ent.limits, scale.limits);
        assert_eq!(ent.features, scale.features);
        assert_eq!(ent.collection_fee_bps, scale.collection_fee_bps);
        let o = Overrides {
            monthly_amount_minor: Some(900_000),
            collection_fee_bps: Some(200),
            limits: sqlx::types::Json(BTreeMap::from([("webhook_endpoints".into(), None)])),
            features: sqlx::types::Json(BTreeMap::from([("payout_on_request".into(), false)])),
            ..Default::default()
        };
        let ent = combine("enterprise", Some(&o), &[], None);
        assert_eq!(ent.monthly_amount_minor, 900_000);
        assert_eq!(ent.collection_fee_bps, 200);
        assert_eq!(ent.limit(Limit::WebhookEndpoints), None);
        assert!(!ent.has(Feature::PayoutOnRequest));
        assert!(ent.overridden);
    }

    #[test]
    fn addons_raise_limits_and_price_on_their_plans_only() {
        let addons = [("extra_branch".to_owned(), 2), ("team_pack".to_owned(), 1)];
        let growth = combine("growth", None, &addons, None);
        assert_eq!(growth.limit(Limit::Branches), Some(7));
        assert_eq!(growth.limit(Limit::TeamMembers), Some(15));
        assert_eq!(growth.monthly_amount_minor, 49_000 + 20_000 + 15_000);
        let starter = combine("starter", None, &addons, None);
        assert_eq!(starter.limit(Limit::Branches), Some(1));
        assert_eq!(starter.monthly_amount_minor, 0);
        assert!(starter.addons.is_empty());
    }

    #[test]
    fn cheapest_plan_that_allows_more() {
        assert_eq!(
            cheapest_allowing(Limit::Branches, 2).as_deref(),
            Some("Growth")
        );
        assert_eq!(
            cheapest_allowing(Limit::Branches, 6).as_deref(),
            Some("Scale")
        );
        assert_eq!(cheapest_allowing(Limit::WebhookEndpoints, 21), None);
        assert_eq!(
            cheapest_with(Feature::AutoInvoiceReminders).as_deref(),
            Some("Growth")
        );
    }
}
