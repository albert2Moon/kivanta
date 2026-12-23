//! Payouts: sending a payee's available balance to its MoMo payout number.
//!
//! A payout is created on a daily schedule (`scheduled_payout_hour_eat`) or
//! when an owner asks for one. Creating it moves the amount from
//! `payee_available` to `payee_in_payout` in the same transaction, so the same
//! money can never be paid out twice. Then the worker:
//!
//! 1. marks it `submitted` and commits **before** calling MTN, so a crash can
//!    only leave a payout MTN may have, never one sent twice;
//! 2. asks MTN to transfer, with the payout id as MTN's reference (a retry
//!    with the same reference is refused by MTN as a duplicate);
//! 3. asks MTN for the transfer's status until it is final. Success moves the
//!    money to `payee_paid_out`; a refusal returns it to `payee_available`.
//!    If MTN has no record of the transfer it is sent again with the same
//!    reference, and after [`MAX_ATTEMPTS`] it goes to staff (`review`).
//!
//! MTN's transfer fee is taken from the payout (the payee pays it). Payouts
//! are paused while staff have paused the organisation, while an organisation
//! is on a billing hold (live only), or while it has an open or confirmed risk
//! flag in that environment.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result,
    money::{Currency, Money},
    text_enum,
};
use kivanta_outbox::{NewEvent, topics};
use kivanta_projects::Environment;
use kivanta_providers::{
    Msisdn, PayoutProvider, ProviderError, ProviderId, ProviderOutcome, TransferRequest,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::settlement::{self, rules};

/// Sends (first one included) before a payout MTN has no record of goes to staff.
pub const MAX_ATTEMPTS: i32 = 5;

text_enum! {
    pub enum PayoutStatus {
        Queued => "queued",
        Submitted => "submitted",
        Succeeded => "succeeded",
        Failed => "failed",
        Review => "review",
    }
}

text_enum! {
    pub enum PayoutTrigger {
        Scheduled => "scheduled",
        Requested => "requested",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Payout {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub environment: Environment,
    /// Masked, e.g. `256*******456`.
    pub number: String,
    pub account_name: String,
    /// The network that sends the money: `mtn_momo_ug` or `airtel_money_ug`.
    pub provider: ProviderId,
    /// Taken from the balance.
    pub amount_minor: i64,
    /// The network's transfer fee (MTN's or Airtel's), taken from `amount_minor`.
    pub mtn_fee_minor: i64,
    /// Kivanta's payout fee (0 when the plan makes this payout free).
    pub kivanta_fee_minor: i64,
    /// What arrives on the payout number.
    pub sent_minor: i64,
    pub trigger: PayoutTrigger,
    pub status: PayoutStatus,
    /// MTN's transaction id once paid.
    pub provider_reference: Option<String>,
    pub failure_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

const COLUMNS: &str = "id, project_id, environment, '256*******' || right(msisdn, 3) AS number,
    account_name, provider, amount_minor, mtn_fee_minor, kivanta_fee_minor, sent_minor, trigger, status,
    provider_reference, failure_reason, created_at, completed_at";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct RequestPayoutInput {
    pub environment: Environment,
    /// UGX; the whole available balance when left out.
    pub amount_minor: Option<i64>,
}

/// One tier of MTN's payout fee: payouts up to `up_to_minor` cost `fee_minor`.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FeeTier {
    pub up_to_minor: i64,
    pub fee_minor: i64,
}

/// MTN's fee for sending `amount`. The sandbox charges nothing. Live tiers come
/// from Kivanta's agreement with MTN (`mtn_payout_fee_tiers_live`); until they
/// are set, live payouts are refused rather than guessed.
pub fn mtn_fee(environment: Environment, amount: i64) -> Result<i64> {
    transfer_fee(environment, ProviderId::MtnMomoUg, amount)
}

/// The network's fee for sending `amount` (MTN's or Airtel's). Free in the
/// sandbox; live amounts come from Kivanta's agreement with each network and
/// are refused until set.
pub fn transfer_fee(environment: Environment, provider: ProviderId, amount: i64) -> Result<i64> {
    let (network, tiers) = match provider {
        ProviderId::MtnMomoUg => ("MTN", rules().mtn_payout_fee_tiers_live.as_ref()),
        ProviderId::AirtelMoneyUg => ("Airtel", rules().airtel_payout_fee_tiers_live.as_ref()),
    };
    match environment {
        Environment::Sandbox => Ok(0),
        Environment::Live => {
            let tiers = tiers.ok_or_else(|| {
                Error::PreconditionFailed(format!(
                    "live payouts are not available yet: {network}'s payout fees have not been set up"
                ))
            })?;
            tiers
                .iter()
                .find(|t| amount <= t.up_to_minor)
                .map(|t| t.fee_minor)
                .ok_or_else(|| {
                    Error::validation(
                        "amount_minor",
                        format!("is above {network}'s largest payout amount"),
                    )
                })
        }
    }
}

/// "MTN" or "Airtel", for messages.
pub fn network_name(provider: ProviderId) -> &'static str {
    match provider {
        ProviderId::MtnMomoUg => "MTN",
        ProviderId::AirtelMoneyUg => "Airtel",
    }
}

/// `UGX 10,000`.
pub(crate) fn ugx(amount: i64) -> String {
    let digits = amount.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("UGX {}{out}", if amount < 0 { "-" } else { "" })
}

/// Why this payee's payouts are paused right now, if they are.
pub async fn paused_reason(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
) -> Result<Option<String>> {
    let platform: Option<String> =
        sqlx::query_scalar("SELECT reason FROM payout_environment_pauses WHERE environment = $1")
            .bind(environment)
            .fetch_optional(&mut *conn)
            .await?;
    if platform.is_some() {
        return Ok(Some(
            "payouts are paused while Kivanta checks its records with MTN".into(),
        ));
    }
    let (staff, hold, flags): (Option<String>, bool, i64) = sqlx::query_as(
        "SELECT o.payouts_paused_reason, o.billing_hold_since IS NOT NULL,
                (SELECT COUNT(*) FROM risk_flags f
                  WHERE f.organization_id = o.id AND f.environment = $2
                    AND f.status IN ('open', 'confirmed'))
           FROM organizations o WHERE o.id = $1",
    )
    .bind(organization_id)
    .bind(environment)
    .fetch_one(&mut *conn)
    .await?;
    Ok(if let Some(reason) = staff {
        Some(format!("Kivanta has paused payouts: {reason}"))
    } else if hold && environment == Environment::Live {
        Some("payouts are paused while a Kivanta invoice is more than 14 days overdue".into())
    } else if flags > 0 {
        Some("payouts are paused while Kivanta reviews recent activity on this account".into())
    } else {
        None
    })
}

async fn available(
    conn: &mut PgConnection,
    organization_id: Uuid,
    project_id: Option<Uuid>,
    environment: Environment,
) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM ledger_entries
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2
            AND environment = $3 AND account = 'payee_available'",
    )
    .bind(organization_id)
    .bind(project_id)
    .bind(environment)
    .fetch_one(&mut *conn)
    .await?)
}

#[allow(clippy::too_many_arguments)]
async fn post(
    conn: &mut PgConnection,
    transfer: Uuid,
    environment: Environment,
    account: &str,
    organization_id: Uuid,
    project_id: Option<Uuid>,
    amount: i64,
    kind: &str,
    payout_id: Uuid,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO ledger_entries (id, transfer_id, environment, account, organization_id,
                project_id, amount_minor, kind, payout_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::now_v7())
    .bind(transfer)
    .bind(environment)
    .bind(account)
    .bind(organization_id)
    .bind(project_id)
    .bind(amount)
    .bind(kind)
    .bind(payout_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Moves `amount` between two of a payee's accounts as one balanced transfer.
#[allow(clippy::too_many_arguments)]
async fn shift(
    conn: &mut PgConnection,
    environment: Environment,
    organization_id: Uuid,
    project_id: Option<Uuid>,
    from: &str,
    to: &str,
    amount: i64,
    kind: &str,
    payout_id: Uuid,
) -> Result<()> {
    let transfer = Uuid::now_v7();
    post(
        conn,
        transfer,
        environment,
        from,
        organization_id,
        project_id,
        -amount,
        kind,
        payout_id,
    )
    .await?;
    post(
        conn,
        transfer,
        environment,
        to,
        organization_id,
        project_id,
        amount,
        kind,
        payout_id,
    )
    .await
}

/// Kivanta's fee on a payout, by the plan: the daily payout is free with
/// `free_daily_payout`; payouts on request need `payout_on_request` and the
/// first `free_payouts_on_request_per_day` (Kampala day) are free. Otherwise
/// the amount's band in `payout_fee_bands`.
async fn kivanta_fee(
    conn: &mut PgConnection,
    organization_id: Uuid,
    amount: i64,
    on_request: bool,
) -> Result<i64> {
    use crate::plan_limits::{self, Feature, Limit};
    let plan = plan_limits::effective(conn, organization_id).await?;
    if !on_request {
        return Ok(if plan.has(Feature::FreeDailyPayout) {
            0
        } else {
            plan_limits::payout_fee(amount)
        });
    }
    plan_limits::require_feature(conn, organization_id, Feature::PayoutOnRequest).await?;
    let free = plan
        .limit(Limit::FreePayoutsOnRequestPerDay)
        .unwrap_or(i64::MAX);
    let today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM payouts
          WHERE organization_id = $1 AND trigger = 'requested' AND status <> 'failed'
            AND (created_at AT TIME ZONE 'Africa/Kampala')::date = (now() AT TIME ZONE 'Africa/Kampala')::date",
    )
    .bind(organization_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(if today < free {
        0
    } else {
        plan_limits::payout_fee(amount)
    })
}

/// Creates a payout and reserves its money. `amount` is the whole available
/// balance when `None`.
async fn create(
    conn: &mut PgConnection,
    organization_id: Uuid,
    project_id: Option<Uuid>,
    environment: Environment,
    amount: Option<i64>,
    requested_by: Option<(Uuid, &RequestContext)>,
) -> Result<Uuid> {
    // One payee at a time: concurrent requests and the scheduler queue here.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "payout:{organization_id}:{project_id:?}:{environment}"
        ))
        .execute(&mut *conn)
        .await?;
    if let Some(reason) = paused_reason(conn, organization_id, environment).await? {
        return Err(Error::PreconditionFailed(reason));
    }
    let open: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payouts
                         WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2
                           AND environment = $3 AND status IN ('queued', 'submitted', 'review'))",
    )
    .bind(organization_id)
    .bind(project_id)
    .bind(environment)
    .fetch_one(&mut *conn)
    .await?;
    if open {
        return Err(Error::Conflict(
            "a payout is already on its way; wait for it to finish".into(),
        ));
    }
    let account: Option<(Uuid, String, String, ProviderId)> = sqlx::query_as(
        "SELECT id, msisdn, account_name, provider FROM payout_accounts
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2 AND status = 'active'",
    )
    .bind(organization_id)
    .bind(project_id)
    .fetch_optional(&mut *conn)
    .await?;
    let (account_id, msisdn, account_name, provider) = account.ok_or_else(|| {
        Error::PreconditionFailed("set a payout number before asking for a payout".into())
    })?;
    let balance = available(conn, organization_id, project_id, environment).await?;
    let amount = amount.unwrap_or(balance);
    let minimum = rules().minimum_payout_minor;
    if amount < minimum {
        return Err(Error::validation(
            "amount_minor",
            format!("must be at least {}", ugx(minimum)),
        ));
    }
    if amount > balance {
        return Err(Error::validation(
            "amount_minor",
            format!("is more than the available balance of {}", ugx(balance)),
        ));
    }
    let fee = transfer_fee(environment, provider, amount)?;
    let kivanta_fee = kivanta_fee(conn, organization_id, amount, requested_by.is_some()).await?;
    if fee + kivanta_fee >= amount {
        return Err(Error::validation(
            "amount_minor",
            "is too small to cover the payout fees",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO payouts (id, organization_id, project_id, environment, payout_account_id,
                msisdn, account_name, amount_minor, mtn_fee_minor, sent_minor, trigger, requested_by,
                provider, kivanta_fee_minor)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(id)
    .bind(organization_id)
    .bind(project_id)
    .bind(environment)
    .bind(account_id)
    .bind(&msisdn)
    .bind(&account_name)
    .bind(amount)
    .bind(fee)
    .bind(amount - fee - kivanta_fee)
    .bind(if requested_by.is_some() {
        PayoutTrigger::Requested
    } else {
        PayoutTrigger::Scheduled
    })
    .bind(requested_by.map(|(user, _)| user))
    .bind(provider)
    .bind(kivanta_fee)
    .execute(&mut *conn)
    .await?;
    shift(
        conn,
        environment,
        organization_id,
        project_id,
        "payee_available",
        "payee_in_payout",
        amount,
        "payout_reserved",
        id,
    )
    .await?;
    kivanta_audit::record(
        &mut *conn,
        &match requested_by {
            Some((user, ctx)) => AuditEvent::by_user(user, actions::PAYOUT_REQUESTED).context(ctx),
            None => AuditEvent::by_system(actions::PAYOUT_SCHEDULED),
        }
        .organization(organization_id)
        .target("payout", id)
        .metadata(json!({
            "project_id": project_id,
            "environment": environment,
            "amount_minor": amount,
            "mtn_fee_minor": fee,
            "kivanta_fee_minor": kivanta_fee,
            "provider": provider,
        })),
    )
    .await?;
    Ok(id)
}

async fn one(pool: &PgPool, id: Uuid) -> Result<Payout> {
    Ok(
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM payouts WHERE id = $1"))
            .bind(id)
            .fetch_one(pool)
            .await?,
    )
}

/// An owner asks for a payout now.
pub async fn request(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Option<Uuid>,
    input: RequestPayoutInput,
    ctx: &RequestContext,
) -> Result<Payout> {
    access.require(Permission::PayoutsManage)?;
    settlement::ensure_payee(pool, access, project_id).await?;
    let mut tx = pool.begin().await?;
    let id = create(
        &mut tx,
        access.organization_id,
        project_id,
        input.environment,
        input.amount_minor,
        Some((access.user_id, ctx)),
    )
    .await?;
    tx.commit().await?;
    one(pool, id).await
}

/// A payee's payouts, newest first, and whether payouts are paused.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PayoutsOverview {
    pub payouts: Vec<Payout>,
    /// Why payouts are paused, per environment; `null` when they are not.
    pub paused_live: Option<String>,
    pub paused_sandbox: Option<String>,
    /// When the next scheduled payout runs.
    pub next_scheduled_at: DateTime<Utc>,
}

/// The next daily payout time after `now`.
pub fn next_scheduled_at(now: DateTime<Utc>) -> DateTime<Utc> {
    // East Africa Time is UTC+3 all year.
    let hour = rules().scheduled_payout_hour_eat;
    let eat = now + Duration::hours(3);
    let today = eat
        .date_naive()
        .and_hms_opt(u32::try_from(hour).unwrap_or(9), 0, 0)
        .unwrap_or_default()
        .and_utc()
        - Duration::hours(3);
    if today > now {
        today
    } else {
        today + Duration::days(1)
    }
}

pub async fn list(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Option<Uuid>,
) -> Result<PayoutsOverview> {
    access.require(Permission::PayoutsRead)?;
    settlement::ensure_payee(pool, access, project_id).await?;
    let payouts = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM payouts
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2
          ORDER BY created_at DESC LIMIT 100"
    ))
    .bind(access.organization_id)
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    Ok(PayoutsOverview {
        payouts,
        paused_live: paused_reason(&mut conn, access.organization_id, Environment::Live).await?,
        paused_sandbox: paused_reason(&mut conn, access.organization_id, Environment::Sandbox)
            .await?,
        next_scheduled_at: next_scheduled_at(Utc::now()),
    })
}

// ---- Worker -------------------------------------------------------------------------

/// Worker job: once a day after `scheduled_payout_hour_eat`, queues a payout of
/// the whole available balance for every payee with a payout number, at least
/// the minimum available, and nothing paused or already on its way. Safe to
/// run often: a payee gets at most one scheduled payout per day.
pub async fn schedule_due(pool: &PgPool, now: DateTime<Utc>) -> Result<u64> {
    let eat = now + Duration::hours(3);
    if i64::from(chrono::Timelike::hour(&eat)) < rules().scheduled_payout_hour_eat {
        return Ok(0);
    }
    let day_start = eat
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default()
        .and_utc()
        - Duration::hours(3);
    let candidates: Vec<(Uuid, Option<Uuid>, Environment)> = sqlx::query_as(
        "SELECT l.organization_id, l.project_id, l.environment
           FROM ledger_entries l
           JOIN payout_accounts a ON a.organization_id = l.organization_id
                AND a.project_id IS NOT DISTINCT FROM l.project_id AND a.status = 'active'
          WHERE l.account = 'payee_available'
          GROUP BY l.organization_id, l.project_id, l.environment
         HAVING SUM(l.amount_minor) >= $1
            AND NOT EXISTS (SELECT 1 FROM payouts p
                             WHERE p.organization_id = l.organization_id
                               AND p.project_id IS NOT DISTINCT FROM l.project_id
                               AND p.environment = l.environment
                               AND (p.status IN ('queued', 'submitted', 'review')
                                    OR (p.trigger = 'scheduled' AND p.created_at >= $2)))",
    )
    .bind(rules().minimum_payout_minor)
    .bind(day_start)
    .fetch_all(pool)
    .await?;
    let mut queued = 0;
    for (organization_id, project_id, environment) in candidates {
        let mut tx = pool.begin().await?;
        match create(
            &mut tx,
            organization_id,
            project_id,
            environment,
            None,
            None,
        )
        .await
        {
            Ok(_) => {
                tx.commit().await?;
                queued += 1;
            }
            // Paused, fees not set up for live, or raced with an owner's request:
            // skipped today, tried again tomorrow.
            Err(Error::PreconditionFailed(_) | Error::Conflict(_) | Error::Validation(_)) => {}
            Err(err) => return Err(err),
        }
    }
    Ok(queued)
}

type Work = (
    Uuid,
    Uuid,
    Option<Uuid>,
    Environment,
    PayoutStatus,
    i32,
    String,
    i64,
    ProviderId,
);

/// The payout adapter for an environment and network, if configured.
pub trait PayoutAdapters: Fn(Environment, ProviderId) -> Option<Arc<dyn PayoutProvider>> {}
impl<F: Fn(Environment, ProviderId) -> Option<Arc<dyn PayoutProvider>>> PayoutAdapters for F {}

/// Finishes a payout: moves its money on and records why. Idempotent.
async fn finish(
    pool: &PgPool,
    id: Uuid,
    status: PayoutStatus,
    provider_reference: Option<&str>,
    reason: Option<&str>,
    by: Option<(Uuid, &RequestContext)>,
) -> Result<bool> {
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, Option<Uuid>, Environment, i64, i64)> = sqlx::query_as(
        "UPDATE payouts SET status = $2, provider_reference = COALESCE($3, provider_reference),
                failure_reason = $4, completed_at = CASE WHEN $2 = 'review' THEN NULL ELSE now() END
          WHERE id = $1 AND status IN ('queued', 'submitted', 'review') AND status <> $2
          RETURNING organization_id, project_id, environment, amount_minor, kivanta_fee_minor",
    )
    .bind(id)
    .bind(status)
    .bind(provider_reference)
    .bind(reason)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((organization_id, project_id, environment, amount, kivanta_fee)) = row else {
        return Ok(false);
    };
    // Paid: Kivanta's fee is earned. Refused: everything goes back.
    let (amount, kivanta_fee) = if status == PayoutStatus::Succeeded {
        (amount - kivanta_fee, kivanta_fee)
    } else {
        (amount, 0)
    };
    if kivanta_fee > 0 {
        let transfer = Uuid::now_v7();
        post(
            &mut tx,
            transfer,
            environment,
            "payee_in_payout",
            organization_id,
            project_id,
            -kivanta_fee,
            "payout_fee",
            id,
        )
        .await?;
        sqlx::query(
            "INSERT INTO ledger_entries (id, transfer_id, environment, account, amount_minor, kind, payout_id)
             VALUES ($1, $2, $3, 'kivanta_fees', $4, 'payout_fee', $5)",
        )
        .bind(Uuid::now_v7())
        .bind(transfer)
        .bind(environment)
        .bind(kivanta_fee)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    let (to, kind, action) = match status {
        PayoutStatus::Succeeded => ("payee_paid_out", "payout_paid", actions::PAYOUT_SUCCEEDED),
        PayoutStatus::Failed => ("payee_available", "payout_returned", actions::PAYOUT_FAILED),
        _ => ("", "", actions::PAYOUT_NEEDS_REVIEW),
    };
    if !to.is_empty() {
        shift(
            &mut tx,
            environment,
            organization_id,
            project_id,
            "payee_in_payout",
            to,
            amount,
            kind,
            id,
        )
        .await?;
    }
    kivanta_audit::record(
        &mut *tx,
        &match by {
            Some((staff, ctx)) => AuditEvent::by_user(staff, action).context(ctx),
            None => AuditEvent::by_system(action),
        }
        .organization(organization_id)
        .target("payout", id)
        .metadata(json!({ "reason": reason, "provider_reference": provider_reference })),
    )
    .await?;
    if status == PayoutStatus::Review {
        crate::alerts::raise(
            &mut tx,
            "payout",
            id,
            Some(organization_id),
            &crate::alerts::Alert {
                kind: "payout_review".into(),
                environment,
                title: "A payout needs review".into(),
                detail: format!(
                    "Payout {id} of UGX {amount} could not be confirmed with the network after every retry{}. The money stays on its way until staff settle it.",
                    reason.map(|r| format!(" ({r})")).unwrap_or_default()
                ),
                path: "/admin/payouts".into(),
            },
        )
        .await?;
    }
    if matches!(status, PayoutStatus::Succeeded | PayoutStatus::Failed) {
        kivanta_outbox::enqueue(
            &mut *tx,
            NewEvent {
                topic: topics::PAYOUT_FINISHED,
                aggregate_type: "payout",
                aggregate_id: id,
                organization_id: Some(organization_id),
                payload: json!({ "payout_id": id }),
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(true)
}

async fn send(
    adapter: &dyn PayoutProvider,
    id: Uuid,
    msisdn: &str,
    sent: i64,
) -> Result<Option<String>> {
    // The same reference on retries: neither network pays it twice.
    let payee = Msisdn::parse_ug(msisdn).map_err(Error::internal)?;
    let request = TransferRequest {
        reference: id.to_string(),
        amount: Money::new(sent, Currency::Ugx),
        payee,
        note: "Kivanta payout".into(),
    };
    match adapter.transfer(&request).await {
        Ok(_) => Ok(None),
        // MTN refused it outright: nothing was sent.
        Err(ProviderError::Rejected { code, .. }) => Ok(Some(code)),
        // Unknown whether MTN has it: the status check decides.
        Err(err) => {
            tracing::warn!(payout_id = %id, error = %err, "payout transfer not confirmed; will check its status");
            Ok(None)
        }
    }
}

/// What one [`process`] run did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ProcessSummary {
    pub sent: u64,
    pub succeeded: u64,
    pub failed: u64,
    pub review: u64,
}

/// Worker job: sends queued payouts and follows submitted ones until MTN gives
/// a final answer. `adapter` returns the payout adapter for an environment
/// and network.
pub async fn process(pool: &PgPool, adapter: impl PayoutAdapters) -> Result<ProcessSummary> {
    let mut summary = ProcessSummary::default();
    let due: Vec<Work> = sqlx::query_as(
        "SELECT id, organization_id, project_id, environment, status, attempts, msisdn, sent_minor,
                provider
           FROM payouts
          WHERE status IN ('queued', 'submitted') AND next_attempt_at <= now()
          ORDER BY next_attempt_at LIMIT 50",
    )
    .fetch_all(pool)
    .await?;
    for (id, organization_id, _project, environment, status, attempts, msisdn, sent, provider) in
        due
    {
        let Some(adapter) = adapter(environment, provider) else {
            continue;
        };
        // Claim it: only one worker handles a payout at a time. The new
        // attempt time is the claim; it is committed before MTN is called.
        let wait = if status == PayoutStatus::Queued {
            20
        } else {
            60 * i64::from(attempts.max(1))
        };
        let claimed = sqlx::query(
            "UPDATE payouts SET next_attempt_at = now() + make_interval(secs => $3)
              WHERE id = $1 AND status = $2 AND next_attempt_at <= now()",
        )
        .bind(id)
        .bind(status)
        .bind(wait as f64)
        .execute(pool)
        .await?
        .rows_affected();
        if claimed == 0 {
            continue;
        }
        if status == PayoutStatus::Queued {
            let mut conn = pool.acquire().await?;
            if paused_reason(&mut conn, organization_id, environment)
                .await?
                .is_some()
            {
                // Stays queued; checked again in ten minutes.
                sqlx::query("UPDATE payouts SET next_attempt_at = now() + interval '10 minutes' WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;
                continue;
            }
            drop(conn);
            sqlx::query(
                "UPDATE payouts SET status = 'submitted', attempts = attempts + 1,
                        submitted_at = now() WHERE id = $1 AND status = 'queued'",
            )
            .bind(id)
            .execute(pool)
            .await?;
            match send(adapter.as_ref(), id, &msisdn, sent).await? {
                Some(code) => {
                    finish(pool, id, PayoutStatus::Failed, None, Some(&code), None).await?;
                    summary.failed += 1;
                }
                None => summary.sent += 1,
            }
            continue;
        }
        let outcome = match adapter.transfer_status(&id.to_string()).await {
            Ok(outcome) => outcome,
            Err(err) => {
                tracing::warn!(payout_id = %id, error = %err, "payout status check failed; will retry");
                continue;
            }
        };
        match outcome {
            ProviderOutcome::Successful { provider_reference } => {
                finish(
                    pool,
                    id,
                    PayoutStatus::Succeeded,
                    Some(&provider_reference),
                    None,
                    None,
                )
                .await?;
                summary.succeeded += 1;
            }
            ProviderOutcome::Failed { reason } => {
                finish(pool, id, PayoutStatus::Failed, None, Some(&reason), None).await?;
                summary.failed += 1;
            }
            ProviderOutcome::Pending => {}
            // MTN has no record: send again with the same reference, which
            // MTN refuses if it did receive the first one.
            ProviderOutcome::Unknown if attempts < MAX_ATTEMPTS => {
                sqlx::query("UPDATE payouts SET attempts = attempts + 1 WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;
                if let Some(code) = send(adapter.as_ref(), id, &msisdn, sent).await? {
                    finish(pool, id, PayoutStatus::Failed, None, Some(&code), None).await?;
                    summary.failed += 1;
                }
            }
            ProviderOutcome::Unknown => {
                finish(
                    pool,
                    id,
                    PayoutStatus::Review,
                    None,
                    Some("MTN has no record of the transfer after several tries"),
                    None,
                )
                .await?;
                summary.review += 1;
            }
        }
    }
    Ok(summary)
}

// ---- Emails -------------------------------------------------------------------------

/// Everything the "payout paid / not paid" email needs.
#[derive(Debug, Clone)]
pub struct FinishedEmail {
    pub organization_name: String,
    pub organization_kind: String,
    pub project_name: Option<String>,
    pub environment: Environment,
    pub status: PayoutStatus,
    pub number: String,
    pub account_name: String,
    pub amount_minor: i64,
    pub mtn_fee_minor: i64,
    pub sent_minor: i64,
    pub provider_reference: Option<String>,
    /// "MTN" or "Airtel".
    pub network: &'static str,
    /// Active owners: `(email, full name)`.
    pub recipients: Vec<(String, String)>,
}

use kivanta_identity::notification_prefs::{NotificationCategory, email_allowed_sql};

pub async fn finished_email(pool: &PgPool, id: Uuid) -> Result<Option<FinishedEmail>> {
    type Row = (
        Uuid,
        String,
        String,
        Option<String>,
        Environment,
        PayoutStatus,
        String,
        String,
        i64,
        i64,
        i64,
        Option<String>,
        ProviderId,
    );
    let row: Option<Row> = sqlx::query_as(
        "SELECT o.id, o.name, o.kind, pr.name, p.environment, p.status,
                '256*******' || right(p.msisdn, 3), p.account_name,
                p.amount_minor, p.mtn_fee_minor, p.sent_minor, p.provider_reference, p.provider
           FROM payouts p JOIN organizations o ON o.id = p.organization_id
           LEFT JOIN projects pr ON pr.id = p.project_id
          WHERE p.id = $1 AND p.status IN ('succeeded', 'failed')",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((
        org_id,
        organization_name,
        organization_kind,
        project_name,
        environment,
        status,
        number,
        account_name,
        amount_minor,
        mtn_fee_minor,
        sent_minor,
        provider_reference,
        provider,
    )) = row
    else {
        return Ok(None);
    };
    let recipients = sqlx::query_as(&format!(
        "SELECT u.email, u.full_name FROM organization_members m
           JOIN users u ON u.id = m.user_id JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 AND m.status = 'active' AND r.key = 'org_owner'
            AND {}",
        email_allowed_sql("u.id", NotificationCategory::PayoutResults)
    ))
    .bind(org_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(FinishedEmail {
        organization_name,
        organization_kind,
        project_name,
        environment,
        status,
        number,
        account_name,
        amount_minor,
        mtn_fee_minor,
        sent_minor,
        provider_reference,
        network: network_name(provider),
        recipients,
    }))
}

// ---- Control ------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct PauseInput {
    /// Shown to the organisation's owners.
    pub reason: String,
}

/// Staff pause an organisation's payouts. Payouts already sent to MTN finish.
pub async fn pause(
    pool: &PgPool,
    staff_id: Uuid,
    organization_id: Uuid,
    input: PauseInput,
    ctx: &RequestContext,
) -> Result<()> {
    let reason = input.reason.trim();
    if reason.is_empty() || reason.chars().count() > 300 {
        return Err(Error::validation("reason", "must be 1 to 300 characters"));
    }
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE organizations SET payouts_paused_at = now(), payouts_paused_reason = $2,
                payouts_paused_by = $3 WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(organization_id)
    .bind(reason)
    .bind(staff_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(Error::NotFound("organization"));
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::PAYOUTS_PAUSED)
            .organization(organization_id)
            .target("organization", organization_id)
            .context(ctx)
            .metadata(json!({ "reason": reason })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn resume(
    pool: &PgPool,
    staff_id: Uuid,
    organization_id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE organizations SET payouts_paused_at = NULL, payouts_paused_reason = NULL,
                payouts_paused_by = NULL WHERE id = $1 AND payouts_paused_at IS NOT NULL",
    )
    .bind(organization_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(Error::Conflict("payouts are not paused".into()));
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::PAYOUTS_RESUMED)
            .organization(organization_id)
            .target("organization", organization_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn sandbox_is_free_and_live_needs_fees() {
        assert_eq!(mtn_fee(Environment::Sandbox, 50_000).expect("fee"), 0);
        if rules().mtn_payout_fee_tiers_live.is_none() {
            assert!(mtn_fee(Environment::Live, 50_000).is_err());
        }
    }

    #[test]
    fn schedule_is_daily_in_east_africa_time() {
        let hour = rules().scheduled_payout_hour_eat;
        // 05:00 UTC = 08:00 EAT.
        let before = Utc
            .with_ymd_and_hms(2026, 12, 18, 5, 0, 0)
            .single()
            .expect("valid");
        let next = next_scheduled_at(before);
        assert_eq!(
            next,
            Utc.with_ymd_and_hms(2026, 12, 18, 0, 0, 0)
                .single()
                .expect("valid")
                + Duration::hours(hour - 3)
        );
        assert_eq!(next_scheduled_at(next), next + Duration::days(1));
    }
}

// ---- Control: all payouts ------------------------------------------------------------

/// Money Kivanta holds for payees in one environment, across all payees.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PlatformBalance {
    pub environment: Environment,
    pub held_minor: i64,
    pub available_minor: i64,
    pub in_payout_minor: i64,
    pub paid_out_minor: i64,
    /// Kivanta's fees earned.
    pub fees_minor: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ControlPayout {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub organization_name: String,
    pub project_id: Option<Uuid>,
    pub project_name: Option<String>,
    pub environment: Environment,
    pub number: String,
    pub account_name: String,
    pub provider: ProviderId,
    pub amount_minor: i64,
    pub mtn_fee_minor: i64,
    pub sent_minor: i64,
    pub trigger: PayoutTrigger,
    pub status: PayoutStatus,
    pub attempts: i32,
    pub provider_reference: Option<String>,
    pub failure_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PausedOrganization {
    pub organization_id: Uuid,
    pub organization_name: String,
    pub reason: String,
    pub paused_at: DateTime<Utc>,
    pub paused_by_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ControlPayoutsOverview {
    pub balances: Vec<PlatformBalance>,
    /// Payouts MTN has no record of, waiting for staff.
    pub review: Vec<ControlPayout>,
    pub payouts: Vec<ControlPayout>,
    pub paused: Vec<PausedOrganization>,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct ControlPayoutFilter {
    pub status: Option<PayoutStatus>,
    pub environment: Option<Environment>,
    pub organization_id: Option<Uuid>,
}

const CONTROL_COLUMNS: &str = "p.id, p.organization_id, o.name AS organization_name, p.project_id,
    pr.name AS project_name, p.environment, '256*******' || right(p.msisdn, 3) AS number,
    p.account_name, p.provider, p.amount_minor, p.mtn_fee_minor, p.sent_minor, p.trigger, p.status, p.attempts,
    p.provider_reference, p.failure_reason, p.created_at, p.completed_at
    FROM payouts p JOIN organizations o ON o.id = p.organization_id
    LEFT JOIN projects pr ON pr.id = p.project_id";

pub async fn control_overview(
    pool: &PgPool,
    filter: &ControlPayoutFilter,
) -> Result<ControlPayoutsOverview> {
    let sums: Vec<(Environment, String, i64)> = sqlx::query_as(
        "SELECT environment, account, SUM(amount_minor)::bigint FROM ledger_entries
          GROUP BY environment, account",
    )
    .fetch_all(pool)
    .await?;
    let balances = [Environment::Live, Environment::Sandbox]
        .into_iter()
        .map(|environment| {
            let get = |account: &str| {
                sums.iter()
                    .find(|(e, a, _)| *e == environment && a == account)
                    .map_or(0, |(_, _, v)| *v)
            };
            PlatformBalance {
                environment,
                held_minor: get("payee_pending"),
                available_minor: get("payee_available"),
                in_payout_minor: get("payee_in_payout"),
                paid_out_minor: get("payee_paid_out"),
                fees_minor: get("kivanta_fees"),
            }
        })
        .collect();
    let review = sqlx::query_as(&format!(
        "SELECT {CONTROL_COLUMNS} WHERE p.status = 'review' ORDER BY p.created_at"
    ))
    .fetch_all(pool)
    .await?;
    let payouts = sqlx::query_as(&format!(
        "SELECT {CONTROL_COLUMNS}
          WHERE ($1::text IS NULL OR p.status = $1) AND ($2::text IS NULL OR p.environment = $2)
            AND ($3::uuid IS NULL OR p.organization_id = $3)
          ORDER BY p.created_at DESC LIMIT 200"
    ))
    .bind(filter.status)
    .bind(filter.environment)
    .bind(filter.organization_id)
    .fetch_all(pool)
    .await?;
    let paused = sqlx::query_as(
        "SELECT o.id AS organization_id, o.name AS organization_name,
                o.payouts_paused_reason AS reason, o.payouts_paused_at AS paused_at,
                u.full_name AS paused_by_name
           FROM organizations o LEFT JOIN users u ON u.id = o.payouts_paused_by
          WHERE o.payouts_paused_at IS NOT NULL AND ($1::uuid IS NULL OR o.id = $1)
          ORDER BY o.payouts_paused_at DESC",
    )
    .bind(filter.organization_id)
    .fetch_all(pool)
    .await?;
    Ok(ControlPayoutsOverview {
        balances,
        review,
        payouts,
        paused,
    })
}

async fn review_environment(pool: &PgPool, id: Uuid) -> Result<(Environment, ProviderId)> {
    let row: Option<(Environment, PayoutStatus, ProviderId)> =
        sqlx::query_as("SELECT environment, status, provider FROM payouts WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    match row {
        None => Err(Error::NotFound("payout")),
        Some((e, PayoutStatus::Review, p)) => Ok((e, p)),
        Some(_) => Err(Error::Conflict(
            "only payouts under review can be handled here".into(),
        )),
    }
}

/// Staff ask MTN again about a payout under review. Returns its status after.
pub async fn control_recheck(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    adapter: impl PayoutAdapters,
    ctx: &RequestContext,
) -> Result<PayoutStatus> {
    let (environment, provider) = review_environment(pool, id).await?;
    let network = network_name(provider);
    let adapter = adapter(environment, provider).ok_or_else(|| {
        Error::PreconditionFailed(format!(
            "{network} payouts are not set up for this environment"
        ))
    })?;
    let outcome = adapter
        .transfer_status(&id.to_string())
        .await
        .map_err(|e| Error::PreconditionFailed(format!("{network} could not be reached: {e}")))?;
    let by = Some((staff_id, ctx));
    Ok(match outcome {
        ProviderOutcome::Successful { provider_reference } => {
            finish(
                pool,
                id,
                PayoutStatus::Succeeded,
                Some(&provider_reference),
                None,
                by,
            )
            .await?;
            PayoutStatus::Succeeded
        }
        ProviderOutcome::Failed { reason } => {
            finish(pool, id, PayoutStatus::Failed, None, Some(&reason), by).await?;
            PayoutStatus::Failed
        }
        ProviderOutcome::Pending | ProviderOutcome::Unknown => PayoutStatus::Review,
    })
}

text_enum! {
    pub enum ReviewDecision {
        Paid => "paid",
        Failed => "failed",
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ResolvePayoutInput {
    /// `paid`: MTN's own records show the money arrived. `failed`: they show
    /// nothing was sent, and the money goes back to the payee's balance.
    pub decision: ReviewDecision,
    /// Required when paid: MTN's transaction id from MTN's portal or statement.
    pub provider_reference: Option<String>,
    /// What was checked; kept in the audit log.
    pub note: String,
}

/// Staff settle a payout under review after checking MTN's own records.
pub async fn control_resolve(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    input: ResolvePayoutInput,
    ctx: &RequestContext,
) -> Result<()> {
    let note = input.note.trim();
    if note.is_empty() || note.chars().count() > 500 {
        return Err(Error::validation("note", "must be 1 to 500 characters"));
    }
    let reference = input
        .provider_reference
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty());
    let (status, reference, reason) = match input.decision {
        ReviewDecision::Paid => {
            let r = reference.ok_or_else(|| {
                Error::validation("provider_reference", "is required to mark a payout paid")
            })?;
            if r.chars().count() > 100 {
                return Err(Error::validation("provider_reference", "is too long"));
            }
            (
                PayoutStatus::Succeeded,
                Some(r),
                format!("Marked paid by staff: {note}"),
            )
        }
        ReviewDecision::Failed => (
            PayoutStatus::Failed,
            None,
            format!("Marked not sent by staff: {note}"),
        ),
    };
    review_environment(pool, id).await?;
    if !finish(
        pool,
        id,
        status,
        reference,
        Some(&reason),
        Some((staff_id, ctx)),
    )
    .await?
    {
        return Err(Error::Conflict(
            "the payout changed; reload and try again".into(),
        ));
    }
    Ok(())
}
