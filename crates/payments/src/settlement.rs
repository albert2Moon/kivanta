//! Settlement: what Kivanta owes each payee, kept in a double-entry ledger.
//!
//! Kivanta collects into its own MTN account and pays each payee out later
//! (decided 2026-12-21). A payee is a business organisation (dashboard and
//! payment-link payments) or a developer project (API payments).
//!
//! When the provider confirms a payment, [`record_collection`] runs in the
//! same transaction and posts one balanced transfer:
//!
//! | account          | amount            |
//! |------------------|-------------------|
//! | `mtn_collection` | −gross            |
//! | `payee_pending`  | +(gross − fee)    |
//! | `kivanta_fees`   | +fee              |
//!
//! After the holding period, [`release_due`] moves the net from `payee_pending`
//! to `payee_available`. Payouts ([`crate::payouts`]) move it through `payee_in_payout` to `payee_paid_out`.
//! Entries are never changed or deleted; the database refuses it and checks
//! that every transfer sums to zero. Settings come from `config/settlement.json`.

use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::{Error, Result};
use kivanta_organizations::OrganizationKind;
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::engine::{PaymentRow, PaymentSource};

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SettlementRules {
    /// Fee for payments created before plan fees, in basis points. Newer
    /// payments carry their plan's fee from creation.
    pub fee_basis_points: i64,
    /// Default holding period.
    pub hold_hours_new: i64,
    /// Earned holding period (see [`hold_hours`]).
    pub hold_hours_established: i64,
    /// Days since the organisation's first successful live payment.
    pub established_after_days: i64,
    /// Settled live volume needed, UGX.
    pub established_min_volume_minor: i64,
    /// Smallest payout, UGX.
    pub minimum_payout_minor: i64,
    /// How long a new payout number waits before it is used.
    pub payout_account_change_delay_hours: i64,
    /// Hour of the day (East Africa Time) when scheduled payouts are queued.
    pub scheduled_payout_hour_eat: i64,
    /// MTN's live payout fees by amount, from Kivanta's agreement with MTN.
    /// `null` until known: live payouts are refused, never guessed.
    pub mtn_payout_fee_tiers_live: Option<Vec<crate::payouts::FeeTier>>,
    /// Airtel's live transfer fees by amount, from Kivanta's agreement with
    /// Airtel. `null` until known: live Airtel payouts are refused.
    /// Refunds above this (UGX) wait for a second owner or admin to approve.
    pub refund_approval_threshold_minor: i64,
    #[serde(default)]
    pub airtel_payout_fee_tiers_live: Option<Vec<crate::payouts::FeeTier>>,
}

pub fn rules() -> &'static SettlementRules {
    static RULES: OnceLock<SettlementRules> = OnceLock::new();
    RULES.get_or_init(|| {
        let rules: SettlementRules =
            serde_json::from_str(include_str!("../../../config/settlement.json"))
                .unwrap_or_else(|e| panic!("config/settlement.json is invalid: {e}"));
        assert!(
            (0..=10_000).contains(&rules.fee_basis_points)
                && rules.hold_hours_new > 0
                && rules.hold_hours_established > 0
                && rules.minimum_payout_minor > 0
                && rules.refund_approval_threshold_minor > 0
                && (0..24).contains(&rules.scheduled_payout_hour_eat),
            "config/settlement.json has out-of-range values"
        );
        rules
    })
}

/// Kivanta's fee on `gross`, rounded half up to the nearest shilling.
pub fn fee(gross: i64, basis_points: i64) -> i64 {
    (gross * basis_points + 5_000) / 10_000
}

/// The payee of a payment, or `None` when it is not a customer payment
/// (credit bundles and Kivanta invoices are Kivanta's own revenue).
fn payee(payment: &PaymentRow) -> Option<(Uuid, Option<Uuid>)> {
    match payment.source {
        PaymentSource::Api => Some((payment.organization_id, payment.project_id)),
        PaymentSource::Dashboard | PaymentSource::PaymentLink => {
            Some((payment.organization_id, None))
        }
        PaymentSource::Bundle | PaymentSource::Billing => None,
    }
}

/// Why an organisation's holding period is what it is.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct HoldStatus {
    pub hold_hours: i64,
    /// Set by staff (fixed until they clear it).
    pub fixed_by_staff: bool,
    pub note: Option<String>,
    /// Days since the first successful live payment, if any.
    pub days_live: Option<i64>,
    pub settled_live_minor: i64,
    pub open_risk_flags: i64,
}

/// The holding period for an organisation's next collections: fixed by staff,
/// or 24 hours once it has `established_after_days` since its first live
/// payment, `established_min_volume_minor` settled live and no open risk flag;
/// otherwise 48. A risk flag opening drops it back at once. Not a plan feature.
pub async fn hold_status(conn: &mut PgConnection, organization_id: Uuid) -> Result<HoldStatus> {
    let rules = rules();
    let fixed: Option<(i32, String)> = sqlx::query_as(
        "SELECT hold_hours, note FROM organization_hold_settings WHERE organization_id = $1",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    let (days_live, settled, flags): (Option<i64>, i64, i64) = sqlx::query_as(
        "SELECT (SELECT EXTRACT(DAY FROM now() - MIN(completed_at))::bigint FROM payments
                  WHERE organization_id = $1 AND environment = 'live' AND status = 'succeeded'),
                (SELECT COALESCE(SUM(gross_minor), 0)::bigint FROM settlement_items
                  WHERE organization_id = $1 AND environment = 'live'),
                (SELECT COUNT(*) FROM risk_flags WHERE organization_id = $1 AND status = 'open')",
    )
    .bind(organization_id)
    .fetch_one(&mut *conn)
    .await?;
    let earned = days_live.is_some_and(|d| d >= rules.established_after_days)
        && settled >= rules.established_min_volume_minor
        && flags == 0;
    Ok(HoldStatus {
        hold_hours: match &fixed {
            Some((h, _)) => i64::from(*h),
            None if earned => rules.hold_hours_established,
            None => rules.hold_hours_new,
        },
        fixed_by_staff: fixed.is_some(),
        note: fixed.map(|(_, n)| n),
        days_live,
        settled_live_minor: settled,
        open_risk_flags: flags,
    })
}

pub async fn hold_hours(conn: &mut PgConnection, organization_id: Uuid) -> Result<i64> {
    Ok(hold_status(conn, organization_id).await?.hold_hours)
}

/// Posts a confirmed customer payment to the ledger. Runs inside the
/// transaction that marks the payment succeeded; does nothing twice.
pub(crate) async fn record_collection(conn: &mut PgConnection, payment: &PaymentRow) -> Result<()> {
    let Some((organization_id, project_id)) = payee(payment) else {
        return Ok(());
    };
    let rules = rules();
    let hold_hours = hold_hours(conn, organization_id).await?;
    let gross = payment.amount();
    let basis_points = payment
        .fee_basis_points
        .map_or(rules.fee_basis_points, i64::from);
    let fee_minor = fee(gross, basis_points);
    let net = gross - fee_minor;
    let inserted = sqlx::query(
        "INSERT INTO settlement_items (payment_id, organization_id, project_id, environment,
                gross_minor, fee_minor, net_minor, fee_basis_points, hold_hours, available_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now() + make_interval(hours => $9))
         ON CONFLICT (payment_id) DO NOTHING",
    )
    .bind(payment.id)
    .bind(organization_id)
    .bind(project_id)
    .bind(payment.environment)
    .bind(gross)
    .bind(fee_minor)
    .bind(net)
    .bind(i32::try_from(basis_points).unwrap_or(0))
    .bind(i32::try_from(hold_hours).unwrap_or(48))
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Ok(());
    }
    let transfer = Uuid::now_v7();
    let legs = [
        ("mtn_collection", None, -gross),
        ("payee_pending", Some(organization_id), net),
        ("kivanta_fees", None, fee_minor),
    ];
    for (account, owner, amount) in legs {
        if amount == 0 {
            continue;
        }
        post(
            conn,
            transfer,
            payment.environment,
            account,
            owner,
            project_id.filter(|_| owner.is_some()),
            amount,
            "collection",
            payment.id,
        )
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn post(
    conn: &mut PgConnection,
    transfer: Uuid,
    environment: Environment,
    account: &str,
    organization_id: Option<Uuid>,
    project_id: Option<Uuid>,
    amount: i64,
    kind: &str,
    payment_id: Uuid,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO ledger_entries (id, transfer_id, environment, account, organization_id,
                project_id, amount_minor, kind, payment_id)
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
    .bind(payment_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Worker job: makes held money available once its holding period is over.
/// Safe to run often and on several workers. Returns how many were released.
pub async fn release_due(pool: &PgPool) -> Result<u64> {
    let mut tx = pool.begin().await?;
    let due: Vec<(Uuid, Uuid, Option<Uuid>, Environment, i64)> = sqlx::query_as(
        "SELECT payment_id, organization_id, project_id, environment, net_minor - refunded_minor
           FROM settlement_items
          WHERE released_at IS NULL AND available_at <= now()
          ORDER BY available_at LIMIT 500
          FOR UPDATE SKIP LOCKED",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (payment_id, organization_id, project_id, environment, net) in &due {
        sqlx::query("UPDATE settlement_items SET released_at = now() WHERE payment_id = $1")
            .bind(payment_id)
            .execute(&mut *tx)
            .await?;
        if *net == 0 {
            continue;
        }
        let transfer = Uuid::now_v7();
        for (account, amount) in [("payee_pending", -net), ("payee_available", *net)] {
            post(
                &mut tx,
                transfer,
                *environment,
                account,
                Some(*organization_id),
                *project_id,
                amount,
                "release",
                *payment_id,
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(u64::try_from(due.len()).unwrap_or(0))
}

// ---- Reading balances ---------------------------------------------------------------

/// What a payee is owed in one environment, UGX.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Balance {
    pub environment: Environment,
    /// Collected and still in its holding period.
    pub pending_minor: i64,
    /// Past its holding period, waiting to be paid out.
    pub available_minor: i64,
    /// On its way to the payout number.
    pub in_payout_minor: i64,
    pub paid_out_minor: i64,
    /// Kivanta's fees on all collections so far.
    pub fees_minor: i64,
    /// When the next held amount becomes available.
    pub next_available_at: Option<DateTime<Utc>>,
}

/// One collected payment and its settlement.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SettlementItem {
    pub payment_id: Uuid,
    pub environment: Environment,
    pub gross_minor: i64,
    pub fee_minor: i64,
    pub net_minor: i64,
    pub fee_basis_points: i32,
    pub hold_hours: i32,
    pub available_at: DateTime<Utc>,
    pub released_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub description: String,
    pub provider_reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SettlementOverview {
    /// `null` for a business; the project for a developer.
    pub project_id: Option<Uuid>,
    pub balances: Vec<Balance>,
    pub items: Vec<SettlementItem>,
    pub rules: SettlementRules,
}

/// Checks the caller may see this payee: a business without a project, or a
/// developer organisation's own project.
pub(crate) async fn ensure_payee(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Option<Uuid>,
) -> Result<()> {
    let kind: OrganizationKind =
        sqlx::query_scalar("SELECT kind FROM organizations WHERE id = $1 AND deleted_at IS NULL")
            .bind(access.organization_id)
            .fetch_optional(pool)
            .await?
            .ok_or(Error::NotFound("organization"))?;
    match (kind, project_id) {
        (OrganizationKind::Business, None) => Ok(()),
        (OrganizationKind::Developer, Some(project)) => {
            crate::engine::ensure_project(pool, access, project).await
        }
        (OrganizationKind::Business, Some(_)) => Err(Error::validation(
            "project_id",
            "a business is paid out as one account; leave project_id out",
        )),
        (OrganizationKind::Developer, None) => Err(Error::validation(
            "project_id",
            "developers are paid out per project; choose a project",
        )),
    }
}

pub async fn overview(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Option<Uuid>,
) -> Result<SettlementOverview> {
    access.require(Permission::PayoutsRead)?;
    ensure_payee(pool, access, project_id).await?;
    let sums: Vec<(Environment, String, i64)> = sqlx::query_as(
        "SELECT environment, account, SUM(amount_minor)::bigint FROM ledger_entries
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2
          GROUP BY environment, account",
    )
    .bind(access.organization_id)
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    let extra: Vec<(Environment, i64, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT environment, SUM(fee_minor)::bigint,
                MIN(available_at) FILTER (WHERE released_at IS NULL)
           FROM settlement_items
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2
          GROUP BY environment",
    )
    .bind(access.organization_id)
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    let balances = [Environment::Live, Environment::Sandbox]
        .into_iter()
        .map(|environment| {
            let sum = |account: &str| {
                sums.iter()
                    .filter(|(e, a, _)| *e == environment && a == account)
                    .map(|(_, _, v)| *v)
                    .sum()
            };
            let (fees_minor, next_available_at) = extra
                .iter()
                .find(|(e, _, _)| *e == environment)
                .map(|(_, f, n)| (*f, *n))
                .unwrap_or_default();
            Balance {
                environment,
                pending_minor: sum("payee_pending"),
                available_minor: sum("payee_available"),
                in_payout_minor: sum("payee_in_payout"),
                paid_out_minor: sum("payee_paid_out"),
                fees_minor,
                next_available_at,
            }
        })
        .collect();
    let items = sqlx::query_as(
        "SELECT s.payment_id, s.environment, s.gross_minor, s.fee_minor, s.net_minor,
                s.fee_basis_points, s.hold_hours, s.available_at, s.released_at, s.created_at,
                p.description, p.provider_reference
           FROM settlement_items s JOIN payments p ON p.id = s.payment_id
          WHERE s.organization_id = $1 AND s.project_id IS NOT DISTINCT FROM $2
          ORDER BY s.created_at DESC LIMIT 200",
    )
    .bind(access.organization_id)
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    Ok(SettlementOverview {
        project_id,
        balances,
        items,
        rules: rules().clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fees_round_half_up() {
        assert_eq!(fee(10_000, 100), 100);
        assert_eq!(fee(5_050, 100), 51);
        assert_eq!(fee(5_049, 100), 50);
        assert_eq!(fee(1, 100), 0);
        assert_eq!(fee(10_000, 50), 50);
        assert_eq!(fee(10_000, 0), 0);
        assert!(rules().fee_basis_points <= 100);
    }
}
