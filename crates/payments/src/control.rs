//! Control (platform staff) views of payments, webhooks, messages and credits.
//! Callers must check platform permissions first. Every figure here is counted
//! from stored records; nothing is estimated.

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_projects::Environment;
use kivanta_providers::ProviderId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    PaymentStatus,
    engine::{self, COLUMNS, Payment, PaymentDetail, PaymentRow, PaymentSource},
    provider_credentials::{self, CredentialProvider, ProviderConfigs},
};

// ---- Providers -----------------------------------------------------------------

text_enum! {
    /// Where a connection's credentials come from.
    pub enum CredentialSource {
        /// Entered by a super admin in Control (stored encrypted).
        Control => "control",
        /// The server's environment file.
        Environment => "environment",
    }
}

/// One provider connection per environment. Never includes secrets.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ProviderConnection {
    /// `mtn_momo_ug`, `airtel_money_ug`, `africastalking` or `email`.
    pub provider: String,
    /// `payments`, `sms` or `email`.
    pub purpose: String,
    pub configured: bool,
    /// Which Kivanta environment it serves; `null` for email (both).
    pub environment: Option<Environment>,
    /// Set when configured.
    pub source: Option<CredentialSource>,
    /// Whether credentials can be entered in Control for this connection.
    pub editable: bool,
    /// Non-secret settings stored from Control, to prefill the form.
    pub settings: Option<serde_json::Value>,
    pub updated_at: Option<DateTime<Utc>>,
    /// Email of the staff member who last saved the credentials.
    pub updated_by: Option<String>,
    /// Non-secret details, e.g. the API host or SMTP host.
    pub detail: String,
}

/// Payment outcomes in the last 24 hours, per provider and environment.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ProviderHealth {
    pub provider: ProviderId,
    pub environment: Environment,
    pub total: i64,
    pub succeeded: i64,
    pub failed: i64,
    pub expired: i64,
    /// Still `created` or `pending`.
    pub open: i64,
    pub last_succeeded_at: Option<DateTime<Utc>>,
    pub last_failure_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ProvidersOverview {
    pub connections: Vec<ProviderConnection>,
    pub health: Vec<ProviderHealth>,
}

fn host(url: &str) -> String {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn plain(provider: &str, purpose: &str, configured: bool, detail: String) -> ProviderConnection {
    ProviderConnection {
        provider: provider.into(),
        purpose: purpose.into(),
        configured,
        environment: None,
        source: None,
        editable: false,
        settings: None,
        updated_at: None,
        updated_by: None,
        detail,
    }
}

/// Every connection: stored credentials first, then this process's environment
/// file (the API and worker share one in every deployment Kivanta ships).
async fn connections(pool: &PgPool) -> Result<Vec<ProviderConnection>> {
    let stored = provider_credentials::stored(pool).await?;
    let from_env = ProviderConfigs::from_env();
    let mut out = Vec::new();
    for provider in CredentialProvider::ALL {
        for environment in [Environment::Sandbox, Environment::Live] {
            let (code, purpose) = match provider {
                CredentialProvider::MtnMomoUg => ("mtn_momo_ug", "payments"),
                CredentialProvider::MtnMomoDisbursementUg => {
                    ("mtn_momo_disbursement_ug", "payouts")
                }
                CredentialProvider::AfricasTalking => ("africastalking", "sms"),
                CredentialProvider::AirtelMoneyUg => ("airtel_money_ug", "payments"),
            };
            let mut row = plain(code, purpose, false, String::new());
            row.environment = Some(environment);
            row.editable = true;
            let airtel_detail = |base_url: &str, pin: bool, signing: bool| {
                format!(
                    "{}{}{}",
                    host(base_url),
                    if pin { " · payout PIN set" } else { "" },
                    if signing { " · message signing" } else { "" }
                )
            };
            let env_detail = match provider {
                CredentialProvider::AirtelMoneyUg => match environment {
                    Environment::Sandbox => from_env.airtel_sandbox.as_ref(),
                    Environment::Live => from_env.airtel_live.as_ref(),
                }
                .map(|c| {
                    airtel_detail(&c.base_url, c.disbursement_pin.is_some(), c.message_signing)
                }),
                CredentialProvider::MtnMomoUg => from_env
                    .mtn(environment)
                    .map(|c| format!("{} · target {}", host(&c.base_url), c.target_environment)),
                CredentialProvider::MtnMomoDisbursementUg => from_env
                    .payouts(environment)
                    .map(|c| format!("{} · target {}", host(&c.base_url), c.target_environment)),
                CredentialProvider::AfricasTalking => from_env.sms(environment).map(|c| {
                    format!(
                        "{}{}",
                        host(&c.base_url),
                        c.sender_id
                            .as_ref()
                            .map(|s| format!(" · sender {s}"))
                            .unwrap_or_default()
                    )
                }),
            };
            if let Some(s) = stored
                .iter()
                .find(|s| s.provider == *provider && s.environment == environment)
            {
                row.configured = true;
                row.source = Some(CredentialSource::Control);
                row.settings = Some(s.settings.clone());
                row.updated_at = Some(s.updated_at);
                row.updated_by = Some(s.updated_by.clone());
                let get = |k: &str| {
                    s.settings
                        .get(k)
                        .and_then(|v| v.as_str())
                        .map(str::to_owned)
                };
                row.detail = match provider {
                    CredentialProvider::MtnMomoUg | CredentialProvider::MtnMomoDisbursementUg => {
                        format!(
                            "{} · target {}",
                            host(match environment {
                                Environment::Sandbox =>
                                    kivanta_providers::adapters::mtn::SANDBOX_BASE_URL,
                                Environment::Live =>
                                    kivanta_providers::adapters::mtn::LIVE_BASE_URL,
                            }),
                            get("target_environment").unwrap_or_default()
                        )
                    }
                    CredentialProvider::AirtelMoneyUg => airtel_detail(
                        match environment {
                            Environment::Sandbox => {
                                kivanta_providers::adapters::airtel::SANDBOX_BASE_URL
                            }
                            Environment::Live => kivanta_providers::adapters::airtel::LIVE_BASE_URL,
                        },
                        false,
                        s.settings
                            .get("message_signing")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false),
                    ),
                    CredentialProvider::AfricasTalking => format!(
                        "{}{}",
                        match environment {
                            Environment::Sandbox => "api.sandbox.africastalking.com",
                            Environment::Live => "api.africastalking.com",
                        },
                        get("sender_id")
                            .map(|s| format!(" · sender {s}"))
                            .unwrap_or_default()
                    ),
                };
            } else if let Some(detail) = env_detail {
                row.configured = true;
                row.source = Some(CredentialSource::Environment);
                row.detail = detail;
            } else {
                row.detail = "Not set".into();
            }
            out.push(row);
        }
    }
    let transport = std::env::var("EMAIL_TRANSPORT").unwrap_or_else(|_| "log".into());
    let mut email = plain(
        "email",
        "email",
        transport == "smtp",
        if transport == "smtp" {
            format!(
                "SMTP {}",
                std::env::var("SMTP_HOST").unwrap_or_else(|_| "?".into())
            )
        } else {
            "Log only: email is not delivered".into()
        },
    );
    if transport == "smtp" {
        email.source = Some(CredentialSource::Environment);
    }
    out.push(email);
    Ok(out)
}

pub async fn providers(pool: &PgPool) -> Result<ProvidersOverview> {
    let health = sqlx::query_as(
        "SELECT provider, environment,
                COUNT(*) AS total,
                COUNT(*) FILTER (WHERE status = 'succeeded') AS succeeded,
                COUNT(*) FILTER (WHERE status = 'failed') AS failed,
                COUNT(*) FILTER (WHERE status = 'expired') AS expired,
                COUNT(*) FILTER (WHERE status IN ('created', 'pending')) AS open,
                MAX(completed_at) FILTER (WHERE status = 'succeeded') AS last_succeeded_at,
                (ARRAY_AGG(failure_reason ORDER BY updated_at DESC)
                    FILTER (WHERE status = 'failed'))[1] AS last_failure_reason
           FROM payments
          WHERE created_at > now() - interval '24 hours'
          GROUP BY provider, environment
          ORDER BY provider, environment",
    )
    .fetch_all(pool)
    .await?;
    Ok(ProvidersOverview {
        connections: connections(pool).await?,
        health,
    })
}

// ---- Transactions --------------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct ControlPaymentFilter {
    pub status: Option<PaymentStatus>,
    pub environment: Option<Environment>,
    pub source: Option<PaymentSource>,
    pub organization_id: Option<Uuid>,
    /// Exact payment id or provider reference.
    pub reference: Option<String>,
    /// 1–200, default 100.
    pub limit: Option<i64>,
    pub before: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ControlPayment {
    #[serde(flatten)]
    pub payment: Payment,
    pub organization_id: Uuid,
    pub organization_name: String,
}

pub async fn payments(pool: &PgPool, filter: &ControlPaymentFilter) -> Result<Vec<ControlPayment>> {
    let reference = filter
        .reference
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty());
    let rows: Vec<PaymentRow> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM payments
          WHERE ($1::text IS NULL OR status = $1)
            AND ($2::text IS NULL OR environment = $2)
            AND ($3::text IS NULL OR source = $3)
            AND ($4::uuid IS NULL OR organization_id = $4)
            AND ($5::text IS NULL OR id::text = $5 OR provider_reference = $5)
            AND ($6::timestamptz IS NULL OR created_at < $6)
          ORDER BY created_at DESC LIMIT $7"
    ))
    .bind(filter.status)
    .bind(filter.environment)
    .bind(filter.source)
    .bind(filter.organization_id)
    .bind(reference)
    .bind(filter.before)
    .bind(filter.limit.unwrap_or(100).clamp(1, 200))
    .fetch_all(pool)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.organization_id).collect();
    let names: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, name FROM organizations WHERE id = ANY($1)")
            .bind(&ids)
            .fetch_all(pool)
            .await?;
    Ok(rows
        .iter()
        .map(|r| ControlPayment {
            payment: r.view(),
            organization_id: r.organization_id,
            organization_name: names
                .iter()
                .find(|(id, _)| *id == r.organization_id)
                .map(|(_, n)| n.clone())
                .unwrap_or_default(),
        })
        .collect())
}

pub async fn payment_detail(pool: &PgPool, id: Uuid) -> Result<PaymentDetail> {
    let row: PaymentRow = sqlx::query_as(&format!("SELECT {COLUMNS} FROM payments WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound("payment"))?;
    engine::detail_of(pool, &row).await
}

/// Asks the worker to check an open or expired payment with its provider now.
/// The outcome still comes only from the provider.
pub async fn recheck_payment(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    let status: PaymentStatus = sqlx::query_scalar("SELECT status FROM payments WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound("payment"))?;
    if !matches!(
        status,
        PaymentStatus::Created | PaymentStatus::Pending | PaymentStatus::Expired
    ) {
        return Err(Error::Conflict(
            "only open or expired payments can be checked again".into(),
        ));
    }
    engine::check_now(pool, id).await?;
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(staff_id, actions::PAYMENT_RECHECK_REQUESTED)
            .target("payment", id)
            .context(ctx),
    )
    .await?;
    Ok(())
}

// ---- Webhooks ------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ControlEndpoint {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub organization_name: String,
    pub project_id: Uuid,
    pub environment: Environment,
    pub url: String,
    pub status: String,
    /// Deliveries created in the last 7 days.
    pub deliveries_7d: i64,
    pub delivered_7d: i64,
    /// Gave up after every retry.
    pub failed_7d: i64,
    /// Waiting for their next attempt.
    pub pending: i64,
    pub last_error: Option<String>,
}

pub async fn webhook_endpoints(pool: &PgPool) -> Result<Vec<ControlEndpoint>> {
    Ok(sqlx::query_as(
        "SELECT e.id, e.organization_id, o.name AS organization_name, e.project_id,
                e.environment, e.url, e.status,
                COUNT(d.id) FILTER (WHERE d.created_at > now() - interval '7 days') AS deliveries_7d,
                COUNT(d.id) FILTER (WHERE d.created_at > now() - interval '7 days' AND d.status = 'delivered') AS delivered_7d,
                COUNT(d.id) FILTER (WHERE d.created_at > now() - interval '7 days' AND d.status = 'failed') AS failed_7d,
                COUNT(d.id) FILTER (WHERE d.status = 'pending') AS pending,
                (ARRAY_AGG(d.last_error ORDER BY d.created_at DESC) FILTER (WHERE d.last_error IS NOT NULL))[1] AS last_error
           FROM webhook_endpoints e
           JOIN organizations o ON o.id = e.organization_id
      LEFT JOIN webhook_deliveries d ON d.endpoint_id = e.id
          GROUP BY e.id, o.name
          ORDER BY failed_7d DESC, deliveries_7d DESC, e.created_at DESC
          LIMIT 500",
    )
    .fetch_all(pool)
    .await?)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FailedDelivery {
    pub id: Uuid,
    pub endpoint_id: Uuid,
    pub url: String,
    pub organization_name: String,
    pub payment_id: Uuid,
    pub event_type: String,
    pub attempts: i32,
    pub last_status_code: Option<i32>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn failed_deliveries(pool: &PgPool) -> Result<Vec<FailedDelivery>> {
    Ok(sqlx::query_as(
        "SELECT d.id, d.endpoint_id, e.url, o.name AS organization_name, d.payment_id,
                d.event_type, d.attempts, d.last_status_code, d.last_error, d.created_at
           FROM webhook_deliveries d
           JOIN webhook_endpoints e ON e.id = d.endpoint_id
           JOIN organizations o ON o.id = d.organization_id
          WHERE d.status = 'failed'
          ORDER BY d.created_at DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await?)
}

/// Sends a failed delivery again, with the same event id and payload, on the
/// next worker pass. The endpoint must still be active.
pub async fn redeliver(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    let updated = sqlx::query(
        "UPDATE webhook_deliveries d
            SET status = 'pending', attempts = 0, next_attempt_at = now(), locked_until = NULL
           FROM webhook_endpoints e
          WHERE d.id = $1 AND e.id = d.endpoint_id AND d.status = 'failed' AND e.status = 'active'",
    )
    .bind(id)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::Conflict(
            "only failed deliveries to an active endpoint can be sent again".into(),
        ));
    }
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(staff_id, actions::WEBHOOK_REDELIVERY_REQUESTED)
            .target("webhook_delivery", id)
            .context(ctx),
    )
    .await?;
    Ok(())
}

// ---- Notifications and credits -------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MessageStats {
    pub channel: String,
    pub environment: Environment,
    /// Messages created in the last 7 days, by current status.
    pub total: i64,
    pub queued: i64,
    pub sent: i64,
    pub delivered: i64,
    pub failed: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FailedMessage {
    pub id: Uuid,
    pub organization_name: String,
    pub channel: String,
    pub environment: Environment,
    pub source: String,
    pub failure_reason: Option<String>,
    pub attempts: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NotificationsOverview {
    pub stats: Vec<MessageStats>,
    pub recent_failures: Vec<FailedMessage>,
    /// SMS and email provider connections.
    pub connections: Vec<ProviderConnection>,
}

pub async fn notifications(pool: &PgPool) -> Result<NotificationsOverview> {
    let stats = sqlx::query_as(
        "SELECT channel, environment, COUNT(*) AS total,
                COUNT(*) FILTER (WHERE status = 'queued') AS queued,
                COUNT(*) FILTER (WHERE status = 'sent') AS sent,
                COUNT(*) FILTER (WHERE status = 'delivered') AS delivered,
                COUNT(*) FILTER (WHERE status = 'failed') AS failed
           FROM messages WHERE created_at > now() - interval '7 days'
          GROUP BY channel, environment ORDER BY channel, environment",
    )
    .fetch_all(pool)
    .await?;
    let recent_failures = sqlx::query_as(
        "SELECT m.id, o.name AS organization_name, m.channel, m.environment, m.source,
                m.failure_reason, m.attempts, m.created_at
           FROM messages m JOIN organizations o ON o.id = m.organization_id
          WHERE m.status = 'failed'
          ORDER BY m.updated_at DESC LIMIT 50",
    )
    .fetch_all(pool)
    .await?;
    Ok(NotificationsOverview {
        stats,
        recent_failures,
        connections: connections(pool)
            .await?
            .into_iter()
            .filter(|c| c.purpose != "payments" && c.purpose != "payouts")
            .collect(),
    })
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CreditTotals {
    pub environment: Environment,
    pub kind: String,
    /// Credits sold (purchases confirmed by the provider).
    pub purchased: i64,
    /// Credits used by messages, net of refunds.
    pub used: i64,
    /// Sum of all current balances.
    pub outstanding: i64,
    /// Money received for confirmed bundles, UGX.
    pub revenue_minor: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ControlPurchase {
    pub id: Uuid,
    pub organization_name: String,
    pub environment: Environment,
    pub bundle_code: String,
    pub kind: String,
    pub credits: i32,
    pub amount_minor: i64,
    pub payment_id: Uuid,
    pub payment_status: PaymentStatus,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ControlCreditsOverview {
    pub bundles: Vec<kivanta_notifications::credits::Bundle>,
    pub totals: Vec<CreditTotals>,
    pub purchases: Vec<ControlPurchase>,
}

pub async fn credits(pool: &PgPool) -> Result<ControlCreditsOverview> {
    let totals = sqlx::query_as(
        "WITH k AS (
            SELECT e.environment, c.kind
              FROM (VALUES ('sandbox'), ('live')) e(environment)
             CROSS JOIN (VALUES ('sms'), ('email')) c(kind))
         SELECT k.environment, k.kind,
                COALESCE((SELECT SUM(delta) FROM credit_transactions t
                           WHERE t.environment = k.environment AND t.kind = k.kind
                             AND t.reason = 'purchase'), 0)::bigint AS purchased,
                COALESCE((SELECT -SUM(delta) FROM credit_transactions t
                           WHERE t.environment = k.environment AND t.kind = k.kind
                             AND t.reason IN ('message', 'refund')), 0)::bigint AS used,
                COALESCE((SELECT SUM(balance) FROM credit_accounts a
                           WHERE a.environment = k.environment AND a.kind = k.kind), 0)::bigint AS outstanding,
                COALESCE((SELECT SUM(amount_minor) FROM credit_purchases p
                           WHERE p.environment = k.environment AND p.kind = k.kind
                             AND p.status = 'credited'), 0)::bigint AS revenue_minor
           FROM k ORDER BY k.environment DESC, k.kind DESC",
    )
    .fetch_all(pool)
    .await?;
    let purchases = sqlx::query_as(
        "SELECT c.id, o.name AS organization_name, c.environment, c.bundle_code, c.kind,
                c.credits, c.amount_minor, c.payment_id, p.status AS payment_status,
                c.status, c.created_at
           FROM credit_purchases c
           JOIN organizations o ON o.id = c.organization_id
           JOIN payments p ON p.id = c.payment_id
          ORDER BY c.created_at DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await?;
    Ok(ControlCreditsOverview {
        bundles: kivanta_notifications::credits::bundles(pool, true).await?,
        totals,
        purchases,
    })
}

// ---- Credit bundles (callers check platform.pricing.manage) ----------------------

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateBundleInput {
    /// Lowercase letters, digits and `_`, e.g. `sms_5000`. Can't be changed later.
    pub code: String,
    pub kind: kivanta_notifications::CreditKind,
    /// 1 to 1,000,000.
    pub credits: i32,
    /// UGX, 500 to 10,000,000.
    pub amount_minor: i64,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct UpdateBundleInput {
    pub credits: i32,
    pub amount_minor: i64,
    /// Off: no longer on sale (purchases already started still complete).
    pub active: bool,
}

fn check_bundle(credits: i32, amount_minor: i64) -> Result<()> {
    if !(1..=1_000_000).contains(&credits) {
        return Err(Error::validation("credits", "must be 1 to 1,000,000"));
    }
    if !(500..=10_000_000).contains(&amount_minor) {
        return Err(Error::validation(
            "amount_minor",
            "must be UGX 500 to 10,000,000",
        ));
    }
    Ok(())
}

pub async fn create_bundle(
    pool: &PgPool,
    staff_id: Uuid,
    input: CreateBundleInput,
    ctx: &RequestContext,
) -> Result<kivanta_notifications::credits::Bundle> {
    let code = input.code.trim().to_lowercase();
    let valid = code.len() >= 2
        && code.len() <= 40
        && code.starts_with(|c: char| c.is_ascii_lowercase())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid {
        return Err(Error::validation(
            "code",
            "use 2-40 lowercase letters, digits or _, starting with a letter",
        ));
    }
    check_bundle(input.credits, input.amount_minor)?;
    let mut tx = pool.begin().await?;
    let row: Option<kivanta_notifications::credits::Bundle> = sqlx::query_as(
        "INSERT INTO credit_bundles (code, kind, credits, amount_minor, updated_by)
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (code) DO NOTHING
         RETURNING code, kind, credits, amount_minor, currency, active",
    )
    .bind(&code)
    .bind(input.kind)
    .bind(input.credits)
    .bind(input.amount_minor)
    .bind(staff_id)
    .fetch_optional(&mut *tx)
    .await?;
    let row =
        row.ok_or_else(|| Error::Conflict("a bundle with this code already exists".into()))?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::CREDIT_BUNDLE_CREATED)
            .context(ctx)
            .metadata(json!({
                "code": row.code, "kind": row.kind, "credits": row.credits,
                "amount_minor": row.amount_minor,
            })),
    )
    .await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn update_bundle(
    pool: &PgPool,
    staff_id: Uuid,
    code: &str,
    input: UpdateBundleInput,
    ctx: &RequestContext,
) -> Result<kivanta_notifications::credits::Bundle> {
    check_bundle(input.credits, input.amount_minor)?;
    let mut tx = pool.begin().await?;
    let before: kivanta_notifications::credits::Bundle = sqlx::query_as(
        "SELECT code, kind, credits, amount_minor, currency, active
           FROM credit_bundles WHERE code = $1 FOR UPDATE",
    )
    .bind(code)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("bundle"))?;
    let after: kivanta_notifications::credits::Bundle = sqlx::query_as(
        "UPDATE credit_bundles SET credits = $2, amount_minor = $3, active = $4, updated_by = $5
          WHERE code = $1 RETURNING code, kind, credits, amount_minor, currency, active",
    )
    .bind(code)
    .bind(input.credits)
    .bind(input.amount_minor)
    .bind(input.active)
    .bind(staff_id)
    .fetch_one(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::CREDIT_BUNDLE_UPDATED)
            .context(ctx)
            .metadata(json!({
                "code": code,
                "before": { "credits": before.credits, "amount_minor": before.amount_minor, "active": before.active },
                "after": { "credits": after.credits, "amount_minor": after.amount_minor, "active": after.active },
            })),
    )
    .await?;
    tx.commit().await?;
    Ok(after)
}
