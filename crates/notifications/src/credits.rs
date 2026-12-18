//! SMS and email credits: Kivanta's own product, bought in fixed bundles.
//!
//! Balances live in `credit_accounts` (one row per organisation, environment and
//! kind) and every change is written to `credit_transactions` in the same
//! transaction. A debit only succeeds while the balance covers it, so a balance
//! can never go below zero, however many messages are sent at once.

use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use kivanta_core::{Error, Result};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::CreditKind;

/// A fixed pack of credits. Prices come from `config/credit-bundles.json`.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Bundle {
    /// e.g. `sms_500`.
    pub code: String,
    pub kind: CreditKind,
    pub credits: i32,
    /// UGX, whole shillings.
    pub amount_minor: i64,
    #[serde(default = "ugx")]
    pub currency: String,
}

fn ugx() -> String {
    "UGX".into()
}

#[derive(Deserialize)]
struct BundleFile {
    bundles: Vec<Bundle>,
}

/// The bundles on sale. The file is checked when the binary is built and tested.
pub fn bundles() -> &'static [Bundle] {
    static BUNDLES: OnceLock<Vec<Bundle>> = OnceLock::new();
    BUNDLES.get_or_init(|| {
        let file: BundleFile =
            serde_json::from_str(include_str!("../../../config/credit-bundles.json"))
                .expect("config/credit-bundles.json is invalid");
        file.bundles
    })
}

pub fn bundle(code: &str) -> Option<&'static Bundle> {
    bundles().iter().find(|b| b.code == code)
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
    pub sms: i32,
    pub email: i32,
}

pub async fn balances(
    pool: &PgPool,
    organization_id: Uuid,
    environment: Environment,
) -> Result<Balances> {
    let rows: Vec<(CreditKind, i32)> = sqlx::query_as(
        "SELECT kind, balance FROM credit_accounts WHERE organization_id = $1 AND environment = $2",
    )
    .bind(organization_id)
    .bind(environment)
    .fetch_all(pool)
    .await?;
    let get = |k: CreditKind| rows.iter().find(|r| r.0 == k).map_or(0, |r| r.1);
    Ok(Balances {
        environment,
        sms: get(CreditKind::Sms),
        email: get(CreditKind::Email),
    })
}

/// What caused a balance change.
#[derive(Debug, Clone, Copy)]
pub enum Cause {
    Purchase(Uuid),
    Message(Uuid),
    Refund(Uuid),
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
) -> Result<()> {
    change_balance(conn, organization_id, environment, kind, delta).await?;
    record(conn, organization_id, environment, kind, delta, cause).await
}

/// Changes a balance without recording it; pair with [`record`] in the same
/// transaction (used when the record's cause is inserted in between).
pub async fn change_balance(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    delta: i32,
) -> Result<()> {
    if delta < 0 {
        let updated = sqlx::query(
            "UPDATE credit_accounts SET balance = balance + $4, updated_at = now()
              WHERE organization_id = $1 AND environment = $2 AND kind = $3 AND balance >= -$4",
        )
        .bind(organization_id)
        .bind(environment)
        .bind(kind)
        .bind(delta)
        .execute(&mut *conn)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(Error::PreconditionFailed(format!(
                "not enough {} credits; buy a bundle first",
                match kind {
                    CreditKind::Sms => "SMS",
                    CreditKind::Email => "email",
                }
            )));
        }
    } else {
        sqlx::query(
            "INSERT INTO credit_accounts (organization_id, environment, kind, balance)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (organization_id, environment, kind)
             DO UPDATE SET balance = credit_accounts.balance + EXCLUDED.balance, updated_at = now()",
        )
        .bind(organization_id)
        .bind(environment)
        .bind(kind)
        .bind(delta)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub async fn record(
    conn: &mut PgConnection,
    organization_id: Uuid,
    environment: Environment,
    kind: CreditKind,
    delta: i32,
    cause: Cause,
) -> Result<()> {
    let (reason, purchase_id, message_id) = match cause {
        Cause::Purchase(id) => ("purchase", Some(id), None),
        Cause::Message(id) => ("message", None, Some(id)),
        Cause::Refund(id) => ("refund", None, Some(id)),
    };
    sqlx::query(
        "INSERT INTO credit_transactions
            (id, organization_id, environment, kind, delta, reason, purchase_id, message_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(organization_id)
    .bind(environment)
    .bind(kind)
    .bind(delta)
    .bind(reason)
    .bind(purchase_id)
    .bind(message_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CreditTransaction {
    pub id: Uuid,
    pub kind: CreditKind,
    /// Positive for purchases and refunds, negative for messages.
    pub delta: i32,
    /// `purchase`, `message` or `refund`.
    pub reason: String,
    pub purchase_id: Option<Uuid>,
    pub message_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

pub async fn transactions(
    pool: &PgPool,
    organization_id: Uuid,
    environment: Environment,
) -> Result<Vec<CreditTransaction>> {
    Ok(sqlx::query_as(
        "SELECT id, kind, delta, reason, purchase_id, message_id, created_at
           FROM credit_transactions
          WHERE organization_id = $1 AND environment = $2
          ORDER BY created_at DESC LIMIT 200",
    )
    .bind(organization_id)
    .bind(environment)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundle_file_is_valid() {
        let bundles = super::bundles();
        assert!(!bundles.is_empty());
        for b in bundles {
            assert!(b.credits > 0 && b.amount_minor > 0, "{}", b.code);
            assert_eq!(b.currency, "UGX");
        }
        let mut codes: Vec<_> = bundles.iter().map(|b| &b.code).collect();
        codes.dedup();
        assert_eq!(codes.len(), bundles.len(), "bundle codes must be unique");
    }
}
