//! Business reports: daily totals and a CSV export. Dates are Kampala dates.

use chrono::{DateTime, NaiveDate, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::{Error, Result};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::{PaymentStatus, business::business_environment, plan_limits::Limit};

const MAX_DAYS: i64 = 366;

#[derive(Debug, Clone, Deserialize, utoipa::IntoParams)]
pub struct ReportRange {
    /// First day, inclusive (Kampala date).
    pub from: NaiveDate,
    /// Last day, inclusive (Kampala date).
    pub to: NaiveDate,
}

impl ReportRange {
    fn validate(&self) -> Result<()> {
        let days = (self.to - self.from).num_days();
        if days < 0 {
            return Err(Error::validation("from", "must be on or before `to`"));
        }
        if days >= MAX_DAYS {
            return Err(Error::validation("to", "a report covers at most 366 days"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DailyTotal {
    pub date: NaiveDate,
    pub succeeded_count: i64,
    /// Sum of succeeded payments, UGX.
    pub collected_minor: i64,
    pub failed_count: i64,
    pub expired_count: i64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct DailyReport {
    /// Test (sandbox) until the business is verified.
    pub environment: Environment,
    /// Every day of the range, including days without payments.
    pub days: Vec<DailyTotal>,
}

async fn environment(pool: &PgPool, access: &MembershipAccess) -> Result<Environment> {
    Ok(business_environment(pool, access.organization_id)
        .await
        .unwrap_or(Environment::Sandbox))
}

/// Refuses a range reaching further back than the plan allows.
async fn window(
    pool: &PgPool,
    access: &MembershipAccess,
    range: &ReportRange,
    limit: Limit,
) -> Result<()> {
    crate::plan_limits::ensure_window(
        &mut *pool.acquire().await?,
        access.organization_id,
        limit,
        range.from,
        crate::billing::kampala_today(),
    )
    .await
}

pub async fn daily(
    pool: &PgPool,
    access: &MembershipAccess,
    range: &ReportRange,
) -> Result<DailyReport> {
    access.require(Permission::TransactionsRead)?;
    range.validate()?;
    window(pool, access, range, Limit::ReportHistoryDays).await?;
    let environment = environment(pool, access).await?;
    let days = sqlx::query_as::<_, DailyTotal>(
        "WITH days AS (SELECT generate_series($3::date, $4::date, interval '1 day')::date AS date),
              p AS (
                SELECT (created_at AT TIME ZONE 'Africa/Kampala')::date AS date, status, amount_minor
                  FROM payments
                 WHERE organization_id = $1 AND project_id IS NULL AND source NOT IN ('bundle', 'billing') AND environment = $2
                   AND created_at >= ($3::date::timestamp AT TIME ZONE 'Africa/Kampala')
                   AND created_at < (($4::date + 1)::timestamp AT TIME ZONE 'Africa/Kampala'))
         SELECT days.date,
                COUNT(p.*) FILTER (WHERE p.status = 'succeeded') AS succeeded_count,
                COALESCE(SUM(p.amount_minor) FILTER (WHERE p.status = 'succeeded'), 0)::bigint AS collected_minor,
                COUNT(p.*) FILTER (WHERE p.status = 'failed') AS failed_count,
                COUNT(p.*) FILTER (WHERE p.status = 'expired') AS expired_count
           FROM days LEFT JOIN p ON p.date = days.date
          GROUP BY days.date ORDER BY days.date",
    )
    .bind(access.organization_id)
    .bind(environment)
    .bind(range.from)
    .bind(range.to)
    .fetch_all(pool)
    .await?;
    Ok(DailyReport { environment, days })
}

#[derive(sqlx::FromRow)]
struct CsvRow {
    created_at: DateTime<Utc>,
    id: uuid::Uuid,
    description: String,
    payer_msisdn: String,
    amount_minor: i64,
    status: PaymentStatus,
    source: String,
    branch: Option<String>,
    provider_reference: Option<String>,
    failure_reason: Option<String>,
}

/// Quotes a CSV cell and defuses spreadsheet formulas (`=`, `+`, `-`, `@`).
fn cell(value: &str) -> String {
    let defused = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    format!("\"{}\"", defused.replace('"', "\"\""))
}

/// All payments in the range as CSV. Payer numbers are masked.
pub async fn transactions_csv(
    pool: &PgPool,
    access: &MembershipAccess,
    range: &ReportRange,
) -> Result<String> {
    access.require(Permission::TransactionsRead)?;
    range.validate()?;
    window(pool, access, range, Limit::CsvExportDays).await?;
    let environment = environment(pool, access).await?;
    let rows = sqlx::query_as::<_, CsvRow>(
        "SELECT p.created_at, p.id, p.description, p.payer_msisdn, p.amount_minor, p.status,
                p.source, b.name AS branch, p.provider_reference, p.failure_reason
           FROM payments p LEFT JOIN branches b ON b.id = p.branch_id
          WHERE p.organization_id = $1 AND p.project_id IS NULL AND p.source NOT IN ('bundle', 'billing') AND p.environment = $2
            AND p.created_at >= ($3::date::timestamp AT TIME ZONE 'Africa/Kampala')
            AND p.created_at < (($4::date + 1)::timestamp AT TIME ZONE 'Africa/Kampala')
          ORDER BY p.created_at",
    )
    .bind(access.organization_id)
    .bind(environment)
    .bind(range.from)
    .bind(range.to)
    .fetch_all(pool)
    .await?;
    let mut out = String::from(
        "created_at,payment_id,description,payer,amount_ugx,status,via,branch,provider_reference,failure_reason\r\n",
    );
    for r in rows {
        let payer = format!(
            "256*******{}",
            &r.payer_msisdn[r.payer_msisdn.len().saturating_sub(3)..]
        );
        let fields = [
            r.created_at.to_rfc3339(),
            r.id.to_string(),
            r.description,
            payer,
            r.amount_minor.to_string(),
            r.status.to_string(),
            r.source,
            r.branch.unwrap_or_default(),
            r.provider_reference.unwrap_or_default(),
            r.failure_reason.unwrap_or_default(),
        ];
        out.push_str(&fields.iter().map(|f| cell(f)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::cell;

    #[test]
    fn csv_cells_are_quoted_and_formulas_defused() {
        assert_eq!(cell("Sugar"), "\"Sugar\"");
        assert_eq!(cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(cell("-5"), "\"'-5\"");
    }
}
