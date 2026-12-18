//! Daily reconciliation: is the ledger right, and does MTN agree with it?
//!
//! Once a day after `RUN_HOUR_EAT`, for each environment with MTN set up, the
//! worker checks the previous East Africa Time day:
//!
//! - **Ledger**: every transfer balances; no payee account is negative; money
//!   held, on its way and paid out in the ledger equals the settlement items and
//!   payouts behind it.
//! - **MTN**: every collection and payout Kivanta marked successful that day,
//!   MTN also reports as successful.
//! - **Funds** (live only): MTN's Collection and Disbursement balances together
//!   cover everything Kivanta owes payees. Sandbox balances are not real money.
//!
//! Any failed check pauses **all** payouts in that environment
//! (`payout_environment_pauses`) until staff look and resume them. A check that
//! could not run (MTN unreachable) leaves the run `incomplete`; it is retried
//! after [`RETRY_AFTER_MINUTES`] and never pauses payouts by itself.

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
/// Most collections or payouts confirmed with MTN per run.
const MTN_CHECK_LIMIT: i64 = 2_000;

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

/// The adapters reconciliation asks MTN through.
pub struct Mtn {
    pub collection: Option<Arc<dyn MobileMoneyProvider>>,
    pub payouts: Option<Arc<dyn PayoutProvider>>,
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
        "SELECT COALESCE(SUM(net_minor), 0)::bigint FROM settlement_items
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
        "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM payouts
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

/// Asks MTN about each id; returns the ones MTN does not report as successful.
async fn confirm<F, Fut>(ids: &[Uuid], status: F) -> std::result::Result<Vec<String>, String>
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
            Ok(other) => disagree.push(format!("{id}: MTN says {other:?}")),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(disagree)
}

fn mtn_check(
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
            "MTN is not set up for this environment",
        );
    }
    match result {
        Ok(d) if d.is_empty() => check(
            key,
            label,
            CheckOutcome::Passed,
            format!("{count} confirmed by MTN"),
        ),
        Ok(d) => check(
            key,
            label,
            CheckOutcome::Failed,
            format!(
                "{} of {count} not successful at MTN: {}",
                d.len(),
                d.into_iter().take(5).collect::<Vec<_>>().join("; ")
            ),
        ),
        Err(e) => check(
            key,
            label,
            CheckOutcome::NotChecked,
            format!("MTN could not be reached: {e}"),
        ),
    }
}

/// UGX amount from MTN's balance, or why it can't be used.
fn ugx(balance: &AccountBalance) -> std::result::Result<i64, String> {
    if balance.currency != "UGX" {
        return Err(format!("MTN reported {}, not UGX", balance.currency));
    }
    balance
        .available
        .split('.')
        .next()
        .and_then(|w| w.trim().parse::<i64>().ok())
        .ok_or_else(|| format!("MTN's balance {:?} is not a number", balance.available))
}

async fn funds_check(pool: &PgPool, environment: Environment, mtn: &Mtn) -> Result<Check> {
    const KEY: &str = "funds_cover";
    const LABEL: &str = "MTN balances cover what payees are owed";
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
    let (Some(collection), Some(payouts)) = (&mtn.collection, &mtn.payouts) else {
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
        (Ok(c), Ok(d)) => (ugx(&c), ugx(&d)),
        (Err(e), _) | (_, Err(e)) => {
            return Ok(check(
                KEY,
                LABEL,
                CheckOutcome::NotChecked,
                format!("MTN could not be reached: {e}"),
            ));
        }
    };
    Ok(match balances {
        (Ok(c), Ok(d)) if c + d >= owed => check(
            KEY,
            LABEL,
            CheckOutcome::Passed,
            format!("MTN holds UGX {} for UGX {owed} owed", c + d),
        ),
        (Ok(c), Ok(d)) => check(
            KEY,
            LABEL,
            CheckOutcome::Failed,
            format!("MTN holds UGX {} but payees are owed UGX {owed}", c + d),
        ),
        (Err(e), _) | (_, Err(e)) => check(KEY, LABEL, CheckOutcome::NotChecked, e),
    })
}

/// Runs every check for `environment` and `day`, stores the run, and pauses
/// payouts on a mismatch.
pub async fn run(
    pool: &PgPool,
    environment: Environment,
    now: DateTime<Utc>,
    mtn: &Mtn,
    triggered_by: Option<(Uuid, &RequestContext)>,
) -> Result<ReconciliationRun> {
    let started_at = Utc::now();
    let (day, start, end) = yesterday(now);
    let mut checks = ledger_checks(pool, environment).await?;

    let collections: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM payments WHERE environment = $1 AND status = 'succeeded'
            AND provider = 'mtn_momo_ug' AND completed_at >= $2 AND completed_at < $3 ORDER BY completed_at LIMIT $4",
    )
    .bind(environment)
    .bind(start)
    .bind(end)
    .bind(MTN_CHECK_LIMIT)
    .fetch_all(pool)
    .await?;
    let result = match &mtn.collection {
        Some(p) => {
            confirm(&collections, |id| {
                let p = p.clone();
                async move { p.collection_status(&id).await }
            })
            .await
        }
        None => Ok(vec![]),
    };
    checks.push(mtn_check(
        "collections_confirmed",
        "Yesterday's collections are successful at MTN",
        collections.len(),
        result,
        mtn.collection.is_none() && !collections.is_empty(),
    ));

    let payouts: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM payouts WHERE environment = $1 AND status = 'succeeded'
            AND provider = 'mtn_momo_ug' AND completed_at >= $2 AND completed_at < $3 ORDER BY completed_at LIMIT $4",
    )
    .bind(environment)
    .bind(start)
    .bind(end)
    .bind(MTN_CHECK_LIMIT)
    .fetch_all(pool)
    .await?;
    let result = match &mtn.payouts {
        Some(p) => {
            confirm(&payouts, |id| {
                let p = p.clone();
                async move { p.transfer_status(&id).await }
            })
            .await
        }
        None => Ok(vec![]),
    };
    checks.push(mtn_check(
        "payouts_confirmed",
        "Yesterday's payouts are successful at MTN",
        payouts.len(),
        result,
        mtn.payouts.is_none() && !payouts.is_empty(),
    ));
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
    if status == RunStatus::Mismatch {
        let failed: Vec<&str> = checks
            .iter()
            .filter(|c| c.outcome == CheckOutcome::Failed)
            .map(|c| c.label.as_str())
            .collect();
        let reason = format!("Reconciliation for {day} failed: {}", failed.join("; "));
        sqlx::query(
            "INSERT INTO payout_environment_pauses (environment, reason, reconciliation_run_id)
             VALUES ($1, $2, $3) ON CONFLICT (environment) DO NOTHING",
        )
        .bind(environment)
        .bind(&reason)
        .bind(id)
        .execute(&mut *tx)
        .await?;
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
    mtn: impl Fn(Environment) -> Mtn,
) -> Result<Vec<ReconciliationRun>> {
    if (now + Duration::hours(3)).hour() < RUN_HOUR_EAT {
        return Ok(vec![]);
    }
    let (day, _, _) = yesterday(now);
    let mut out = Vec::new();
    for environment in [Environment::Live, Environment::Sandbox] {
        let adapters = mtn(environment);
        if adapters.collection.is_none() {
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
pub fn adapters(snapshot: &crate::provider_credentials::Snapshot, environment: Environment) -> Mtn {
    Mtn {
        collection: snapshot
            .payments
            .router(environment)
            .provider(ProviderId::MtnMomoUg),
        payouts: snapshot.payouts(environment),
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
        assert_eq!(ugx(&b("125000", "UGX")), Ok(125_000));
        assert_eq!(ugx(&b("125000.00", "UGX")), Ok(125_000));
        assert!(ugx(&b("10", "EUR")).is_err());
    }
}
