//! Closing an organisation (owners only).
//!
//! Needs the owner's password and the organisation's name typed out. Refused
//! while live money is still held, available or on its way to the payout
//! number, or while a live payment, refund or payout is unfinished, so
//! nobody is owed anything when it closes.
//!
//! Closing keeps every record (payments, refunds, payouts, invoices, audit
//! log) for the legally required period. It marks the organisation deleted,
//! which locks its dashboard and payment links, revokes its API keys and
//! cancels pending invitations and payout number changes. Owners should
//! download a data export first.

use kivanta_access::{MembershipAccess, roles};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CloseOrganizationInput {
    pub password: String,
    /// The organisation's name, typed to confirm.
    pub confirm_name: String,
}

/// What still stops an organisation from closing; empty when it can close.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ClosureCheck {
    pub blockers: Vec<String>,
}

pub async fn check(pool: &PgPool, access: &MembershipAccess) -> Result<ClosureCheck> {
    if access.role != roles::ORG_OWNER {
        return Err(Error::Forbidden);
    }
    let (owed, payments, refunds, payouts): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT
            COALESCE((SELECT SUM(amount_minor) FROM ledger_entries
                       WHERE organization_id = $1 AND environment = 'live'
                         AND account IN ('payee_pending', 'payee_available', 'payee_in_payout')), 0)::bigint,
            (SELECT count(*) FROM payments WHERE organization_id = $1 AND environment = 'live'
                AND status IN ('created', 'pending')),
            (SELECT count(*) FROM refunds WHERE organization_id = $1 AND environment = 'live'
                AND status IN ('awaiting_approval', 'queued', 'submitted', 'review')),
            (SELECT count(*) FROM payouts WHERE organization_id = $1 AND environment = 'live'
                AND status IN ('queued', 'submitted', 'review'))",
    )
    .bind(access.organization_id)
    .fetch_one(pool)
    .await?;
    let mut blockers = Vec::new();
    if owed != 0 {
        blockers.push(format!(
            "{} is still held or waiting to be paid out. Pay out the balance first (held money becomes available after the holding period).",
            crate::payouts::ugx(owed)
        ));
    }
    let plural = |n: i64, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    if payments > 0 {
        blockers.push(format!(
            "{} still waiting for the payer. Wait for them to finish or expire.",
            plural(payments, "payment is", "payments are")
        ));
    }
    if refunds > 0 {
        blockers.push(format!(
            "{} not finished. Approve, reject or wait for them first.",
            plural(refunds, "refund is", "refunds are")
        ));
    }
    if payouts > 0 {
        blockers.push(format!(
            "{} still on the way. Wait for them to finish.",
            plural(payouts, "payout is", "payouts are")
        ));
    }
    Ok(ClosureCheck { blockers })
}

pub async fn close(
    pool: &PgPool,
    access: &MembershipAccess,
    input: &CloseOrganizationInput,
    ctx: &RequestContext,
) -> Result<()> {
    let blockers = check(pool, access).await?.blockers;
    let (name, hash): (String, String) = sqlx::query_as(
        "SELECT o.name, u.password_hash FROM organizations o, users u
          WHERE o.id = $1 AND o.deleted_at IS NULL AND u.id = $2",
    )
    .bind(access.organization_id)
    .bind(access.user_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("organization"))?;
    if !kivanta_identity::password::verify_password(&input.password, &hash) {
        return Err(Error::validation("password", "that password isn't right"));
    }
    if input.confirm_name.trim().to_lowercase() != name.trim().to_lowercase() {
        return Err(Error::validation(
            "confirm_name",
            format!("type {name} exactly to confirm"),
        ));
    }
    if let Some(first) = blockers.first() {
        return Err(Error::PreconditionFailed(first.clone()));
    }
    let org = access.organization_id;
    let mut tx = pool.begin().await?;
    let closed = sqlx::query(
        "UPDATE organizations SET deleted_at = now(), closed_by = $2
          WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(org)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if closed == 0 {
        return Err(Error::NotFound("organization"));
    }
    let keys = sqlx::query(
        "UPDATE api_credentials SET revoked_at = now() WHERE organization_id = $1 AND revoked_at IS NULL",
    )
    .bind(org)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    for sql in [
        "UPDATE organization_invitations SET status = 'revoked' WHERE organization_id = $1 AND status = 'pending'",
        "UPDATE payout_accounts SET status = 'cancelled' WHERE organization_id = $1 AND status = 'pending'",
    ] {
        sqlx::query(sql).bind(org).execute(&mut *tx).await?;
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::ORGANIZATION_CLOSED)
            .organization(org)
            .target("organization", org)
            .context(ctx)
            .metadata(json!({ "name": name, "api_keys_revoked": keys })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
