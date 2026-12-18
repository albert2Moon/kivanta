//! Risk signals on payments, found by the worker and reviewed by staff.
//!
//! Rules and thresholds come from `config/risk-rules.json`. A flag never
//! blocks or changes a payment; staff decide what to do (for example suspend
//! an organisation from Control → Organisations). Each signal is raised once:
//! flags carry a dedupe key per rule, subject and time window.

use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CountRule {
    pub count: i64,
    pub window_minutes: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AmountRule {
    pub amount_minor: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SpikeRule {
    pub multiple: i64,
    pub min_amount_minor: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RiskRules {
    /// Failed or expired payments from one payer within the window.
    pub repeated_failures: CountRule,
    /// Payment requests to one payer within the window.
    pub prompt_flooding: CountRule,
    /// One live payment at or above this amount.
    pub large_payment: AmountRule,
    /// A business's live takings today above `multiple` × its 30-day daily
    /// average, and above `min_amount_minor`.
    pub volume_spike: SpikeRule,
}

pub fn rules() -> &'static RiskRules {
    static RULES: OnceLock<RiskRules> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../config/risk-rules.json"))
            .expect("config/risk-rules.json is invalid")
    })
}

text_enum! {
    pub enum RiskRule {
        RepeatedFailures => "repeated_failures",
        PromptFlooding => "prompt_flooding",
        LargePayment => "large_payment",
        VolumeSpike => "volume_spike",
    }
}

text_enum! {
    pub enum FlagStatus {
        Open => "open",
        Dismissed => "dismissed",
        Confirmed => "confirmed",
    }
}

/// Runs every rule once. Returns how many new flags were raised.
pub async fn scan(pool: &PgPool) -> Result<u64> {
    let r = rules();
    let mut raised = 0;
    // Payer rules: one flag per payer, environment and window bucket.
    for (rule, statuses, cfg, label) in [
        (
            RiskRule::RepeatedFailures,
            "status IN ('failed', 'expired') AND updated_at",
            &r.repeated_failures,
            "failed or expired payments",
        ),
        (
            RiskRule::PromptFlooding,
            "created_at",
            &r.prompt_flooding,
            "payment requests",
        ),
    ] {
        let done = sqlx::query(&format!(
            "INSERT INTO risk_flags (id, rule, dedupe_key, organization_id, payer, environment, summary, details)
             SELECT gen_random_uuid(), $1,
                    $1 || ':' || payer_msisdn || ':' || environment || ':'
                       || floor(extract(epoch FROM now()) / ($3 * 60))::bigint,
                    CASE WHEN COUNT(DISTINCT organization_id) = 1 THEN MIN(organization_id::text)::uuid END,
                    '256*******' || right(payer_msisdn, 3), environment,
                    COUNT(*) || ' {label} from one number in ' || $3 || ' minutes',
                    jsonb_build_object('count', COUNT(*), 'window_minutes', $3,
                                       'organizations', COUNT(DISTINCT organization_id))
               FROM payments
              WHERE {statuses} > now() - make_interval(mins => $3::int)
                AND source NOT IN ('bundle', 'billing')
              GROUP BY payer_msisdn, environment
             HAVING COUNT(*) >= $2
             ON CONFLICT (dedupe_key) DO NOTHING"
        ))
        .bind(rule)
        .bind(cfg.count)
        .bind(cfg.window_minutes)
        .execute(pool)
        .await?;
        raised += done.rows_affected();
    }
    let done = sqlx::query(
        "INSERT INTO risk_flags (id, rule, dedupe_key, organization_id, payment_id, payer, environment, summary, details)
         SELECT gen_random_uuid(), 'large_payment', 'large_payment:' || id, organization_id, id,
                '256*******' || right(payer_msisdn, 3), environment,
                'Payment of UGX ' || to_char(amount_minor, 'FM999,999,999,999'),
                jsonb_build_object('amount_minor', amount_minor, 'status', status, 'source', source)
           FROM payments
          WHERE environment = 'live' AND amount_minor >= $1
            AND created_at > now() - interval '1 day'
            AND source NOT IN ('bundle', 'billing')
         ON CONFLICT (dedupe_key) DO NOTHING",
    )
    .bind(r.large_payment.amount_minor)
    .execute(pool)
    .await?;
    raised += done.rows_affected();
    let done = sqlx::query(
        "WITH today AS (SELECT (now() AT TIME ZONE 'Africa/Kampala')::date AS d),
              totals AS (
                SELECT organization_id,
                       COALESCE(SUM(amount_minor) FILTER (
                           WHERE (completed_at AT TIME ZONE 'Africa/Kampala')::date = (SELECT d FROM today)), 0) AS today_minor,
                       COALESCE(SUM(amount_minor) FILTER (
                           WHERE (completed_at AT TIME ZONE 'Africa/Kampala')::date < (SELECT d FROM today)), 0) / 30.0 AS avg_minor
                  FROM payments
                 WHERE environment = 'live' AND status = 'succeeded'
                   AND source NOT IN ('bundle', 'billing')
                   AND completed_at > now() - interval '31 days'
                 GROUP BY organization_id)
         INSERT INTO risk_flags (id, rule, dedupe_key, organization_id, environment, summary, details)
         SELECT gen_random_uuid(), 'volume_spike',
                'volume_spike:' || organization_id || ':' || (SELECT d FROM today),
                organization_id, 'live',
                'Collected UGX ' || to_char(today_minor, 'FM999,999,999,999') || ' today, against a daily average of UGX '
                    || to_char(round(avg_minor), 'FM999,999,999,999'),
                jsonb_build_object('today_minor', today_minor, 'average_minor', round(avg_minor))
           FROM totals
          WHERE today_minor >= $2 AND today_minor > avg_minor * $1
         ON CONFLICT (dedupe_key) DO NOTHING",
    )
    .bind(r.volume_spike.multiple as f64)
    .bind(r.volume_spike.min_amount_minor)
    .execute(pool)
    .await?;
    raised += done.rows_affected();
    Ok(raised)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RiskFlag {
    pub id: Uuid,
    pub rule: RiskRule,
    pub organization_id: Option<Uuid>,
    pub organization_name: Option<String>,
    pub payment_id: Option<Uuid>,
    /// Masked.
    pub payer: Option<String>,
    pub environment: Environment,
    pub summary: String,
    #[schema(value_type = Object)]
    pub details: serde_json::Value,
    pub status: FlagStatus,
    pub reviewed_by_name: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub review_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RiskOverview {
    pub rules: RiskRules,
    pub open: i64,
    pub flags: Vec<RiskFlag>,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct RiskFilter {
    /// Default `open`.
    pub status: Option<FlagStatus>,
    pub environment: Option<Environment>,
}

pub async fn overview(pool: &PgPool, filter: &RiskFilter) -> Result<RiskOverview> {
    let open: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM risk_flags WHERE status = 'open'")
        .fetch_one(pool)
        .await?;
    let flags = sqlx::query_as(
        "SELECT f.id, f.rule, f.organization_id, o.name AS organization_name, f.payment_id,
                f.payer, f.environment, f.summary, f.details, f.status,
                u.full_name AS reviewed_by_name, f.reviewed_at, f.review_note, f.created_at
           FROM risk_flags f
      LEFT JOIN organizations o ON o.id = f.organization_id
      LEFT JOIN users u ON u.id = f.reviewed_by
          WHERE f.status = $1 AND ($2::text IS NULL OR f.environment = $2)
          ORDER BY f.created_at DESC LIMIT 200",
    )
    .bind(filter.status.unwrap_or(FlagStatus::Open))
    .bind(filter.environment)
    .fetch_all(pool)
    .await?;
    Ok(RiskOverview {
        rules: rules().clone(),
        open,
        flags,
    })
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ReviewInput {
    /// `dismissed` (not a problem) or `confirmed` (a real problem, acted on).
    pub decision: FlagStatus,
    /// What was found or done; 3–500 characters.
    pub note: String,
}

pub async fn review(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    input: ReviewInput,
    ctx: &RequestContext,
) -> Result<()> {
    if input.decision == FlagStatus::Open {
        return Err(Error::validation(
            "decision",
            "choose dismissed or confirmed",
        ));
    }
    let note = input.note.trim();
    if !(3..=500).contains(&note.chars().count()) {
        return Err(Error::validation("note", "must be 3 to 500 characters"));
    }
    let org: Option<Option<Uuid>> = sqlx::query_scalar(
        "UPDATE risk_flags SET status = $2, review_note = $3, reviewed_by = $4, reviewed_at = now()
          WHERE id = $1 AND status = 'open' RETURNING organization_id",
    )
    .bind(id)
    .bind(input.decision)
    .bind(note)
    .bind(staff_id)
    .fetch_optional(pool)
    .await?;
    let Some(organization_id) = org else {
        return Err(Error::Conflict(
            "this flag has already been reviewed".into(),
        ));
    };
    let mut event = AuditEvent::by_user(staff_id, actions::RISK_FLAG_REVIEWED)
        .target("risk_flag", id)
        .context(ctx)
        .metadata(json!({ "decision": input.decision }));
    if let Some(org) = organization_id {
        event = event.organization(org);
    }
    kivanta_audit::record(pool, &event).await?;
    Ok(())
}
