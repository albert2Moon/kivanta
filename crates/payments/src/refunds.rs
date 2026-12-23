//! Refunds: any successful customer payment, and payments that reach an
//! invoice after it was voided.
//!
//! **Payment refunds** (agreed with the owner on 2026-12-23): owners and admins
//! (dashboard) or a secret key (API) refund all or part of a succeeded payment,
//! more than once up to its amount. Kivanta returns its fee in proportion; the
//! network's transfer fee comes from the payee's available money. Refunds above
//! `refund_approval_threshold_minor` (config/settlement.json) start
//! `awaiting_approval` with the money already set aside, and a second owner or
//! admin approves (sends) or rejects (returns the money) them. A payment's share
//! still in its holding period comes out of the held money
//! (`settlement_items.refunded_minor`), so only the rest is released.
//!
//! **Late invoice payments:**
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
//! | `refund_returned` | refunds_in_progress → payee_pending (+net, if taken from a    |
//! |                   | payment still held) or payee_available (+net), payee_available|
//! |                   | (+mtn fee) and kivanta_fees (+fee); the owner can ask again   |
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
use kivanta_projects::{Environment, api_keys::ApiKeyPrincipal};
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
    settlement,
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
            reserve(
                &mut tx,
                Reserve {
                    organization_id: access.organization_id,
                    payment_id,
                    amount: None,
                    invoice_id: Some(invoice_id),
                    requester: Requester::User(access.user_id),
                    reason: None,
                    idempotency_key: None,
                },
            )
            .await?;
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

/// Whether someone other than the requester can approve: any active owner or
/// admin for an API key; another one for a person. A business with a single
/// owner and no admin can't get a second approval, so its refunds go straight out.
async fn has_approver(
    conn: &mut PgConnection,
    organization_id: Uuid,
    requester: Requester,
) -> Result<bool> {
    let exclude = match requester {
        Requester::User(u) => Some(u),
        Requester::Key(_) => None,
    };
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM organization_members m
                  JOIN role_permissions rp ON rp.role_id = m.role_id
                  JOIN users u ON u.id = m.user_id
                 WHERE m.organization_id = $1 AND m.status = 'active' AND u.status = 'active'
                   AND rp.permission_key = 'refunds.manage'
                   AND m.user_id IS DISTINCT FROM $2)",
    )
    .bind(organization_id)
    .bind(exclude)
    .fetch_one(&mut *conn)
    .await?)
}

/// Who asked for a refund.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Requester {
    User(Uuid),
    Key(Uuid),
}

struct Reserve<'a> {
    organization_id: Uuid,
    payment_id: Uuid,
    /// `None`: everything not refunded yet.
    amount: Option<i64>,
    invoice_id: Option<Uuid>,
    requester: Requester,
    reason: Option<&'a str>,
    idempotency_key: Option<&'a str>,
}

/// Takes the money for a refund aside and queues it (or holds it for
/// approval). Returns the refund's id and whether it awaits approval.
async fn reserve(conn: &mut PgConnection, r: Reserve<'_>) -> Result<(Uuid, bool)> {
    type Item = (
        Option<Uuid>,
        Environment,
        i64,
        i64,
        i64,
        i64,
        bool,
        String,
        ProviderId,
    );
    let item: Option<Item> = sqlx::query_as(
        "SELECT s.project_id, s.environment, s.gross_minor, s.fee_minor, s.net_minor,
                s.refunded_minor, s.released_at IS NULL, p.payer_msisdn, p.provider
           FROM settlement_items s JOIN payments p ON p.id = s.payment_id
          WHERE s.payment_id = $1 AND s.organization_id = $2 FOR UPDATE OF s",
    )
    .bind(r.payment_id)
    .bind(r.organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((project_id, environment, gross, fee, net, held_refunded, held, msisdn, provider)) =
        item
    else {
        return Err(Error::PreconditionFailed(
            "this payment has not been recorded yet; try again in a minute".into(),
        ));
    };
    // Payouts for this payee wait while the refund is reserved.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "payout:{}:{project_id:?}:{environment}",
            r.organization_id
        ))
        .execute(&mut *conn)
        .await?;
    let (refunded, fee_refunded): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount_minor), 0)::bigint, COALESCE(SUM(kivanta_fee_minor), 0)::bigint
           FROM refunds WHERE payment_id = $1 AND status NOT IN ('failed', 'rejected')",
    )
    .bind(r.payment_id)
    .fetch_one(&mut *conn)
    .await?;
    let remaining = gross - refunded;
    if remaining <= 0 {
        return Err(Error::Conflict(
            "this payment has already been refunded in full".into(),
        ));
    }
    let amount = r.amount.unwrap_or(remaining);
    if !(1..=remaining).contains(&amount) {
        return Err(Error::validation(
            "amount_minor",
            format!("must be between 1 and {remaining}, the amount not yet refunded"),
        ));
    }
    // Kivanta returns its fee in proportion; the last refund takes what is left.
    let fee_part = if amount == remaining {
        fee - fee_refunded
    } else {
        ((fee * amount + gross / 2) / gross).min(fee - fee_refunded)
    };
    let business = amount - fee_part;
    let from_held = held && net - held_refunded >= business;
    let mtn_fee = payouts::transfer_fee(environment, provider, amount)?;
    let needed = mtn_fee + if from_held { 0 } else { business };
    let balance = available(conn, r.organization_id, project_id, environment).await?;
    if needed > balance {
        return Err(Error::PreconditionFailed(format!(
            "the available balance (UGX {balance}) is too low for this refund, which needs UGX {needed} including the network's transfer fee; the payment may already have been paid out"
        )));
    }
    let awaiting = r.invoice_id.is_none()
        && amount > settlement::rules().refund_approval_threshold_minor
        && has_approver(conn, r.organization_id, r.requester).await?;
    let (user, credential) = match r.requester {
        Requester::User(u) => (Some(u), None),
        Requester::Key(k) => (None, Some(k)),
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO refunds (id, organization_id, environment, invoice_id, payment_id, msisdn,
                amount_minor, business_minor, from_held, kivanta_fee_minor, mtn_fee_minor,
                requested_by, requested_by_credential, provider, reason, idempotency_key, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
    )
    .bind(id)
    .bind(r.organization_id)
    .bind(environment)
    .bind(r.invoice_id)
    .bind(r.payment_id)
    .bind(&msisdn)
    .bind(amount)
    .bind(business)
    .bind(from_held)
    .bind(fee_part)
    .bind(mtn_fee)
    .bind(user)
    .bind(credential)
    .bind(provider)
    .bind(r.reason)
    .bind(r.idempotency_key)
    .bind(if awaiting {
        "awaiting_approval"
    } else {
        "queued"
    })
    .execute(&mut *conn)
    .await?;
    if from_held {
        // Leaves the held money now; only the rest is released later.
        sqlx::query(
            "UPDATE settlement_items SET refunded_minor = refunded_minor + $2,
                    released_at = CASE WHEN refunded_minor + $2 = net_minor THEN now() END
              WHERE payment_id = $1",
        )
        .bind(r.payment_id)
        .bind(business)
        .execute(&mut *conn)
        .await?;
    }
    let org = Some(r.organization_id);
    let transfer = Uuid::now_v7();
    let from = if from_held {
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
        -business,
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
        -fee_part,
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
        amount + mtn_fee,
        kind,
        id,
    )
    .await?;
    if let Some(invoice_id) = r.invoice_id {
        sqlx::query("UPDATE invoices SET late_payment_state = 'refunding' WHERE id = $1")
            .bind(invoice_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok((id, awaiting))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Succeeded,
    Failed,
    Review,
    /// An owner or admin declined a refund awaiting approval.
    Rejected,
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
        Outcome::Rejected => "rejected",
    };
    let mut tx = pool.begin().await?;
    type Row = (Uuid, Environment, Option<Uuid>, Uuid, i64, i64, i64);
    let row: Option<Row> = sqlx::query_as(
        "UPDATE refunds SET status = $2, provider_reference = COALESCE($3, provider_reference),
                failure_reason = $4, completed_at = CASE WHEN $2 = 'review' THEN NULL ELSE now() END,
                decided_by = CASE WHEN $2 = 'rejected' THEN $5 ELSE decided_by END,
                decided_at = CASE WHEN $2 = 'rejected' THEN now() ELSE decided_at END
          WHERE id = $1 AND status <> $2
            AND CASE WHEN $2 = 'rejected' THEN status = 'awaiting_approval'
                     ELSE status IN ('queued', 'submitted', 'review') END
          RETURNING organization_id, environment, invoice_id, payment_id,
                    business_minor, kivanta_fee_minor, mtn_fee_minor",
    )
    .bind(id)
    .bind(status)
    .bind(provider_reference)
    .bind(reason)
    .bind(by.map(|(u, _)| u))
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
        Outcome::Failed | Outcome::Rejected => {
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
            // Money taken from a payment still in its holding period goes back
            // to the held money (and is released with it); otherwise, or once
            // the payment was released, it becomes available again.
            let back_to_held = sqlx::query(
                "UPDATE settlement_items s SET refunded_minor = s.refunded_minor - $2
                   FROM refunds r
                  WHERE s.payment_id = $1 AND r.id = $3 AND r.from_held
                    AND s.released_at IS NULL",
            )
            .bind(payment_id)
            .bind(business)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1;
            let legs = if back_to_held {
                [("payee_pending", business), ("payee_available", mtn_fee)]
            } else {
                [
                    ("payee_available", business + mtn_fee),
                    ("payee_available", 0),
                ]
            };
            for (account, amount) in legs {
                post(
                    &mut tx,
                    transfer,
                    environment,
                    account,
                    org,
                    project_id,
                    amount,
                    kind,
                    id,
                )
                .await?;
            }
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
    let action = match (invoice_id, outcome) {
        (Some(_), _) => action,
        (None, Outcome::Succeeded) => actions::REFUND_SUCCEEDED,
        (None, Outcome::Failed) => actions::REFUND_FAILED,
        (None, Outcome::Review) => actions::REFUND_REVIEW,
        (None, Outcome::Rejected) => actions::REFUND_REJECTED,
    };
    match (invoice_id, state) {
        (Some(invoice_id), Some(state)) => {
            sqlx::query("UPDATE invoices SET late_payment_state = $2 WHERE id = $1")
                .bind(invoice_id)
                .bind(state)
                .execute(&mut *tx)
                .await?;
        }
        (None, Some(_)) => {
            let event = if outcome == Outcome::Succeeded {
                "refund.succeeded"
            } else {
                "refund.failed"
            };
            crate::deliveries::enqueue_for_refund(&mut tx, id, event).await?;
        }
        _ => {}
    }
    kivanta_audit::record(
        &mut *tx,
        &match by {
            Some((staff, ctx)) => AuditEvent::by_user(staff, action).context(ctx),
            None => AuditEvent::by_system(action),
        }
        .organization(organization_id)
        .target("refund", id)
        .metadata(
            json!({ "invoice_id": invoice_id, "payment_id": payment_id, "reason": reason,
                              "provider_reference": provider_reference }),
        ),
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

// ---- Payment refunds ------------------------------------------------------------------

/// Ask for a refund. Leave `amount_minor` out to refund everything not yet refunded.
#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct RefundInput {
    /// UGX, at most the amount not yet refunded. Default: all of it.
    pub amount_minor: Option<i64>,
    /// Why, for your records (at most 200 characters). Not sent to the payer.
    pub reason: Option<String>,
}

/// A refund of (part of) a payment.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Refund {
    pub id: Uuid,
    pub payment_id: Uuid,
    /// Sent back to the payer.
    pub amount: Money,
    /// The network's transfer fee, paid from the payee's available money.
    pub network_fee: Money,
    /// `awaiting_approval`, `queued`, `submitted`, `succeeded`, `failed`,
    /// `review` (Kivanta is confirming it with the network) or `rejected`.
    pub status: String,
    pub reason: Option<String>,
    pub failure_reason: Option<String>,
    /// The network's transaction id, once it confirms the refund.
    pub provider_reference: Option<String>,
    /// The team member who asked; `None` when it was asked with an API key.
    pub requested_by_name: Option<String>,
    /// Who approved or rejected it, for refunds that needed approval.
    pub decided_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct RefundRow {
    id: Uuid,
    payment_id: Uuid,
    amount_minor: i64,
    mtn_fee_minor: i64,
    status: String,
    reason: Option<String>,
    failure_reason: Option<String>,
    provider_reference: Option<String>,
    requested_by_name: Option<String>,
    decided_by_name: Option<String>,
    created_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
}

impl From<RefundRow> for Refund {
    fn from(r: RefundRow) -> Self {
        Self {
            id: r.id,
            payment_id: r.payment_id,
            amount: Money::new(r.amount_minor, Currency::Ugx),
            network_fee: Money::new(r.mtn_fee_minor, Currency::Ugx),
            status: r.status,
            reason: r.reason,
            failure_reason: r.failure_reason,
            provider_reference: r.provider_reference,
            requested_by_name: r.requested_by_name,
            decided_by_name: r.decided_by_name,
            created_at: r.created_at,
            completed_at: r.completed_at,
        }
    }
}

const REFUND_SELECT: &str =
    "SELECT r.id, r.payment_id, r.amount_minor, r.mtn_fee_minor, r.status, r.reason,
        r.failure_reason, r.provider_reference, u.full_name AS requested_by_name,
        d.full_name AS decided_by_name, r.created_at, r.completed_at
   FROM refunds r
   LEFT JOIN users u ON u.id = r.requested_by
   LEFT JOIN users d ON d.id = r.decided_by";

/// A payment's refunds (including a late invoice payment's), oldest first.
/// The caller has checked access to the payment.
pub(crate) async fn for_payment(pool: &PgPool, payment_id: Uuid) -> Result<Vec<Refund>> {
    let rows: Vec<RefundRow> = sqlx::query_as(&format!(
        "{REFUND_SELECT} WHERE r.payment_id = $1 ORDER BY r.created_at"
    ))
    .bind(payment_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Refund::from).collect())
}

async fn one(pool: &PgPool, id: Uuid) -> Result<Refund> {
    let row: RefundRow = sqlx::query_as(&format!("{REFUND_SELECT} WHERE r.id = $1"))
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(row.into())
}

/// Validates, checks the payment can be refunded, then reserves. Returns
/// `(refund, created)`; `created` is false for an idempotent replay.
async fn request(
    pool: &PgPool,
    organization_id: Uuid,
    payment_id: Uuid,
    requester: Requester,
    input: RefundInput,
    idempotency_key: Option<&str>,
    ctx: Option<&RequestContext>,
) -> Result<(Refund, bool)> {
    let key = idempotency_key
        .and_then(crate::IdempotencyKey::parse)
        .ok_or_else(|| {
            Error::validation(
                "Idempotency-Key",
                "send an Idempotency-Key header of 1-255 visible ASCII characters",
            )
        })?;
    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty());
    if reason.is_some_and(|r| r.chars().count() > 200) {
        return Err(Error::validation(
            "reason",
            "must be at most 200 characters",
        ));
    }
    if input.amount_minor.is_some_and(|a| a < 1) {
        return Err(Error::validation("amount_minor", "must be at least 1"));
    }
    let mut tx = pool.begin().await?;
    type Pay = (String, String, bool);
    let payment: Option<Pay> = sqlx::query_as(
        "SELECT p.status, p.source,
                EXISTS (SELECT 1 FROM invoices i WHERE i.late_payment_id = p.id
                         AND i.late_payment_state IN ('awaiting', 'refunding', 'refund_failed'))
           FROM payments p WHERE p.id = $1 AND p.organization_id = $2 FOR UPDATE OF p",
    )
    .bind(payment_id)
    .bind(organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (status, source, late) = payment.ok_or(Error::NotFound("payment"))?;
    if matches!(source.as_str(), "bundle" | "billing") {
        return Err(Error::NotFound("payment"));
    }
    if status != "succeeded" {
        return Err(Error::PreconditionFailed(
            "only a successful payment can be refunded".into(),
        ));
    }
    if late {
        return Err(Error::PreconditionFailed(
            "this payment reached an invoice after it was voided; choose keep or refund on the invoice first (once kept, it can be refunded here)"
                .into(),
        ));
    }
    let existing: Option<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, amount_minor FROM refunds WHERE payment_id = $1 AND idempotency_key = $2",
    )
    .bind(payment_id)
    .bind(key.as_str())
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id, amount)) = existing {
        tx.rollback().await?;
        if input.amount_minor.is_some_and(|a| a != amount) {
            return Err(Error::Conflict(
                "this Idempotency-Key was already used for a different refund".into(),
            ));
        }
        return Ok((one(pool, id).await?, false));
    }
    let (id, awaiting) = reserve(
        &mut tx,
        Reserve {
            organization_id,
            payment_id,
            amount: input.amount_minor,
            invoice_id: None,
            requester,
            reason,
            idempotency_key: Some(key.as_str()),
        },
    )
    .await?;
    let event = match requester {
        Requester::User(u) => AuditEvent::by_user(u, actions::REFUND_REQUESTED),
        Requester::Key(k) => AuditEvent::by_api_credential(k, actions::REFUND_REQUESTED),
    };
    let event = match ctx {
        Some(ctx) => event.context(ctx),
        None => event,
    };
    kivanta_audit::record(
        &mut *tx,
        &event
            .organization(organization_id)
            .target("refund", id)
            .metadata(json!({ "payment_id": payment_id, "awaiting_approval": awaiting })),
    )
    .await?;
    if awaiting {
        kivanta_outbox::enqueue(
            &mut *tx,
            kivanta_outbox::NewEvent {
                topic: kivanta_outbox::topics::REFUND_APPROVAL_NEEDED,
                aggregate_type: "refund",
                aggregate_id: id,
                organization_id: Some(organization_id),
                payload: json!({ "refund_id": id }),
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok((one(pool, id).await?, true))
}

/// Dashboard: an owner or admin refunds a payment of their organisation
/// (business or any of its projects).
pub async fn request_from_dashboard(
    pool: &PgPool,
    access: &MembershipAccess,
    payment_id: Uuid,
    input: RefundInput,
    idempotency_key: Option<&str>,
    ctx: &RequestContext,
) -> Result<(Refund, bool)> {
    access.require(Permission::RefundsManage)?;
    request(
        pool,
        access.organization_id,
        payment_id,
        Requester::User(access.user_id),
        input,
        idempotency_key,
        Some(ctx),
    )
    .await
}

/// API: refunds a payment made with a key of the same project and environment.
pub async fn request_from_api(
    pool: &PgPool,
    principal: &ApiKeyPrincipal,
    payment_id: Uuid,
    input: RefundInput,
    idempotency_key: Option<&str>,
) -> Result<(Refund, bool)> {
    ensure_key_payment(pool, principal, payment_id).await?;
    request(
        pool,
        principal.organization_id,
        payment_id,
        Requester::Key(principal.credential_id),
        input,
        idempotency_key,
        None,
    )
    .await
}

async fn ensure_key_payment(
    pool: &PgPool,
    principal: &ApiKeyPrincipal,
    payment_id: Uuid,
) -> Result<()> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payments WHERE id = $1 AND organization_id = $2
                 AND project_id = $3 AND environment = $4)",
    )
    .bind(payment_id)
    .bind(principal.organization_id)
    .bind(principal.project_id)
    .bind(principal.environment)
    .fetch_one(pool)
    .await?;
    if ok {
        Ok(())
    } else {
        Err(Error::NotFound("payment"))
    }
}

/// API: a payment's refunds.
pub async fn list_for_api(
    pool: &PgPool,
    principal: &ApiKeyPrincipal,
    payment_id: Uuid,
) -> Result<Vec<Refund>> {
    ensure_key_payment(pool, principal, payment_id).await?;
    for_payment(pool, payment_id).await
}

/// A refund in an organisation's list, with the payment it belongs to.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct OrganizationRefund {
    #[serde(flatten)]
    pub refund: Refund,
    pub project_id: Option<Uuid>,
    pub environment: Environment,
    pub payment_description: String,
    /// Masked, e.g. `256*******456`.
    pub payer: String,
    /// Set when the signed-in user asked for it (and so can't approve it).
    pub requested_by_you: bool,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct RefundListQuery {
    /// Only refunds with this status, e.g. `awaiting_approval`.
    pub status: Option<String>,
}

/// Dashboard: the organisation's newest payment refunds (at most 100).
pub async fn list_for_organization(
    pool: &PgPool,
    access: &MembershipAccess,
    status: Option<&str>,
) -> Result<Vec<OrganizationRefund>> {
    access.require(Permission::TransactionsRead)?;
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        refund: RefundRow,
        project_id: Option<Uuid>,
        environment: Environment,
        description: String,
        payer: String,
        requested_by: Option<Uuid>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT r.id, r.payment_id, r.amount_minor, r.mtn_fee_minor, r.status, r.reason,
                r.failure_reason, r.provider_reference, u.full_name AS requested_by_name,
                d.full_name AS decided_by_name, r.created_at, r.completed_at,
                p.project_id, r.environment, p.description,
                '256*******' || right(r.msisdn, 3) AS payer, r.requested_by
           FROM refunds r
           JOIN payments p ON p.id = r.payment_id
           LEFT JOIN users u ON u.id = r.requested_by
           LEFT JOIN users d ON d.id = r.decided_by
          WHERE r.organization_id = $1 AND r.invoice_id IS NULL
            AND ($2::text IS NULL OR r.status = $2)
          ORDER BY (r.status = 'awaiting_approval') DESC, r.created_at DESC
          LIMIT 100",
    )
    .bind(access.organization_id)
    .bind(status)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| OrganizationRefund {
            requested_by_you: r.requested_by == Some(access.user_id),
            refund: r.refund.into(),
            project_id: r.project_id,
            environment: r.environment,
            payment_description: r.description,
            payer: r.payer,
        })
        .collect())
}

/// Approve or reject a refund that is awaiting approval.
#[derive(Debug, Clone, Copy, Deserialize, utoipa::ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RefundDecision {
    Approve,
    Reject,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct RefundDecisionInput {
    pub decision: RefundDecision,
}

/// A second owner or admin approves (sends) or rejects (returns the money
/// set aside) a refund awaiting approval. The person who asked can't approve
/// it, but can reject (cancel) it.
pub async fn decide_refund(
    pool: &PgPool,
    access: &MembershipAccess,
    refund_id: Uuid,
    input: RefundDecisionInput,
    ctx: &RequestContext,
) -> Result<Refund> {
    access.require(Permission::RefundsManage)?;
    let row: Option<(String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT status, requested_by, invoice_id FROM refunds WHERE id = $1 AND organization_id = $2",
    )
    .bind(refund_id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?;
    let (status, requested_by, invoice_id) = row.ok_or(Error::NotFound("refund"))?;
    if invoice_id.is_some() || status != "awaiting_approval" {
        return Err(Error::Conflict(
            "this refund isn't waiting for approval".into(),
        ));
    }
    match input.decision {
        RefundDecision::Approve => {
            if requested_by == Some(access.user_id) {
                return Err(Error::PreconditionFailed(
                    "another owner or admin must approve a refund you asked for".into(),
                ));
            }
            let mut tx = pool.begin().await?;
            let done = sqlx::query(
                "UPDATE refunds SET status = 'queued', decided_by = $2, decided_at = now(),
                        next_attempt_at = now()
                  WHERE id = $1 AND status = 'awaiting_approval'",
            )
            .bind(refund_id)
            .bind(access.user_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if done == 0 {
                return Err(Error::Conflict(
                    "the refund changed; reload and try again".into(),
                ));
            }
            kivanta_audit::record(
                &mut *tx,
                &AuditEvent::by_user(access.user_id, actions::REFUND_APPROVED)
                    .context(ctx)
                    .organization(access.organization_id)
                    .target("refund", refund_id),
            )
            .await?;
            tx.commit().await?;
        }
        RefundDecision::Reject => {
            if !finish(
                pool,
                refund_id,
                Outcome::Rejected,
                None,
                Some("Not approved"),
                Some((access.user_id, ctx)),
            )
            .await?
            {
                return Err(Error::Conflict(
                    "the refund changed; reload and try again".into(),
                ));
            }
        }
    }
    one(pool, refund_id).await
}

/// What the "refund waiting for approval" email says, and who gets it.
#[derive(Debug, Clone)]
pub struct ApprovalEmail {
    pub organization_name: String,
    /// `business` or `developer`.
    pub organization_kind: String,
    pub project_name: Option<String>,
    pub environment: Environment,
    pub amount_minor: i64,
    /// Masked, e.g. `256*******456`.
    pub payer: String,
    pub payment_description: String,
    /// `None` when asked with an API key.
    pub requested_by_name: Option<String>,
    pub reason: Option<String>,
    /// (email, full name) of every active owner or admin except the requester.
    pub recipients: Vec<(String, String)>,
}

/// `None` once the refund no longer awaits approval (nothing to send).
pub async fn approval_email(pool: &PgPool, refund_id: Uuid) -> Result<Option<ApprovalEmail>> {
    type Row = (
        Uuid,
        String,
        String,
        Option<String>,
        Environment,
        i64,
        String,
        String,
        Option<Uuid>,
        Option<String>,
        Option<String>,
    );
    let row: Option<Row> = sqlx::query_as(
        "SELECT o.id, o.name, o.kind, pr.name, r.environment, r.amount_minor,
                '256*******' || right(r.msisdn, 3), p.description, r.requested_by, u.full_name,
                r.reason
           FROM refunds r
           JOIN organizations o ON o.id = r.organization_id
           JOIN payments p ON p.id = r.payment_id
           LEFT JOIN projects pr ON pr.id = p.project_id
           LEFT JOIN users u ON u.id = r.requested_by
          WHERE r.id = $1 AND r.status = 'awaiting_approval'",
    )
    .bind(refund_id)
    .fetch_optional(pool)
    .await?;
    let Some((
        organization_id,
        organization_name,
        organization_kind,
        project_name,
        environment,
        amount_minor,
        payer,
        payment_description,
        requested_by,
        requested_by_name,
        reason,
    )) = row
    else {
        return Ok(None);
    };
    let recipients = sqlx::query_as(&format!(
        "SELECT DISTINCT u.email, u.full_name FROM organization_members m
           JOIN users u ON u.id = m.user_id
           JOIN role_permissions rp ON rp.role_id = m.role_id
          WHERE m.organization_id = $1 AND m.status = 'active' AND u.status = 'active'
            AND rp.permission_key = 'refunds.manage' AND m.user_id IS DISTINCT FROM $2
            AND {}
          ORDER BY u.email",
        kivanta_identity::notification_prefs::email_allowed_sql(
            "u.id",
            kivanta_identity::notification_prefs::NotificationCategory::RefundApprovals,
        )
    ))
    .bind(organization_id)
    .bind(requested_by)
    .fetch_all(pool)
    .await?;
    Ok(Some(ApprovalEmail {
        organization_name,
        organization_kind,
        project_name,
        environment,
        amount_minor,
        payer,
        payment_description,
        requested_by_name,
        reason,
        recipients,
    }))
}

// ---- Control ------------------------------------------------------------------------

/// A refund as staff see it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ControlRefund {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub organization_name: String,
    pub environment: Environment,
    pub payment_id: Uuid,
    /// Set for refunds of a payment made after its invoice was voided.
    pub invoice_id: Option<Uuid>,
    /// Shown as `INV-0001`.
    pub invoice_number: Option<i32>,
    /// Masked, e.g. `256*******456`.
    pub msisdn: String,
    pub amount_minor: i64,
    pub mtn_fee_minor: i64,
    /// `awaiting_approval`, `queued`, `submitted`, `succeeded`, `failed`,
    /// `review` or `rejected`.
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
                r.payment_id, r.invoice_id, i.number AS invoice_number,
                '256*******' || right(r.msisdn, 3) AS msisdn,
                r.amount_minor, r.mtn_fee_minor, r.status, r.attempts, r.provider_reference,
                r.failure_reason, COALESCE(u.full_name, 'API key') AS requested_by_name,
                r.created_at, r.completed_at
           FROM refunds r
           JOIN organizations o ON o.id = r.organization_id
           LEFT JOIN invoices i ON i.id = r.invoice_id
           LEFT JOIN users u ON u.id = r.requested_by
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
