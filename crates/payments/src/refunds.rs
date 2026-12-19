//! Payments that reach an invoice after it was voided.
//!
//! The customer's payment was already on its way when the invoice was voided,
//! so MTN collected it. The invoice records it as "paid after voiding" and an
//! owner decides (agreed with the owner on 2026-12-18):
//!
//! - **Keep**: it stays a normal payment.
//! - **Refund**: the payer gets the whole payment back through MTN
//!   Disbursement. The business's share comes from its held money (if the
//!   payment has not been released yet) or its available money, Kivanta
//!   returns its fee, and MTN's transfer fee comes from the business's
//!   available money.
//!
//! | Movement          | Legs                                                          |
//! |-------------------|---------------------------------------------------------------|
//! | `refund_reserved` | payee_pending or payee_available −net, kivanta_fees −fee,     |
//! |                   | payee_available −mtn fee, refunds_in_progress +(gross + fee)  |
//! | `refund_paid`     | refunds_in_progress → refunded                                |
//! | `refund_returned` | refunds_in_progress → payee_available (+net + mtn fee) and    |
//! |                   | kivanta_fees (+fee); the owner can decide again               |
//!
//! Sending works like payouts: the refund id is MTN's reference, so a resend
//! after an unknown outcome cannot pay twice.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result,
    money::{Currency, Money},
};
use kivanta_projects::Environment;
use kivanta_providers::{
    Msisdn, PayoutProvider, ProviderError, ProviderId, ProviderOutcome, TransferRequest,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    invoices::Invoice,
    payouts::{self, PayoutAdapters},
};

const MAX_ATTEMPTS: i32 = 5;

#[derive(Debug, Clone, Copy, Deserialize, utoipa::ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LatePaymentDecision {
    Keep,
    Refund,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct LatePaymentInput {
    pub decision: LatePaymentDecision,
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
    refund_id: Uuid,
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO ledger_entries (id, transfer_id, environment, account, organization_id,
                project_id, amount_minor, kind, refund_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::now_v7())
    .bind(transfer)
    .bind(environment)
    .bind(account)
    .bind(organization_id)
    .bind(project_id.filter(|_| organization_id.is_some()))
    .bind(amount)
    .bind(kind)
    .bind(refund_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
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

/// An owner keeps or refunds a payment that arrived after the invoice was
/// voided. A refund can be asked for again after MTN refused one.
pub async fn decide(
    pool: &PgPool,
    access: &MembershipAccess,
    invoice_id: Uuid,
    input: LatePaymentInput,
    ctx: &RequestContext,
) -> Result<Invoice> {
    access.require(Permission::PayoutsManage)?;
    let mut tx = pool.begin().await?;
    let row: Option<(Option<Uuid>, Option<String>)> = sqlx::query_as(
        "SELECT late_payment_id, late_payment_state FROM invoices
          WHERE id = $1 AND organization_id = $2 FOR UPDATE",
    )
    .bind(invoice_id)
    .bind(access.organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (payment_id, state) = row.ok_or(Error::NotFound("invoice"))?;
    let (Some(payment_id), Some(state)) = (payment_id, state) else {
        return Err(Error::PreconditionFailed(
            "this invoice has no payment made after it was voided".into(),
        ));
    };
    if !matches!(state.as_str(), "awaiting" | "refund_failed") {
        return Err(Error::Conflict(format!(
            "a decision has already been made for this payment ({})",
            state.replace('_', " ")
        )));
    }
    let action = match input.decision {
        LatePaymentDecision::Keep => {
            sqlx::query("UPDATE invoices SET late_payment_state = 'kept' WHERE id = $1")
                .bind(invoice_id)
                .execute(&mut *tx)
                .await?;
            actions::INVOICE_LATE_PAYMENT_KEPT
        }
        LatePaymentDecision::Refund => {
            reserve(&mut tx, access, invoice_id, payment_id).await?;
            actions::INVOICE_LATE_PAYMENT_REFUND_REQUESTED
        }
    };
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, action)
            .context(ctx)
            .organization(access.organization_id)
            .target("invoice", invoice_id)
            .metadata(json!({ "payment_id": payment_id })),
    )
    .await?;
    tx.commit().await?;
    crate::invoices::get(pool, access, invoice_id).await
}

/// Takes the money for a refund aside and queues it.
async fn reserve(
    conn: &mut PgConnection,
    access: &MembershipAccess,
    invoice_id: Uuid,
    payment_id: Uuid,
) -> Result<()> {
    type Item = (
        Option<Uuid>,
        Environment,
        i64,
        i64,
        i64,
        bool,
        String,
        ProviderId,
    );
    let item: Option<Item> = sqlx::query_as(
        "SELECT s.project_id, s.environment, s.gross_minor, s.fee_minor, s.net_minor,
                s.released_at IS NULL, p.payer_msisdn, p.provider
           FROM settlement_items s JOIN payments p ON p.id = s.payment_id
          WHERE s.payment_id = $1 AND s.organization_id = $2 FOR UPDATE OF s",
    )
    .bind(payment_id)
    .bind(access.organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((project_id, environment, gross, fee, net, held, msisdn, provider)) = item else {
        return Err(Error::PreconditionFailed(
            "this payment has not been recorded yet; try again in a minute".into(),
        ));
    };
    // Payouts for this payee wait while the refund is reserved.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "payout:{}:{project_id:?}:{environment}",
            access.organization_id
        ))
        .execute(&mut *conn)
        .await?;
    let mtn_fee = payouts::transfer_fee(environment, provider, gross)?;
    let needed = mtn_fee + if held { 0 } else { net };
    let balance = available(conn, access.organization_id, project_id, environment).await?;
    if needed > balance {
        return Err(Error::PreconditionFailed(
            "the available balance is too low to refund this payment; it may already have been paid out"
                .into(),
        ));
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO refunds (id, organization_id, environment, invoice_id, payment_id, msisdn,
                amount_minor, business_minor, from_held, kivanta_fee_minor, mtn_fee_minor,
                requested_by, provider)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(access.organization_id)
    .bind(environment)
    .bind(invoice_id)
    .bind(payment_id)
    .bind(&msisdn)
    .bind(gross)
    .bind(net)
    .bind(held)
    .bind(fee)
    .bind(mtn_fee)
    .bind(access.user_id)
    .bind(provider)
    .execute(&mut *conn)
    .await?;
    if held {
        // Leaves the held money now, so it is never released.
        sqlx::query("UPDATE settlement_items SET released_at = now() WHERE payment_id = $1")
            .bind(payment_id)
            .execute(&mut *conn)
            .await?;
    }
    let org = Some(access.organization_id);
    let transfer = Uuid::now_v7();
    let from = if held {
        "payee_pending"
    } else {
        "payee_available"
    };
    let kind = "refund_reserved";
    post(
        conn,
        transfer,
        environment,
        from,
        org,
        project_id,
        -net,
        kind,
        id,
    )
    .await?;
    post(
        conn,
        transfer,
        environment,
        "kivanta_fees",
        None,
        None,
        -fee,
        kind,
        id,
    )
    .await?;
    post(
        conn,
        transfer,
        environment,
        "payee_available",
        org,
        project_id,
        -mtn_fee,
        kind,
        id,
    )
    .await?;
    post(
        conn,
        transfer,
        environment,
        "refunds_in_progress",
        None,
        None,
        gross + mtn_fee,
        kind,
        id,
    )
    .await?;
    sqlx::query("UPDATE invoices SET late_payment_state = 'refunding' WHERE id = $1")
        .bind(invoice_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Succeeded,
    Failed,
    Review,
}

/// Finishes a refund and moves its money on. Idempotent.
async fn finish(
    pool: &PgPool,
    id: Uuid,
    outcome: Outcome,
    provider_reference: Option<&str>,
    reason: Option<&str>,
    by: Option<(Uuid, &RequestContext)>,
) -> Result<bool> {
    let status = match outcome {
        Outcome::Succeeded => "succeeded",
        Outcome::Failed => "failed",
        Outcome::Review => "review",
    };
    let mut tx = pool.begin().await?;
    type Row = (Uuid, Environment, Uuid, Uuid, i64, i64, i64);
    let row: Option<Row> = sqlx::query_as(
        "UPDATE refunds SET status = $2, provider_reference = COALESCE($3, provider_reference),
                failure_reason = $4, completed_at = CASE WHEN $2 = 'review' THEN NULL ELSE now() END
          WHERE id = $1 AND status IN ('queued', 'submitted', 'review') AND status <> $2
          RETURNING organization_id, environment, invoice_id, payment_id,
                    business_minor, kivanta_fee_minor, mtn_fee_minor",
    )
    .bind(id)
    .bind(status)
    .bind(provider_reference)
    .bind(reason)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((organization_id, environment, invoice_id, payment_id, business, fee, mtn_fee)) = row
    else {
        return Ok(false);
    };
    let project_id: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM settlement_items WHERE payment_id = $1")
            .bind(payment_id)
            .fetch_one(&mut *tx)
            .await?;
    let total = business + fee + mtn_fee;
    let transfer = Uuid::now_v7();
    let org = Some(organization_id);
    let (state, action) = match outcome {
        Outcome::Succeeded => {
            let kind = "refund_paid";
            post(
                &mut tx,
                transfer,
                environment,
                "refunds_in_progress",
                None,
                None,
                -total,
                kind,
                id,
            )
            .await?;
            post(
                &mut tx,
                transfer,
                environment,
                "refunded",
                None,
                None,
                total,
                kind,
                id,
            )
            .await?;
            (Some("refunded"), actions::INVOICE_LATE_PAYMENT_REFUNDED)
        }
        Outcome::Failed => {
            let kind = "refund_returned";
            post(
                &mut tx,
                transfer,
                environment,
                "refunds_in_progress",
                None,
                None,
                -total,
                kind,
                id,
            )
            .await?;
            post(
                &mut tx,
                transfer,
                environment,
                "kivanta_fees",
                None,
                None,
                fee,
                kind,
                id,
            )
            .await?;
            post(
                &mut tx,
                transfer,
                environment,
                "payee_available",
                org,
                project_id,
                business + mtn_fee,
                kind,
                id,
            )
            .await?;
            (
                Some("refund_failed"),
                actions::INVOICE_LATE_PAYMENT_REFUND_FAILED,
            )
        }
        Outcome::Review => {
            crate::alerts::raise(
                &mut tx,
                "refund",
                id,
                Some(organization_id),
                &crate::alerts::Alert {
                    kind: "refund_review".into(),
                    environment,
                    title: "A refund needs review".into(),
                    detail: format!(
                        "Refund {id} of UGX {total} could not be confirmed with the network after every retry{}. The money stays in refunds in progress until staff settle it.",
                        reason.map(|r| format!(" ({r})")).unwrap_or_default()
                    ),
                    path: "/admin/payouts".into(),
                },
            )
            .await?;
            (None, actions::INVOICE_LATE_PAYMENT_REFUND_REVIEW)
        }
    };
    if let Some(state) = state {
        sqlx::query("UPDATE invoices SET late_payment_state = $2 WHERE id = $1")
            .bind(invoice_id)
            .bind(state)
            .execute(&mut *tx)
            .await?;
    }
    kivanta_audit::record(
        &mut *tx,
        &match by {
            Some((staff, ctx)) => AuditEvent::by_user(staff, action).context(ctx),
            None => AuditEvent::by_system(action),
        }
        .organization(organization_id)
        .target("refund", id)
        .metadata(json!({ "invoice_id": invoice_id, "reason": reason,
                              "provider_reference": provider_reference })),
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

async fn send(
    adapter: &dyn PayoutProvider,
    id: Uuid,
    msisdn: &str,
    amount: i64,
) -> Result<Option<String>> {
    let payee = Msisdn::parse_ug(msisdn).map_err(Error::internal)?;
    let request = TransferRequest {
        reference: id.to_string(),
        amount: Money::new(amount, Currency::Ugx),
        payee,
        note: "Kivanta refund".into(),
    };
    match adapter.transfer(&request).await {
        Ok(_) => Ok(None),
        Err(ProviderError::Rejected { code, .. }) => Ok(Some(code)),
        Err(err) => {
            tracing::warn!(refund_id = %id, error = %err, "refund transfer not confirmed; will check its status");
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

/// Worker job: sends queued refunds and follows them until MTN answers.
pub async fn process(pool: &PgPool, adapter: impl PayoutAdapters) -> Result<ProcessSummary> {
    let mut summary = ProcessSummary::default();
    type Due = (Uuid, Environment, String, i32, String, i64, ProviderId);
    let due: Vec<Due> = sqlx::query_as(
        "SELECT id, environment, status, attempts, msisdn, amount_minor, provider FROM refunds
          WHERE status IN ('queued', 'submitted') AND next_attempt_at <= now()
          ORDER BY next_attempt_at LIMIT 50",
    )
    .fetch_all(pool)
    .await?;
    for (id, environment, status, attempts, msisdn, amount, provider) in due {
        let Some(adapter) = adapter(environment, provider) else {
            continue;
        };
        let queued = status == "queued";
        let wait = if queued {
            20
        } else {
            60 * i64::from(attempts.max(1))
        };
        let claimed = sqlx::query(
            "UPDATE refunds SET next_attempt_at = now() + make_interval(secs => $3)
              WHERE id = $1 AND status = $2 AND next_attempt_at <= now()",
        )
        .bind(id)
        .bind(&status)
        .bind(wait as f64)
        .execute(pool)
        .await?
        .rows_affected();
        if claimed == 0 {
            continue;
        }
        if queued {
            sqlx::query(
                "UPDATE refunds SET status = 'submitted', attempts = attempts + 1,
                        submitted_at = now() WHERE id = $1 AND status = 'queued'",
            )
            .bind(id)
            .execute(pool)
            .await?;
            match send(adapter.as_ref(), id, &msisdn, amount).await? {
                Some(code) => {
                    finish(pool, id, Outcome::Failed, None, Some(&code), None).await?;
                    summary.failed += 1;
                }
                None => summary.sent += 1,
            }
            continue;
        }
        let outcome = match adapter.transfer_status(&id.to_string()).await {
            Ok(outcome) => outcome,
            Err(err) => {
                tracing::warn!(refund_id = %id, error = %err, "refund status check failed; will retry");
                continue;
            }
        };
        match outcome {
            ProviderOutcome::Successful { provider_reference } => {
                finish(
                    pool,
                    id,
                    Outcome::Succeeded,
                    Some(&provider_reference),
                    None,
                    None,
                )
                .await?;
                summary.succeeded += 1;
            }
            ProviderOutcome::Failed { reason } => {
                finish(pool, id, Outcome::Failed, None, Some(&reason), None).await?;
                summary.failed += 1;
            }
            ProviderOutcome::Pending => {}
            ProviderOutcome::Unknown if attempts < MAX_ATTEMPTS => {
                sqlx::query("UPDATE refunds SET attempts = attempts + 1 WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;
                if let Some(code) = send(adapter.as_ref(), id, &msisdn, amount).await? {
                    finish(pool, id, Outcome::Failed, None, Some(&code), None).await?;
                    summary.failed += 1;
                }
            }
            ProviderOutcome::Unknown => {
                finish(
                    pool,
                    id,
                    Outcome::Review,
                    None,
                    Some("MTN has no record of the refund after several tries"),
                    None,
                )
                .await?;
                summary.review += 1;
            }
        }
    }
    Ok(summary)
}

// ---- Control ------------------------------------------------------------------------

/// A refund as staff see it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ControlRefund {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub organization_name: String,
    pub environment: Environment,
    pub invoice_id: Uuid,
    /// Shown as `INV-0001`.
    pub invoice_number: i32,
    /// Masked, e.g. `256*******456`.
    pub msisdn: String,
    pub amount_minor: i64,
    pub mtn_fee_minor: i64,
    /// `queued`, `submitted`, `succeeded`, `failed` or `review`.
    pub status: String,
    pub attempts: i32,
    pub provider_reference: Option<String>,
    pub failure_reason: Option<String>,
    pub requested_by_name: String,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// The newest refunds (at most 200); `review` ones first.
pub async fn control_list(pool: &PgPool) -> Result<Vec<ControlRefund>> {
    Ok(sqlx::query_as(
        "SELECT r.id, r.organization_id, o.name AS organization_name, r.environment,
                r.invoice_id, i.number AS invoice_number,
                '256*******' || right(r.msisdn, 3) AS msisdn,
                r.amount_minor, r.mtn_fee_minor, r.status, r.attempts, r.provider_reference,
                r.failure_reason, u.full_name AS requested_by_name, r.created_at, r.completed_at
           FROM refunds r
           JOIN organizations o ON o.id = r.organization_id
           JOIN invoices i ON i.id = r.invoice_id
           JOIN users u ON u.id = r.requested_by
          ORDER BY (r.status = 'review') DESC, r.created_at DESC
          LIMIT 200",
    )
    .fetch_all(pool)
    .await?)
}

async fn review_environment(pool: &PgPool, id: Uuid) -> Result<(Environment, ProviderId)> {
    let row: Option<(Environment, String, ProviderId)> =
        sqlx::query_as("SELECT environment, status, provider FROM refunds WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    match row {
        None => Err(Error::NotFound("refund")),
        Some((e, status, p)) if status == "review" => Ok((e, p)),
        Some(_) => Err(Error::Conflict(
            "only refunds under review can be handled here".into(),
        )),
    }
}

/// Staff ask MTN again about a refund under review. Returns its status after.
pub async fn control_recheck(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    adapter: impl PayoutAdapters,
    ctx: &RequestContext,
) -> Result<String> {
    let (environment, provider) = review_environment(pool, id).await?;
    let network = payouts::network_name(provider);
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
                Outcome::Succeeded,
                Some(&provider_reference),
                None,
                by,
            )
            .await?;
            "succeeded"
        }
        ProviderOutcome::Failed { reason } => {
            finish(pool, id, Outcome::Failed, None, Some(&reason), by).await?;
            "failed"
        }
        ProviderOutcome::Pending | ProviderOutcome::Unknown => "review",
    }
    .to_owned())
}

/// Staff settle a refund under review from MTN's own records, with the same
/// input as payouts: `paid` (MTN's transaction id required) or `failed` (the
/// money goes back to the business and the owner can decide again).
pub async fn control_resolve(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    input: payouts::ResolvePayoutInput,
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
    let (outcome, reference, reason) = match input.decision {
        payouts::ReviewDecision::Paid => {
            let r = reference.ok_or_else(|| {
                Error::validation("provider_reference", "is required to mark a refund paid")
            })?;
            if r.chars().count() > 100 {
                return Err(Error::validation("provider_reference", "is too long"));
            }
            (
                Outcome::Succeeded,
                Some(r),
                format!("Marked paid by staff: {note}"),
            )
        }
        payouts::ReviewDecision::Failed => (
            Outcome::Failed,
            None,
            format!("Marked not sent by staff: {note}"),
        ),
    };
    review_environment(pool, id).await?;
    if !finish(
        pool,
        id,
        outcome,
        reference,
        Some(&reason),
        Some((staff_id, ctx)),
    )
    .await?
    {
        return Err(Error::Conflict(
            "the refund changed; reload and try again".into(),
        ));
    }
    Ok(())
}
