//! Daily reconciliation: is the ledger right, and do MTN and Airtel agree with it?
//!
//! Once a day after `RUN_HOUR_EAT`, for each environment with MTN or Airtel set up, the
//! worker checks the previous East Africa Time day:
//!
//! - **Ledger**: every transfer balances; no payee account is negative; money
//!   held, on its way and paid out in the ledger equals the settlement items and
//!   payouts behind it.
//! - **MTN** and **Airtel**: every collection and payout Kivanta marked
//!   successful that day on that network, the network also reports as successful.
//!   Refunds are checked the same way on days that have any.
//! - **Funds** (live only): MTN's Collection and Disbursement balances, plus the
//!   Airtel Money balance when Airtel is set up, together cover everything
//!   Kivanta owes payees. Sandbox balances are not real money.
//!
//! Any failed check pauses **all** payouts in that environment
//! (`payout_environment_pauses`) until staff look and resume them, and emails
//! every super admin (`alerts`). A check that
//! could not run (a network unreachable) leaves the run `incomplete`; it is retried
//! after [`RETRY_AFTER_MINUTES`] and never pauses payouts by itself. If a day is
//! still incomplete [`INCOMPLETE_ALERT_AFTER_HOURS`] after its first attempt,
//! super admins are alerted once for that day.

use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_projects::Environment;
use kivanta_providers::{
    AccountBalance, MobileMoneyProvider, PayoutProvider, ProviderId, ProviderOutcome,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

/// Hour of the day (East Africa Time) after which yesterday is reconciled.
pub const RUN_HOUR_EAT: u32 = 2;
pub const RETRY_AFTER_MINUTES: i64 = 30;
/// Staff are alerted once when a day's run has been incomplete this long.
pub const INCOMPLETE_ALERT_AFTER_HOURS: i64 = 3;
/// Most collections or payouts confirmed with each network per run.
const CHECK_LIMIT: i64 = 2_000;

text_enum! {
    pub enum RunStatus {
        Matched => "matched",
        Mismatch => "mismatch",
        Incomplete => "incomplete",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckOutcome {
    Passed,
    Failed,
    /// Could not run (MTN unreachable); the run is retried.
    NotChecked,
    /// Does not apply here (e.g. funds in the sandbox).
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Check {
    pub key: String,
    pub label: String,
    pub outcome: CheckOutcome,
    pub detail: String,
}

fn check(key: &str, label: &str, outcome: CheckOutcome, detail: impl Into<String>) -> Check {
    Check {
        key: key.into(),
        label: label.into(),
        outcome,
        detail: detail.into(),
    }
}

fn equal(key: &str, label: &str, ledger: i64, records: i64, what: &str) -> Check {
    if ledger == records {
        check(
            key,
            label,
            CheckOutcome::Passed,
            format!("UGX {ledger} in both"),
        )
    } else {
        check(
            key,
            label,
            CheckOutcome::Failed,
            format!("ledger UGX {ledger}, {what} UGX {records}"),
        )
    }
}

/// The adapters reconciliation asks the networks through. `collection` and
/// `payouts` are MTN's.
#[derive(Default, Clone)]
pub struct Networks {
    pub collection: Option<Arc<dyn MobileMoneyProvider>>,
    pub payouts: Option<Arc<dyn PayoutProvider>>,
    pub airtel_collection: Option<Arc<dyn MobileMoneyProvider>>,
    pub airtel_payouts: Option<Arc<dyn PayoutProvider>>,
}

/// The EAT day before `now`, and its bounds in UTC.
fn yesterday(now: DateTime<Utc>) -> (NaiveDate, DateTime<Utc>, DateTime<Utc>) {
    let day = (now + Duration::hours(3)).date_naive() - Duration::days(1);
    let start = day.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc() - Duration::hours(3);
    (day, start, start + Duration::days(1))
}

async fn sum(pool: &PgPool, sql: &str, environment: Environment) -> Result<i64> {
    Ok(sqlx::query_scalar(sql)
        .bind(environment)
        .fetch_one(pool)
        .await?)
}

async fn ledger(pool: &PgPool, environment: Environment, account: &str) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM ledger_entries
          WHERE environment = $1 AND account = $2",
    )
    .bind(environment)
    .bind(account)
    .fetch_one(pool)
    .await?)
}

async fn ledger_checks(pool: &PgPool, environment: Environment) -> Result<Vec<Check>> {
    let unbalanced = sum(
        pool,
        "SELECT COUNT(*) FROM (SELECT transfer_id FROM ledger_entries WHERE environment = $1
          GROUP BY transfer_id HAVING SUM(amount_minor) <> 0) t",
        environment,
    )
    .await?;
    let negative = sum(
        pool,
        "SELECT COUNT(*) FROM (SELECT 1 FROM ledger_entries
          WHERE environment = $1 AND account LIKE 'payee_%'
          GROUP BY organization_id, project_id, account HAVING SUM(amount_minor) < 0) t",
        environment,
    )
    .await?;
    let held = sum(
        pool,
        "SELECT COALESCE(SUM(net_minor - refunded_minor), 0)::bigint FROM settlement_items
          WHERE environment = $1 AND released_at IS NULL",
        environment,
    )
    .await?;
    let open = sum(
        pool,
        "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM payouts
          WHERE environment = $1 AND status IN ('queued', 'submitted', 'review')",
        environment,
    )
    .await?;
    let paid = sum(
        pool,
        "SELECT COALESCE(SUM(amount_minor - kivanta_fee_minor), 0)::bigint FROM payouts
          WHERE environment = $1 AND status = 'succeeded'",
        environment,
    )
    .await?;
    Ok(vec![
        if unbalanced == 0 {
            check(
                "ledger_balanced",
                "Every ledger transfer balances",
                CheckOutcome::Passed,
                "All transfers sum to zero",
            )
        } else {
            check(
                "ledger_balanced",
                "Every ledger transfer balances",
                CheckOutcome::Failed,
                format!("{unbalanced} transfers do not sum to zero"),
            )
        },
        if negative == 0 {
            check(
                "no_negative_balances",
                "No payee balance is negative",
                CheckOutcome::Passed,
                "None negative",
            )
        } else {
            check(
                "no_negative_balances",
                "No payee balance is negative",
                CheckOutcome::Failed,
                format!("{negative} payee balances are negative"),
            )
        },
        equal(
            "held_matches",
            "Held money matches collections",
            ledger(pool, environment, "payee_pending").await?,
            held,
            "unreleased collections",
        ),
        equal(
            "in_payout_matches",
            "Money on its way matches open payouts",
            ledger(pool, environment, "payee_in_payout").await?,
            open,
            "open payouts",
        ),
        equal(
            "paid_out_matches",
            "Paid out matches completed payouts",
            ledger(pool, environment, "payee_paid_out").await?,
            paid,
            "completed payouts",
        ),
    ])
}

/// Ids of `table` (payments, payouts or refunds) on `provider` that succeeded in the window.
async fn succeeded(
    pool: &PgPool,
    table: &str,
    environment: Environment,
    provider: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<Uuid>> {
    let sql = match table {
        "refunds" => "SELECT id FROM refunds WHERE environment = $1 AND status = 'succeeded'
            AND provider = $2 AND completed_at >= $3 AND completed_at < $4 ORDER BY completed_at LIMIT $5",
        "payments" => "SELECT id FROM payments WHERE environment = $1 AND status = 'succeeded'
            AND provider = $2 AND completed_at >= $3 AND completed_at < $4 ORDER BY completed_at LIMIT $5",
        _ => "SELECT id FROM payouts WHERE environment = $1 AND status = 'succeeded'
            AND provider = $2 AND completed_at >= $3 AND completed_at < $4 ORDER BY completed_at LIMIT $5",
    };
    Ok(sqlx::query_scalar(sql)
        .bind(environment)
        .bind(provider)
        .bind(start)
        .bind(end)
        .bind(CHECK_LIMIT)
        .fetch_all(pool)
        .await?)
}

/// Asks the network about each id; returns the ones it does not report as successful.
async fn confirm<F, Fut>(
    network: &str,
    ids: &[Uuid],
    status: F,
) -> std::result::Result<Vec<String>, String>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<
            Output = std::result::Result<ProviderOutcome, kivanta_providers::ProviderError>,
        >,
{
    let mut disagree = Vec::new();
    for id in ids {
        match status(id.to_string()).await {
            Ok(ProviderOutcome::Successful { .. }) => {}
            Ok(other) => disagree.push(format!("{id}: {network} says {other:?}")),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(disagree)
}

fn network_check(
    network: &str,
    key: &str,
    label: &str,
    count: usize,
    result: std::result::Result<Vec<String>, String>,
    missing: bool,
) -> Check {
    if missing {
        return check(
            key,
            label,
            CheckOutcome::NotChecked,
            format!("{network} is not set up for this environment"),
        );
    }
    match result {
        Ok(d) if d.is_empty() => check(
            key,
            label,
            CheckOutcome::Passed,
            format!("{count} confirmed by {network}"),
        ),
        Ok(d) => check(
            key,
            label,
            CheckOutcome::Failed,
            format!(
                "{} of {count} not successful at {network}: {}",
                d.len(),
                d.into_iter().take(5).collect::<Vec<_>>().join("; ")
            ),
        ),
        Err(e) => check(
            key,
            label,
            CheckOutcome::NotChecked,
            format!("{network} could not be reached: {e}"),
        ),
    }
}

/// UGX amount from a network's balance, or why it can't be used.
fn ugx(network: &str, balance: &AccountBalance) -> std::result::Result<i64, String> {
    if balance.currency != "UGX" {
        return Err(format!("{network} reported {}, not UGX", balance.currency));
    }
    balance
        .available
        .split('.')
        .next()
        .and_then(|w| w.trim().replace(',', "").parse::<i64>().ok())
        .ok_or_else(|| {
            format!(
                "{network}'s balance {:?} is not a number",
                balance.available
            )
        })
}

async fn funds_check(
    pool: &PgPool,
    environment: Environment,
    networks: &Networks,
) -> Result<Check> {
    const KEY: &str = "funds_cover";
    const LABEL: &str = "Network balances cover what payees are owed";
    if environment == Environment::Sandbox {
        return Ok(check(
            KEY,
            LABEL,
            CheckOutcome::Skipped,
            "Sandbox balances are not real money",
        ));
    }
    let owed = sum(
        pool,
        "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM ledger_entries
          WHERE environment = $1 AND account IN ('payee_pending', 'payee_available', 'payee_in_payout',
                                                 'refunds_in_progress')",
        environment,
    )
    .await?;
    let (Some(collection), Some(payouts)) = (&networks.collection, &networks.payouts) else {
        return Ok(check(
            KEY,
            LABEL,
            CheckOutcome::NotChecked,
            "MTN Collection and Disbursement must both be set up",
        ));
    };
    let balances = match (
        collection.collection_balance().await,
        payouts.balance().await,
    ) {
        (Ok(c), Ok(d)) => (ugx("MTN", &c), ugx("MTN", &d)),
        (Err(e), _) | (_, Err(e)) => {
            return Ok(check(
                KEY,
                LABEL,
                CheckOutcome::NotChecked,
                format!("MTN could not be reached: {e}"),
            ));
        }
    };
    let mtn_held = match balances {
        (Ok(c), Ok(d)) => c + d,
        (Err(e), _) | (_, Err(e)) => return Ok(check(KEY, LABEL, CheckOutcome::NotChecked, e)),
    };
    let airtel_held = match &networks.airtel_payouts {
        Some(airtel) => match airtel.balance().await {
            Ok(b) => match ugx("Airtel", &b) {
                Ok(v) => Some(v),
                Err(e) => return Ok(check(KEY, LABEL, CheckOutcome::NotChecked, e)),
            },
            Err(e) => {
                return Ok(check(
                    KEY,
                    LABEL,
                    CheckOutcome::NotChecked,
                    format!("Airtel could not be reached: {e}"),
                ));
            }
        },
        None => None,
    };
    let held = mtn_held + airtel_held.unwrap_or(0);
    let parts = match airtel_held {
        Some(a) => format!("MTN UGX {mtn_held} + Airtel UGX {a}"),
        None => format!("MTN UGX {mtn_held}"),
    };
    Ok(if held >= owed {
        check(
            KEY,
            LABEL,
            CheckOutcome::Passed,
            format!("Networks hold UGX {held} ({parts}) for UGX {owed} owed"),
        )
    } else {
        check(
            KEY,
            LABEL,
            CheckOutcome::Failed,
            format!("Networks hold UGX {held} ({parts}) but payees are owed UGX {owed}"),
        )
    })
}

/// Runs every check for `environment` and `day`, stores the run, and pauses
/// payouts on a mismatch.
pub async fn run(
    pool: &PgPool,
    environment: Environment,
    now: DateTime<Utc>,
    mtn: &Networks,
    triggered_by: Option<(Uuid, &RequestContext)>,
) -> Result<ReconciliationRun> {
    let started_at = Utc::now();
    let (day, start, end) = yesterday(now);
    let mut checks = ledger_checks(pool, environment).await?;

    for (network, provider, collection, payouts) in [
        ("MTN", "mtn_momo_ug", &mtn.collection, &mtn.payouts),
        (
            "Airtel",
            "airtel_money_ug",
            &mtn.airtel_collection,
            &mtn.airtel_payouts,
        ),
    ] {
        let prefix = if network == "MTN" { "" } else { "airtel_" };
        let collections = succeeded(pool, "payments", environment, provider, start, end).await?;
        let result = match collection {
            Some(p) => {
                confirm(network, &collections, |id| {
                    let p = p.clone();
                    async move { p.collection_status(&id).await }
                })
                .await
            }
            None => Ok(vec![]),
        };
        // Airtel's checks appear only once Airtel is set up or has been used.
        if network == "MTN" || collection.is_some() || !collections.is_empty() {
            checks.push(network_check(
                network,
                &format!("{prefix}collections_confirmed"),
                &format!("Yesterday's collections are successful at {network}"),
                collections.len(),
                result,
                collection.is_none() && !collections.is_empty(),
            ));
        }
        let sent = succeeded(pool, "payouts", environment, provider, start, end).await?;
        let result = match payouts {
            Some(p) => {
                confirm(network, &sent, |id| {
                    let p = p.clone();
                    async move { p.transfer_status(&id).await }
                })
                .await
            }
            None => Ok(vec![]),
        };
        if network == "MTN" || payouts.is_some() || !sent.is_empty() {
            checks.push(network_check(
                network,
                &format!("{prefix}payouts_confirmed"),
                &format!("Yesterday's payouts are successful at {network}"),
                sent.len(),
                result,
                payouts.is_none() && !sent.is_empty(),
            ));
        }
        // Refunds go out through the same transfer API as payouts. The check
        // appears only on days with refunds.
        let refunded = succeeded(pool, "refunds", environment, provider, start, end).await?;
        if !refunded.is_empty() {
            let result = match payouts {
                Some(p) => {
                    confirm(network, &refunded, |id| {
                        let p = p.clone();
                        async move { p.transfer_status(&id).await }
                    })
                    .await
                }
                None => Ok(vec![]),
            };
            checks.push(network_check(
                network,
                &format!("{prefix}refunds_confirmed"),
                &format!("Yesterday's refunds are successful at {network}"),
                refunded.len(),
                result,
                payouts.is_none(),
            ));
        }
    }
    checks.push(funds_check(pool, environment, mtn).await?);

    let status = if checks.iter().any(|c| c.outcome == CheckOutcome::Failed) {
        RunStatus::Mismatch
    } else if checks.iter().any(|c| c.outcome == CheckOutcome::NotChecked) {
        RunStatus::Incomplete
    } else {
        RunStatus::Matched
    };

    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO reconciliation_runs (id, environment, run_date, status, checks, triggered_by, started_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (environment, run_date) DO UPDATE
            SET status = EXCLUDED.status, checks = EXCLUDED.checks, triggered_by = EXCLUDED.triggered_by,
                started_at = EXCLUDED.started_at, finished_at = now()
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(environment)
    .bind(day)
    .bind(status)
    .bind(serde_json::to_value(&checks).map_err(Error::internal)?)
    .bind(triggered_by.map(|(u, _)| u))
    .bind(started_at)
    .fetch_one(&mut *tx)
    .await?;
    if let Some((user, ctx)) = triggered_by {
        kivanta_audit::record(
            &mut *tx,
            &AuditEvent::by_user(user, actions::RECONCILIATION_RUN)
                .target("reconciliation_run", id)
                .context(ctx)
                .metadata(json!({ "environment": environment, "status": status })),
        )
        .await?;
    }
    if status == RunStatus::Incomplete {
        // Once per day and environment, after it has stayed incomplete for hours.
        let late: Option<DateTime<Utc>> = sqlx::query_scalar(
            "UPDATE reconciliation_runs SET incomplete_alerted_at = now()
              WHERE id = $1 AND incomplete_alerted_at IS NULL
                AND first_started_at <= now() - make_interval(hours => $2::int)
              RETURNING first_started_at",
        )
        .bind(id)
        .bind(INCOMPLETE_ALERT_AFTER_HOURS as i32)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(since) = late {
            let unchecked: Vec<String> = checks
                .iter()
                .filter(|c| c.outcome == CheckOutcome::NotChecked)
                .map(|c| format!("{} ({})", c.label, c.detail))
                .collect();
            let hours = (Utc::now() - since).num_hours();
            crate::alerts::raise(
                &mut tx,
                "reconciliation_run",
                id,
                None,
                &crate::alerts::Alert {
                    kind: "reconciliation_incomplete".into(),
                    environment,
                    title: format!("Reconciliation for {day} could not finish"),
                    detail: format!(
                        "The {environment} reconciliation for {day} has not finished after {hours} hours: {}. Payouts are not paused; it keeps retrying every {RETRY_AFTER_MINUTES} minutes. Check the network credentials in Control, or run it again from Reconciliation.",
                        unchecked.join("; ")
                    ),
                    path: "/admin/reconciliation".into(),
                },
            )
            .await?;
        }
    }
    if status == RunStatus::Mismatch {
        let failed: Vec<&str> = checks
            .iter()
            .filter(|c| c.outcome == CheckOutcome::Failed)
            .map(|c| c.label.as_str())
            .collect();
        let reason = format!("Reconciliation for {day} failed: {}", failed.join("; "));
        let paused = sqlx::query(
            "INSERT INTO payout_environment_pauses (environment, reason, reconciliation_run_id)
             VALUES ($1, $2, $3) ON CONFLICT (environment) DO NOTHING",
        )
        .bind(environment)
        .bind(&reason)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
        // One alert per pause, not per rerun while already paused.
        if paused {
            crate::alerts::raise(
                &mut tx,
                "reconciliation_run",
                id,
                None,
                &crate::alerts::Alert {
                    kind: "reconciliation_mismatch".into(),
                    environment,
                    title: format!("Reconciliation for {day} failed: payouts paused"),
                    detail: format!(
                        "{reason}. Every {environment} payout is paused until staff look into it and resume them."
                    ),
                    path: "/admin/reconciliation".into(),
                },
            )
            .await?;
        }
        kivanta_audit::record(
            &mut *tx,
            &AuditEvent::by_system(actions::RECONCILIATION_MISMATCH)
                .target("reconciliation_run", id)
                .metadata(json!({ "environment": environment, "failed": failed })),
        )
        .await?;
        tracing::error!(%environment, %day, ?failed, "reconciliation mismatch: payouts paused");
    }
    tx.commit().await?;
    one(pool, id).await
}

/// Worker job: reconciles yesterday for each environment once a day, retrying
/// an incomplete run. Returns the runs it made.
pub async fn run_due(
    pool: &PgPool,
    now: DateTime<Utc>,
    mtn: impl Fn(Environment) -> Networks,
) -> Result<Vec<ReconciliationRun>> {
    if (now + Duration::hours(3)).hour() < RUN_HOUR_EAT {
        return Ok(vec![]);
    }
    let (day, _, _) = yesterday(now);
    let mut out = Vec::new();
    for environment in [Environment::Live, Environment::Sandbox] {
        let adapters = mtn(environment);
        if adapters.collection.is_none() && adapters.airtel_collection.is_none() {
            continue;
        }
        let existing: Option<(RunStatus, DateTime<Utc>)> = sqlx::query_as(
            "SELECT status, finished_at FROM reconciliation_runs WHERE environment = $1 AND run_date = $2",
        )
        .bind(environment)
        .bind(day)
        .fetch_optional(pool)
        .await?;
        let due = match existing {
            None => true,
            Some((RunStatus::Incomplete, at)) => at < now - Duration::minutes(RETRY_AFTER_MINUTES),
            Some(_) => false,
        };
        if !due {
            continue;
        }
        // One worker per environment and day.
        let mut lock = pool.acquire().await?;
        let got: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtextextended($1, 0))")
            .bind(format!("reconcile:{environment}:{day}"))
            .fetch_one(&mut *lock)
            .await?;
        if !got {
            continue;
        }
        let result = run(pool, environment, now, &adapters, None).await;
        sqlx::query("SELECT pg_advisory_unlock(hashtextextended($1, 0))")
            .bind(format!("reconcile:{environment}:{day}"))
            .execute(&mut *lock)
            .await?;
        out.push(result?);
    }
    Ok(out)
}

// ---- Control ------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ReconciliationRun {
    pub id: Uuid,
    pub environment: Environment,
    pub run_date: NaiveDate,
    pub status: RunStatus,
    #[schema(value_type = Vec<Check>)]
    pub checks: sqlx::types::Json<Vec<Check>>,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EnvironmentPause {
    pub environment: Environment,
    pub reason: String,
    pub reconciliation_run_id: Option<Uuid>,
    pub paused_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ReconciliationOverview {
    pub pauses: Vec<EnvironmentPause>,
    pub runs: Vec<ReconciliationRun>,
}

const RUN_COLUMNS: &str = "id, environment, run_date, status, checks, started_at, finished_at";

async fn one(pool: &PgPool, id: Uuid) -> Result<ReconciliationRun> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RUN_COLUMNS} FROM reconciliation_runs WHERE id = $1"
    ))
    .bind(id)
    .fetch_one(pool)
    .await?)
}

pub async fn overview(pool: &PgPool) -> Result<ReconciliationOverview> {
    Ok(ReconciliationOverview {
        pauses: sqlx::query_as(
            "SELECT environment, reason, reconciliation_run_id, paused_at FROM payout_environment_pauses",
        )
        .fetch_all(pool)
        .await?,
        runs: sqlx::query_as(&format!(
            "SELECT {RUN_COLUMNS} FROM reconciliation_runs ORDER BY run_date DESC, environment LIMIT 60"
        ))
        .fetch_all(pool)
        .await?,
    })
}

/// Staff resume an environment's payouts after looking into a mismatch.
pub async fn resume(
    pool: &PgPool,
    staff_id: Uuid,
    environment: Environment,
    ctx: &RequestContext,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let reason: Option<String> = sqlx::query_scalar(
        "DELETE FROM payout_environment_pauses WHERE environment = $1 RETURNING reason",
    )
    .bind(environment)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(reason) = reason else {
        return Err(Error::Conflict(
            "payouts are not paused in this environment".into(),
        ));
    };
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::PAYOUTS_ENVIRONMENT_RESUMED)
            .context(ctx)
            .metadata(json!({ "environment": environment, "pause_reason": reason })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The adapters for an environment from the provider registry snapshot.
pub fn adapters(
    snapshot: &crate::provider_credentials::Snapshot,
    environment: Environment,
) -> Networks {
    Networks {
        collection: snapshot
            .payments
            .router(environment)
            .provider(ProviderId::MtnMomoUg),
        payouts: snapshot.payouts(environment),
        airtel_collection: snapshot
            .payments
            .router(environment)
            .provider(ProviderId::AirtelMoneyUg),
        airtel_payouts: snapshot.payouts_for(environment, ProviderId::AirtelMoneyUg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn yesterday_is_the_previous_eat_day() {
        // 22:30 UTC on the 18th is 01:30 EAT on the 19th: yesterday is the 18th.
        let (day, start, end) = yesterday(
            Utc.with_ymd_and_hms(2026, 12, 18, 22, 30, 0)
                .single()
                .expect("valid"),
        );
        assert_eq!(day, NaiveDate::from_ymd_opt(2026, 12, 18).expect("valid"));
        assert_eq!(
            start,
            Utc.with_ymd_and_hms(2026, 12, 17, 21, 0, 0)
                .single()
                .expect("valid")
        );
        assert_eq!(
            end,
            Utc.with_ymd_and_hms(2026, 12, 18, 21, 0, 0)
                .single()
                .expect("valid")
        );
    }

    #[test]
    fn reads_ugx_balances_only() {
        let b = |a: &str, c: &str| AccountBalance {
            available: a.into(),
            currency: c.into(),
        };
        assert_eq!(ugx("MTN", &b("125000", "UGX")), Ok(125_000));
        assert_eq!(ugx("Airtel", &b("37,600.00", "UGX")), Ok(37_600));
        assert_eq!(ugx("MTN", &b("125000.00", "UGX")), Ok(125_000));
        assert!(ugx("MTN", &b("10", "EUR")).is_err());
    }
}
