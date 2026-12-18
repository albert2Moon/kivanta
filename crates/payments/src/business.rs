//! Payments for businesses: requested from the dashboard, listed with filters,
//! and summarised for the Home and Transactions pages.
//!
//! A business works in test mode (sandbox) until Kivanta has verified it; then
//! its payments are live.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    PaymentStatus,
    engine::{
        self, COLUMNS, CreatePaymentInput, Origin, Payment, PaymentDetail, PaymentRow,
        PaymentSource, Providers,
    },
};

/// The environment a business's payments use, and whether it may take payments.
pub(crate) async fn business_environment(
    pool: &PgPool,
    organization_id: Uuid,
) -> Result<Environment> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT kind, status, verification_status FROM organizations
          WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    let (kind, status, verification) = row.ok_or(Error::NotFound("organization"))?;
    if kind != "business" {
        return Err(Error::PreconditionFailed(
            "only businesses can request payments here; developers use the API".into(),
        ));
    }
    if status != "active" {
        return Err(Error::PreconditionFailed(
            "this business is suspended and cannot take payments".into(),
        ));
    }
    Ok(if verification == "verified" {
        Environment::Live
    } else {
        Environment::Sandbox
    })
}

/// Checks a branch belongs to the organisation and is active.
pub(crate) async fn active_branch(
    pool: &PgPool,
    organization_id: Uuid,
    branch_id: Uuid,
) -> Result<()> {
    let found: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM branches WHERE id = $1 AND organization_id = $2 AND status = 'active'",
    )
    .bind(branch_id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    found
        .map(|_| ())
        .ok_or_else(|| Error::validation("branch_id", "choose one of your active branches"))
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct RequestPaymentInput {
    /// UGX, whole shillings.
    pub amount_minor: i64,
    pub phone: String,
    pub description: String,
    pub branch_id: Option<Uuid>,
}

/// A business user asks a customer to pay. Sent to the customer's phone for approval.
pub async fn request(
    pool: &PgPool,
    providers: &Providers,
    access: &MembershipAccess,
    idempotency_key: Option<&str>,
    input: RequestPaymentInput,
    ctx: &RequestContext,
) -> Result<(Payment, bool)> {
    access.require(Permission::PaymentsCreate)?;
    let environment = business_environment(pool, access.organization_id).await?;
    if let Some(branch) = input.branch_id {
        active_branch(pool, access.organization_id, branch).await?;
    }
    let origin = Origin {
        organization_id: access.organization_id,
        environment,
        source: PaymentSource::Dashboard,
        project_id: None,
        credential_id: None,
        branch_id: input.branch_id,
        payment_link_id: None,
        created_by: Some(access.user_id),
    };
    let (payment, created) = engine::create_from(
        pool,
        providers,
        &origin,
        idempotency_key,
        CreatePaymentInput {
            amount_minor: input.amount_minor,
            currency: "UGX".into(),
            phone: input.phone,
            description: input.description,
            provider: None,
        },
    )
    .await?;
    if created {
        kivanta_audit::record(
            pool,
            &AuditEvent::by_user(access.user_id, actions::PAYMENT_REQUESTED)
                .organization(access.organization_id)
                .target("payment", payment.id)
                .context(ctx)
                .metadata(json!({ "amount_minor": payment.amount.amount_minor, "environment": payment.environment })),
        )
        .await?;
    }
    Ok((payment, created))
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct PaymentFilter {
    pub branch_id: Option<Uuid>,
    pub status: Option<PaymentStatus>,
    /// 1–100, default 50.
    pub limit: Option<i64>,
    /// Only payments created before this time (paging).
    pub before: Option<DateTime<Utc>>,
}

/// Payments of a business (dashboard and payment links), newest first.
pub async fn list(
    pool: &PgPool,
    access: &MembershipAccess,
    filter: &PaymentFilter,
) -> Result<Vec<Payment>> {
    access.require(Permission::TransactionsRead)?;
    Ok(sqlx::query_as::<_, PaymentRow>(&format!(
        "SELECT {COLUMNS} FROM payments
          WHERE organization_id = $1 AND project_id IS NULL AND source NOT IN ('bundle', 'billing')
            AND ($2::uuid IS NULL OR branch_id = $2)
            AND ($3::text IS NULL OR status = $3)
            AND ($4::timestamptz IS NULL OR created_at < $4)
          ORDER BY created_at DESC LIMIT $5"
    ))
    .bind(access.organization_id)
    .bind(filter.branch_id)
    .bind(filter.status)
    .bind(filter.before)
    .bind(filter.limit.unwrap_or(50).clamp(1, 100))
    .fetch_all(pool)
    .await?
    .iter()
    .map(PaymentRow::view)
    .collect())
}

pub async fn detail(
    pool: &PgPool,
    access: &MembershipAccess,
    payment_id: Uuid,
) -> Result<PaymentDetail> {
    access.require(Permission::TransactionsRead)?;
    let row = sqlx::query_as::<_, PaymentRow>(&format!(
        "SELECT {COLUMNS} FROM payments WHERE id = $1 AND organization_id = $2 AND project_id IS NULL AND source NOT IN ('bundle', 'billing')"
    ))
    .bind(payment_id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("payment"))?;
    engine::detail_of(pool, &row).await
}

/// Figures for the business Home and Transactions pages. "Today" is Kampala time.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PaymentSummary {
    /// The environment the figures are for: test until the business is verified.
    #[sqlx(skip)]
    pub environment: Option<Environment>,
    pub collected_today_minor: i64,
    pub succeeded_today: i64,
    pub awaiting_approval: i64,
    /// Succeeded and finished payments over the last 7 days; the rate is succeeded / finished.
    pub succeeded_7d: i64,
    pub finished_7d: i64,
}

pub async fn summary(pool: &PgPool, access: &MembershipAccess) -> Result<PaymentSummary> {
    access.require(Permission::TransactionsRead)?;
    let environment = business_environment(pool, access.organization_id)
        .await
        .ok();
    let mut summary = sqlx::query_as::<_, PaymentSummary>(
        "WITH today AS (SELECT (now() AT TIME ZONE 'Africa/Kampala')::date AS d)
         SELECT
           COALESCE(SUM(amount_minor) FILTER (WHERE status = 'succeeded'
             AND (completed_at AT TIME ZONE 'Africa/Kampala')::date = today.d), 0)::bigint AS collected_today_minor,
           COUNT(*) FILTER (WHERE status = 'succeeded'
             AND (completed_at AT TIME ZONE 'Africa/Kampala')::date = today.d) AS succeeded_today,
           COUNT(*) FILTER (WHERE status IN ('created', 'pending')) AS awaiting_approval,
           COUNT(*) FILTER (WHERE status = 'succeeded' AND created_at > now() - interval '7 days') AS succeeded_7d,
           COUNT(*) FILTER (WHERE status IN ('succeeded', 'failed', 'expired')
             AND created_at > now() - interval '7 days') AS finished_7d
         FROM payments, today
         WHERE organization_id = $1 AND project_id IS NULL AND source NOT IN ('bundle', 'billing') AND environment = $2
         GROUP BY today.d",
    )
    .bind(access.organization_id)
    .bind(environment.unwrap_or(Environment::Sandbox))
    .fetch_optional(pool)
    .await?
    .unwrap_or(PaymentSummary {
        environment: None,
        collected_today_minor: 0,
        succeeded_today: 0,
        awaiting_approval: 0,
        succeeded_7d: 0,
        finished_7d: 0,
    });
    summary.environment = environment;
    Ok(summary)
}
