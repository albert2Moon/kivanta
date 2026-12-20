//! SMS and email credits: Kivanta's own product, bought in fixed bundles.
//!
//! Balances live in `credit_accounts` (one row per organisation, environment and
//! kind) and every change is written to `credit_transactions` in the same
//! transaction. A debit only succeeds while the balance covers it, so a balance
//! can never go below zero, however many messages are sent at once.

use chrono::{DateTime, Utc};
use kivanta_core::{Error, Result};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::CreditKind;

/// A fixed pack of credits. Staff set bundles and prices in Control.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Bundle {
    /// e.g. `sms_500`.
    pub code: String,
    pub kind: CreditKind,
    pub credits: i32,
    /// UGX, whole shillings.
    pub amount_minor: i64,
    pub currency: String,
    /// On sale. Bundles are turned off rather than deleted.
    pub active: bool,
}

const BUNDLE_COLUMNS: &str = "code, kind, credits, amount_minor, currency, active";

/// The bundles on sale (or, with `include_inactive`, all of them), SMS first,
/// cheapest first.
pub async fn bundles(pool: &PgPool, include_inactive: bool) -> Result<Vec<Bundle>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {BUNDLE_COLUMNS} FROM credit_bundles WHERE active OR $1
          ORDER BY kind DESC, amount_minor, code"
    ))
    .bind(include_inactive)
    .fetch_all(pool)
    .await?)
}

/// A bundle that is on sale.
pub async fn bundle(pool: &PgPool, code: &str) -> Result<Option<Bundle>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {BUNDLE_COLUMNS} FROM credit_bundles WHERE code = $1 AND active"
    ))
    .bind(code)
    .fetch_optional(pool)
    .await?)
}

/// The environment an organisation's credits and dashboard messages use: test
/// mode until Kivanta has verified it.
pub async fn organization_environment(pool: &PgPool, organization_id: Uuid) -> Result<Environment> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT status, verification_status FROM organizations
          WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    let (status, verification) = row.ok_or(Error::NotFound("organization"))?;
    if status != "active" {
        return Err(Error::PreconditionFailed(
            "this organisation is suspended".into(),
        ));
    }
    Ok(if verification == "verified" {
        Environment::Live
    } else {
        Environment::Sandbox
    })
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Balances {
    pub environment: Environment,
    /// Total SMS credits, included ones among them.
    pub sms: i32,
    /// SMS credits included with the plan this month; used first, gone at month end.
    pub sms_included: i32,
    pub email: i32,
}

pub async fn balances(
    pool: &PgPool,
    organization_id: Uuid,
    environment: Environment,
) -> Result<Balances> {
    let rows: Vec<(CreditKind, i32, i32)> = sqlx::query_as(
        "SELECT kind, balance, included FROM credit_accounts WHERE organization_id = $1 AND environment = $2",
    )
    .bind(organization_id)
    .bind(environment)
    .fetch_all(pool)
    .await?;
    let get = |k: CreditKind| rows.iter().find(|r| r.0 == k).map_or(0, |r| r.1);
    Ok(Balances {
        environment,
        sms: get(CreditKind::Sms),
        sms_included: rows
            .iter()
            .find(|r| r.0 == CreditKind::Sms)
            .map_or(0, |r| r.2),
        email: get(CreditKind::Email),
    })
}

/// What caused a balance change.
#[derive(Debug, Clone, Copy)]
pub enum Cause {
    Purchase(Uuid),
    Message(Uuid),
    Refund(Uuid),
    /// Credits moved between the organisation and a project's pool. Recorded
    /// on both sides: the project is the counterpart on the organisation side.
    Allocate {
        project_id: Uuid,
    },
    Return {
        project_id: Uuid,
    },
    /// The credits included with the plan for a new period.
    IncludedGrant,
    /// Included credits left at the end of their period.
    IncludedExpiry,
}

/// Which balance a change applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pool {
    /// The organisation's shared credits.
    Organization,
    /// Credits set aside for one project.
    Project(Uuid),
}

/// The pool a message from `project_id` uses: the project's own pool when it
/// has one for this kind, otherwise the organisation's credits.
pub async fn pool_for(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    environment: Environment,
    kind: CreditKind,
) -> Result<Pool> {
    let Some(project_id) = project_id else {
        return Ok(Pool::Organization);
    };
    let has: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM project_credit_accounts
          WHERE project_id = $1 AND environment = $2 AND kind = $3)",
    )
    .bind(project_id)
    .bind(environment)
    .bind(kind)
    .fetch_one(&mut *conn)
    .await?;
    Ok(if has {
        Pool::Project(project_id)
    } else {
        Pool::Organization
    })
}

fn kind_name(kind: CreditKind) -> &'static str {
    match kind {
        CreditKind::Sms => "SMS",
        CreditKind::Email => "email",
    }
}

/// How a change treats the organisation's included plan credits.
#[derive(Debug, Clone, Copy)]
enum Included {
    /// A message: included credits are used before purchased ones.
    Spend,
    /// Credits going back to the included part (a refund in the same period).
    Restore(i32),
    /// Purchased credits only (purchases, project allocations).
    Untouched,
}

/// Adds (`delta > 0`) or removes (`delta < 0`) credits and records why.
/// A removal larger than the balance fails with [`Error::PreconditionFailed`].
pub async fn apply(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    delta: i32,
    cause: Cause,
    pool: Pool,
) -> Result<()> {
    let mode = match (cause, pool) {
        (Cause::Message(_), Pool::Organization) if delta < 0 => Included::Spend,
        (Cause::Refund(message_id), Pool::Organization) => {
            Included::Restore(refundable_included(conn, message_id).await?.min(delta))
        }
        _ => Included::Untouched,
    };
    let included = change(conn, organization_id, environment, kind, delta, pool, mode).await?;
    record_included(
        conn,
        organization_id,
        environment,
        kind,
        delta,
        included,
        cause,
        pool,
    )
    .await
}

/// The included credits a message used, if no new period has started since,
/// so a refund can give them back as included (they would have expired anyway).
async fn refundable_included(conn: &mut PgConnection, message_id: Uuid) -> Result<i32> {
    let used: Option<i32> = sqlx::query_scalar(
        "SELECT -t.included_delta FROM credit_transactions t
          WHERE t.message_id = $1 AND t.reason = 'message' AND t.included_delta < 0
            AND NOT EXISTS (
                SELECT 1 FROM credit_transactions g
                 WHERE g.organization_id = t.organization_id AND g.environment = t.environment
                   AND g.kind = t.kind AND g.reason IN ('included_grant', 'included_expiry')
                   AND g.id > t.id)",
    )
    .bind(message_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(used.unwrap_or(0).max(0))
}

/// Changes a balance for a message without recording it; pair with
/// [`record_included`] in the same transaction (used when the record's cause is
/// inserted in between). Returns how much of the change came from the
/// organisation's included plan credits.
pub async fn change_balance(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    delta: i32,
    pool: Pool,
) -> Result<i32> {
    let mode = if delta < 0 {
        Included::Spend
    } else {
        Included::Untouched
    };
    change(conn, organization_id, environment, kind, delta, pool, mode).await
}

/// Adding to a project pool creates it.
async fn change(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    delta: i32,
    pool: Pool,
    mode: Included,
) -> Result<i32> {
    match (pool, delta < 0) {
        (Pool::Organization, true) => {
            let spend = matches!(mode, Included::Spend);
            let changed: Option<i32> = sqlx::query_scalar(
                "WITH old AS (
                    SELECT included FROM credit_accounts
                     WHERE organization_id = $1 AND environment = $2 AND kind = $3 FOR UPDATE)
                 UPDATE credit_accounts c
                    SET balance = c.balance + $4,
                        included = CASE WHEN $5 THEN GREATEST(c.included + $4, 0) ELSE c.included END,
                        updated_at = now()
                   FROM old
                  WHERE c.organization_id = $1 AND c.environment = $2 AND c.kind = $3
                    AND c.balance + $4 >= CASE WHEN $5 THEN 0 ELSE c.included END
              RETURNING c.included - old.included",
            )
            .bind(organization_id)
            .bind(environment)
            .bind(kind)
            .bind(delta)
            .bind(spend)
            .fetch_optional(&mut *conn)
            .await?;
            match changed {
                Some(included) => Ok(included),
                None if spend => Err(Error::PreconditionFailed(format!(
                    "not enough {} credits; buy a bundle first",
                    kind_name(kind)
                ))),
                None => Err(Error::PreconditionFailed(format!(
                    "not enough purchased {} credits; credits included with your plan stay with the organisation",
                    kind_name(kind)
                ))),
            }
        }
        (Pool::Organization, false) => {
            let back = match mode {
                Included::Restore(n) => n.clamp(0, delta),
                _ => 0,
            };
            sqlx::query(
                "INSERT INTO credit_accounts (organization_id, environment, kind, balance, included)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (organization_id, environment, kind)
                 DO UPDATE SET balance = credit_accounts.balance + EXCLUDED.balance,
                               included = credit_accounts.included + EXCLUDED.included,
                               updated_at = now()",
            )
            .bind(organization_id)
            .bind(environment)
            .bind(kind)
            .bind(delta)
            .bind(back)
            .execute(&mut *conn)
            .await?;
            Ok(back)
        }
        (Pool::Project(project_id), true) => {
            let updated = sqlx::query(
                "UPDATE project_credit_accounts SET balance = balance + $4, updated_at = now()
                  WHERE project_id = $1 AND environment = $2 AND kind = $3 AND balance >= -$4",
            )
            .bind(project_id)
            .bind(environment)
            .bind(kind)
            .bind(delta)
            .execute(&mut *conn)
            .await?;
            if updated.rows_affected() == 0 {
                return Err(Error::PreconditionFailed(format!(
                    "not enough {} credits allocated to this project",
                    kind_name(kind)
                )));
            }
            Ok(0)
        }
        (Pool::Project(project_id), false) => {
            sqlx::query(
                "INSERT INTO project_credit_accounts (project_id, organization_id, environment, kind, balance)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (project_id, environment, kind)
                 DO UPDATE SET balance = project_credit_accounts.balance + EXCLUDED.balance,
                               updated_at = now()",
            )
            .bind(project_id)
            .bind(organization_id)
            .bind(environment)
            .bind(kind)
            .bind(delta)
            .execute(&mut *conn)
            .await?;
            Ok(0)
        }
    }
}

pub async fn record(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    delta: i32,
    cause: Cause,
    pool: Pool,
) -> Result<()> {
    record_included(
        conn,
        organization_id,
        environment,
        kind,
        delta,
        0,
        cause,
        pool,
    )
    .await
}

/// Records a change, with how much of it was included plan credits.
#[allow(clippy::too_many_arguments)]
pub async fn record_included(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    delta: i32,
    included_delta: i32,
    cause: Cause,
    pool: Pool,
) -> Result<()> {
    let (reason, purchase_id, message_id, related) = match cause {
        Cause::Purchase(id) => ("purchase", Some(id), None, None),
        Cause::Message(id) => ("message", None, Some(id), None),
        Cause::Refund(id) => ("refund", None, Some(id), None),
        Cause::Allocate { project_id } => ("allocate", None, None, Some(project_id)),
        Cause::Return { project_id } => ("return", None, None, Some(project_id)),
        Cause::IncludedGrant => ("included_grant", None, None, None),
        Cause::IncludedExpiry => ("included_expiry", None, None, None),
    };
    let project_id = match pool {
        Pool::Organization => None,
        Pool::Project(id) => Some(id),
    };
    // On a project's own side the project is already in project_id.
    let related = if project_id.is_some() { None } else { related };
    sqlx::query(
        "INSERT INTO credit_transactions
            (id, organization_id, environment, kind, delta, reason, purchase_id, message_id,
             project_id, related_project_id, included_delta)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(Uuid::now_v7())
    .bind(organization_id)
    .bind(environment)
    .bind(kind)
    .bind(delta)
    .bind(reason)
    .bind(purchase_id)
    .bind(message_id)
    .bind(project_id)
    .bind(related)
    .bind(included_delta)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Starts a new period of included credits: removes whatever is left of the
/// last period's (they don't roll over) and grants `amount` for `period`.
/// Does nothing if `period` was already granted. Returns whether it ran.
pub async fn grant_included(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    amount: i32,
    period: chrono::NaiveDate,
) -> Result<bool> {
    sqlx::query(
        "INSERT INTO credit_accounts (organization_id, environment, kind, balance)
         VALUES ($1, $2, $3, 0) ON CONFLICT DO NOTHING",
    )
    .bind(organization_id)
    .bind(environment)
    .bind(kind)
    .execute(&mut *conn)
    .await?;
    let (left, granted_for): (i32, Option<chrono::NaiveDate>) = sqlx::query_as(
        "SELECT included, included_period FROM credit_accounts
          WHERE organization_id = $1 AND environment = $2 AND kind = $3 FOR UPDATE",
    )
    .bind(organization_id)
    .bind(environment)
    .bind(kind)
    .fetch_one(&mut *conn)
    .await?;
    if granted_for == Some(period) {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE credit_accounts
            SET balance = balance - included + $4, included = $4, included_period = $5,
                updated_at = now()
          WHERE organization_id = $1 AND environment = $2 AND kind = $3",
    )
    .bind(organization_id)
    .bind(environment)
    .bind(kind)
    .bind(amount.max(0))
    .bind(period)
    .execute(&mut *conn)
    .await?;
    let org = Pool::Organization;
    if left > 0 {
        record_included(
            conn,
            organization_id,
            environment,
            kind,
            -left,
            -left,
            Cause::IncludedExpiry,
            org,
        )
        .await?;
    }
    if amount > 0 {
        record_included(
            conn,
            organization_id,
            environment,
            kind,
            amount,
            amount,
            Cause::IncludedGrant,
            org,
        )
        .await?;
    }
    Ok(true)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CreditTransaction {
    pub id: Uuid,
    pub kind: CreditKind,
    /// Positive for purchases and refunds, negative for messages.
    pub delta: i32,
    /// `purchase`, `message`, `refund`, `allocate` (to a project), `return` (from one),
    /// `included_grant` (credits that come with the plan) or `included_expiry`.
    pub reason: String,
    /// How much of `delta` was included plan credits.
    pub included_delta: i32,
    pub purchase_id: Option<Uuid>,
    pub message_id: Option<Uuid>,
    /// For `allocate` / `return`: the project the credits moved to or from.
    pub related_project_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

pub async fn transactions(
    pool: &PgPool,
    organization_id: Uuid,
    environment: Environment,
) -> Result<Vec<CreditTransaction>> {
    Ok(sqlx::query_as(
        "SELECT id, kind, delta, reason, included_delta, purchase_id, message_id, related_project_id, created_at
           FROM credit_transactions
          WHERE organization_id = $1 AND environment = $2 AND project_id IS NULL
          ORDER BY created_at DESC LIMIT 200",
    )
    .bind(organization_id)
    .bind(environment)
    .fetch_all(pool)
    .await?)
}
