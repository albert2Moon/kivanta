//! Collections: create a payment, send it to the provider, and reconcile it.
//!
//! Flow:
//! 1. [`create`] stores the payment (`created`) under the caller's
//!    `Idempotency-Key`, then [`dispatch`]es it to the provider.
//! 2. Accepted (or an uncertain network failure) moves it to `pending`. A
//!    provider rejection moves it to `failed`.
//! 3. The worker calls [`reconcile_due`]: it queries the provider's status API,
//!    the only source of `succeeded`, and expires payments with no answer.
//!    Expired payments keep being checked for a day, for late confirmations.
//! 4. Every terminal change queues webhooks ([`crate::deliveries`]).
//!
//! Every status change goes through [`crate::check_transition`] and is recorded
//! in `payment_events` with its evidence.

use std::{sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::{Error, Result, text_enum, validation::Validator};
use kivanta_projects::{Environment, api_keys::ApiKeyPrincipal};
use kivanta_providers::{
    CollectionRequest, MobileMoneyProvider, Msisdn, ProviderError, ProviderId, ProviderOutcome,
    ProviderRouter, RoutingError,
    adapters::mtn::{MtnMomoAdapter, MtnMomoConfig},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    Currency, Evidence, IdempotencyKey, Money, PaymentStatus, VerificationMethod, check_transition,
    deliveries,
};

/// How long the payer has to approve before the payment expires.
pub const PAYMENT_TTL: Duration = Duration::from_secs(10 * 60);
/// How long expired payments are still checked for a late confirmation.
const LATE_CONFIRMATION_WINDOW_HOURS: i64 = 24;
/// Re-sends allowed when the provider has no record of a payment (idempotent).
const MAX_DISPATCH_ATTEMPTS: i32 = 5;
pub const MAX_AMOUNT_MINOR: i64 = 10_000_000;

text_enum! {
    /// Where a payment was requested.
    pub enum PaymentSource {
        /// A developer's server, with an API key.
        Api => "api",
        /// A business user, from the dashboard.
        Dashboard => "dashboard",
        /// A customer, through a payment link or a branch QR code.
        PaymentLink => "payment_link",
        /// An SMS or email credit bundle bought from Kivanta.
        Bundle => "bundle",
        /// A Kivanta subscription invoice.
        Billing => "billing",
    }
}

/// Who a new payment belongs to and how it was requested.
#[derive(Debug, Clone)]
pub struct Origin {
    pub organization_id: Uuid,
    pub environment: Environment,
    pub source: PaymentSource,
    pub project_id: Option<Uuid>,
    pub credential_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub payment_link_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
}

impl Origin {
    pub fn api(principal: &ApiKeyPrincipal) -> Self {
        Self {
            organization_id: principal.organization_id,
            environment: principal.environment,
            source: PaymentSource::Api,
            project_id: Some(principal.project_id),
            credential_id: Some(principal.credential_id),
            branch_id: None,
            payment_link_id: None,
            created_by: None,
        }
    }
}

/// Provider adapters per environment. Test keys only ever reach sandbox adapters.
#[derive(Default)]
pub struct Providers {
    sandbox: ProviderRouter,
    live: ProviderRouter,
}

impl Providers {
    /// Registers the MTN adapter for the environment its credentials belong to.
    pub fn from_env() -> Self {
        let mut providers = Self::default();
        if let Some(config) = MtnMomoConfig::from_env() {
            let environment = if config.target_environment == "sandbox" {
                Environment::Sandbox
            } else {
                Environment::Live
            };
            providers.register(environment, Arc::new(MtnMomoAdapter::new(config)));
        }
        providers
    }

    pub fn register(&mut self, environment: Environment, provider: Arc<dyn MobileMoneyProvider>) {
        match environment {
            Environment::Sandbox => self.sandbox.register(provider),
            Environment::Live => self.live.register(provider),
        }
    }

    pub fn router(&self, environment: Environment) -> &ProviderRouter {
        match environment {
            Environment::Sandbox => &self.sandbox,
            Environment::Live => &self.live,
        }
    }
}

/// A payment as shown to API clients and the dashboard. The payer's number is masked.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Payment {
    pub id: Uuid,
    /// Set for payments made with an API key.
    pub project_id: Option<Uuid>,
    pub environment: Environment,
    pub source: PaymentSource,
    pub branch_id: Option<Uuid>,
    pub payment_link_id: Option<Uuid>,
    pub amount: Money,
    /// Masked payer number, e.g. `256*******456`.
    pub payer: String,
    pub description: String,
    pub provider: ProviderId,
    pub status: PaymentStatus,
    /// The provider's transaction id, once the provider has confirmed the payment.
    pub provider_reference: Option<String>,
    /// What the network said, e.g. `not_enough_funds`.
    pub failure_reason: Option<String>,
    /// A plain explanation of `failure_reason` to show the payer.
    pub failure_message: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PaymentRow {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub project_id: Option<Uuid>,
    pub environment: Environment,
    pub source: PaymentSource,
    branch_id: Option<Uuid>,
    payment_link_id: Option<Uuid>,
    request_hash: Vec<u8>,
    amount_minor: i64,
    payer_msisdn: String,
    description: String,
    pub provider: ProviderId,
    pub status: PaymentStatus,
    provider_reference: Option<String>,
    failure_reason: Option<String>,
    dispatch_attempts: i32,
    expires_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    /// Kivanta's fee, fixed from the plan when the payment was created.
    pub fee_basis_points: Option<i32>,
}

impl PaymentRow {
    fn failure_message(&self) -> Option<String> {
        failure_message(self.status, self.failure_reason.as_deref())
    }

    /// Amount in minor units.
    pub fn amount(&self) -> i64 {
        self.amount_minor
    }
}

pub const COLUMNS: &str = "id, organization_id, project_id, environment, source, branch_id, payment_link_id, request_hash, amount_minor, \
    payer_msisdn, description, provider, status, provider_reference, failure_reason, \
    dispatch_attempts, expires_at, completed_at, created_at, updated_at, fee_basis_points";

/// A failed payment's explanation, read straight from its `failure_reason`
/// column (only failed and expired payments have one).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(transparent)]
pub struct FailureMessage(pub Option<String>);

impl From<Option<String>> for FailureMessage {
    fn from(reason: Option<String>) -> Self {
        Self(reason.map(|r| kivanta_providers::failure_message(&r).to_owned()))
    }
}

/// A plain explanation for a failed or expired payment.
pub fn failure_message(status: PaymentStatus, reason: Option<&str>) -> Option<String> {
    match status {
        PaymentStatus::Failed | PaymentStatus::Expired => Some(
            kivanta_providers::failure_message(reason.unwrap_or(match status {
                PaymentStatus::Expired => "expired",
                _ => "failed",
            }))
            .to_owned(),
        ),
        _ => None,
    }
}

fn mask(msisdn: &str) -> String {
    let tail = &msisdn[msisdn.len().saturating_sub(3)..];
    format!("256*******{tail}")
}

impl PaymentRow {
    pub(crate) fn view(&self) -> Payment {
        Payment {
            id: self.id,
            project_id: self.project_id,
            environment: self.environment,
            source: self.source,
            branch_id: self.branch_id,
            payment_link_id: self.payment_link_id,
            amount: Money::new(self.amount_minor, Currency::Ugx),
            payer: mask(&self.payer_msisdn),
            description: self.description.clone(),
            provider: self.provider,
            status: self.status,
            provider_reference: self.provider_reference.clone(),
            failure_reason: self.failure_reason.clone(),
            failure_message: self.failure_message(),
            expires_at: self.expires_at,
            completed_at: self.completed_at,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }

    fn collection_request(&self) -> Result<CollectionRequest> {
        Ok(CollectionRequest {
            reference: self.id.to_string(),
            amount: Money::new(self.amount_minor, Currency::Ugx),
            payer: Msisdn::parse_ug(&self.payer_msisdn).map_err(Error::internal)?,
            description: self.description.clone(),
        })
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreatePaymentInput {
    /// Amount in minor units. UGX has none, so UGX 5,000 is `5000`.
    pub amount_minor: i64,
    /// Only `UGX` is supported.
    pub currency: String,
    /// The payer's mobile money number, e.g. `0772123456` or `+256772123456`.
    pub phone: String,
    /// Shown to the payer where the provider supports it. 1–160 characters.
    pub description: String,
    /// Choose the provider; by default it follows the number's network prefix.
    pub provider: Option<ProviderId>,
}

/// Validates, stores and dispatches a payment. Returns `(payment, created)`;
/// `created` is false when the idempotency key replays an earlier request.
pub async fn create(
    pool: &PgPool,
    providers: &Providers,
    principal: &ApiKeyPrincipal,
    idempotency_key: Option<&str>,
    input: CreatePaymentInput,
) -> Result<(Payment, bool)> {
    create_from(
        pool,
        providers,
        &Origin::api(principal),
        idempotency_key,
        input,
    )
    .await
}

/// Creates a payment for any [`Origin`]. The caller has authorised the origin.
pub async fn create_from(
    pool: &PgPool,
    providers: &Providers,
    origin: &Origin,
    idempotency_key: Option<&str>,
    input: CreatePaymentInput,
) -> Result<(Payment, bool)> {
    let key = idempotency_key
        .and_then(IdempotencyKey::parse)
        .ok_or_else(|| {
            Error::validation(
                "Idempotency-Key",
                "send an Idempotency-Key header of 1-255 visible ASCII characters",
            )
        })?;
    let description = input.description.trim().to_owned();
    let mut v = Validator::new();
    v.check(
        (1..=MAX_AMOUNT_MINOR).contains(&input.amount_minor),
        "amount_minor",
        "must be between 1 and 10000000",
    )
    .check(input.currency == "UGX", "currency", "only UGX is supported")
    .length("description", &description, 1, 160);
    let payer = Msisdn::parse_ug(&input.phone);
    v.check(payer.is_ok(), "phone", "must be a Ugandan mobile number");
    v.finish()?;
    let payer = payer.map_err(Error::internal)?;
    // An overdue Kivanta invoice pauses new live payments, except payments to
    // Kivanta itself (invoices, credit bundles) so the organisation can settle.
    if origin.environment == Environment::Live
        && !matches!(
            origin.source,
            PaymentSource::Billing | PaymentSource::Bundle
        )
    {
        crate::overdue::ensure_no_hold(pool, origin.organization_id).await?;
    }

    let router = providers.router(origin.environment);
    let provider = match router.route(&payer, input.provider) {
        Ok(p) => p.id(),
        Err(RoutingError::NoRoute) => {
            return Err(Error::validation(
                "phone",
                "no mobile money provider serves this number",
            ));
        }
        Err(RoutingError::ProviderUnavailable(id)) => {
            return Err(Error::PreconditionFailed(format!(
                "{id} is not available for {} payments yet",
                origin.environment
            )));
        }
    };

    let mut hasher = Sha256::new();
    hasher.update(
        format!(
            "{}|UGX|{}|{}|{}",
            input.amount_minor,
            payer.as_str(),
            description,
            provider
        )
        .as_bytes(),
    );
    let request_hash = hasher.finalize().to_vec();

    let mut tx = pool.begin().await?;
    // The plan's collection fee, fixed now: a later plan change never alters it.
    // Kivanta's own invoices and bundles carry no fee.
    let fee_basis_points = match origin.source {
        PaymentSource::Bundle | PaymentSource::Billing => None,
        _ => Some(
            i32::try_from(
                crate::plan_limits::effective(&mut tx, origin.organization_id)
                    .await?
                    .collection_fee_bps,
            )
            .unwrap_or(0),
        ),
    };
    let inserted = sqlx::query_as::<_, PaymentRow>(&format!(
        "INSERT INTO payments (id, organization_id, project_id, environment, credential_id,
            idempotency_key, request_hash, amount_minor, currency, payer_msisdn, description,
            provider, expires_at, source, branch_id, payment_link_id, created_by, fee_basis_points)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'UGX', $9, $10, $11,
                 now() + make_interval(secs => $12), $13, $14, $15, $16, $17)
         ON CONFLICT DO NOTHING
         RETURNING {COLUMNS}"
    ))
    .bind(Uuid::new_v4())
    .bind(origin.organization_id)
    .bind(origin.project_id)
    .bind(origin.environment)
    .bind(origin.credential_id)
    .bind(key.as_str())
    .bind(&request_hash)
    .bind(input.amount_minor)
    .bind(payer.as_str())
    .bind(&description)
    .bind(provider)
    .bind(PAYMENT_TTL.as_secs_f64())
    .bind(origin.source)
    .bind(origin.branch_id)
    .bind(origin.payment_link_id)
    .bind(origin.created_by)
    .bind(fee_basis_points)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(row) = inserted else {
        tx.rollback().await?;
        let existing = sqlx::query_as::<_, PaymentRow>(&format!(
            "SELECT {COLUMNS} FROM payments
              WHERE organization_id = $1 AND environment = $2 AND idempotency_key = $3
                AND project_id IS NOT DISTINCT FROM $4"
        ))
        .bind(origin.organization_id)
        .bind(origin.environment)
        .bind(key.as_str())
        .bind(origin.project_id)
        .fetch_one(pool)
        .await?;
        if existing.request_hash != request_hash {
            return Err(Error::Conflict(
                "this Idempotency-Key was already used for a different request".into(),
            ));
        }
        return Ok((existing.view(), false));
    };
    record_event(
        &mut tx,
        row.id,
        None,
        PaymentStatus::Created,
        "internal",
        None,
    )
    .await?;
    tx.commit().await?;

    let row = dispatch(pool, providers, row).await?;
    Ok((row.view(), true))
}

/// Sends a `created` payment to its provider.
async fn dispatch(pool: &PgPool, providers: &Providers, row: PaymentRow) -> Result<PaymentRow> {
    let Some(provider) = providers.router(row.environment).provider(row.provider) else {
        return Ok(row);
    };
    let result = provider
        .request_collection(&row.collection_request()?)
        .await;
    sqlx::query("UPDATE payments SET dispatch_attempts = dispatch_attempts + 1 WHERE id = $1")
        .bind(row.id)
        .execute(pool)
        .await?;
    let updated = match result {
        Ok(_) => {
            transition(
                pool,
                &row,
                PaymentStatus::Pending,
                &Evidence::Internal {
                    reason: "dispatched",
                },
                Change::default().check_in(5),
            )
            .await?
        }
        Err(ProviderError::Rejected { code, .. }) => {
            transition(
                pool,
                &row,
                PaymentStatus::Failed,
                &Evidence::Internal {
                    reason: "provider_rejected",
                },
                Change {
                    failure_reason: Some(code.to_lowercase()),
                    ..Change::default()
                },
            )
            .await?
        }
        // The provider may or may not have the request. Treat it as pending: the
        // status query decides, and the request is re-sent if the provider has no record.
        Err(err) => {
            tracing::warn!(payment_id = %row.id, error = %err, "dispatch outcome uncertain");
            transition(
                pool,
                &row,
                PaymentStatus::Pending,
                &Evidence::Internal {
                    reason: "dispatch_uncertain",
                },
                Change::default().check_in(10),
            )
            .await?
        }
    };
    Ok(updated.unwrap_or(row))
}

#[derive(Default)]
struct Change {
    provider_reference: Option<String>,
    failure_reason: Option<String>,
    next_check_secs: Option<i64>,
}

impl Change {
    fn check_in(mut self, secs: i64) -> Self {
        self.next_check_secs = Some(secs);
        self
    }
}

/// Applies a validated transition if the payment is still in `row.status`.
/// Returns `None` when another worker changed it first.
async fn transition(
    pool: &PgPool,
    row: &PaymentRow,
    to: PaymentStatus,
    evidence: &Evidence,
    change: Change,
) -> Result<Option<PaymentRow>> {
    check_transition(row.status, to, evidence).map_err(Error::internal)?;
    let terminal_or_late = to.is_terminal();
    let mut tx = pool.begin().await?;
    let updated = sqlx::query_as::<_, PaymentRow>(&format!(
        "UPDATE payments
            SET status = $3,
                provider_reference = COALESCE($4, provider_reference),
                failure_reason = COALESCE($5, failure_reason),
                completed_at = CASE WHEN $6 THEN now() ELSE completed_at END,
                next_check_at = now() + make_interval(secs => $7)
          WHERE id = $1 AND status = $2
        RETURNING {COLUMNS}"
    ))
    .bind(row.id)
    .bind(row.status)
    .bind(to)
    .bind(&change.provider_reference)
    .bind(&change.failure_reason)
    .bind(terminal_or_late)
    .bind(change.next_check_secs.unwrap_or(match to {
        // Expired payments are re-checked for late confirmations.
        PaymentStatus::Expired => 300,
        // Other terminal states are never checked again.
        s if s.is_terminal() => 100 * 365 * 86_400,
        _ => 5,
    }) as f64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(updated) = updated else {
        tx.rollback().await?;
        return Ok(None);
    };
    let (evidence_kind, detail) = match evidence {
        Evidence::ProviderVerified { method, .. } => (
            match method {
                VerificationMethod::StatusQuery => "provider_status_query",
                VerificationMethod::VerifiedCallback => "provider_callback",
            },
            None,
        ),
        Evidence::Internal { reason } => ("internal", Some(*reason)),
    };
    record_event(&mut tx, row.id, Some(row.status), to, evidence_kind, detail).await?;
    if terminal_or_late {
        deliveries::enqueue_for_payment(&mut tx, &updated).await?;
    }
    if to == PaymentStatus::Succeeded
        && let Some(link_id) = updated.payment_link_id
    {
        crate::invoices::settle(&mut tx, link_id, updated.id).await?;
    }
    if to == PaymentStatus::Succeeded {
        // What the payee is owed, held until it can be paid out.
        crate::settlement::record_collection(&mut tx, &updated).await?;
        match updated.source {
            PaymentSource::Bundle => crate::credits::grant(&mut tx, updated.id).await?,
            PaymentSource::Billing => crate::billing::settle(&mut tx, updated.id).await?,
            PaymentSource::Dashboard | PaymentSource::PaymentLink => {
                let reference = updated
                    .provider_reference
                    .clone()
                    .unwrap_or_else(|| updated.id.simple().to_string()[..8].to_owned());
                kivanta_notifications::messages::queue_payment_receipt(
                    &mut tx,
                    updated.organization_id,
                    updated.environment,
                    updated.id,
                    &updated.payer_msisdn,
                    updated.amount_minor,
                    &reference,
                )
                .await?;
            }
            PaymentSource::Api => {}
        }
    }
    tx.commit().await?;
    tracing::info!(payment_id = %row.id, from = %row.status, to = %to, "payment status changed");
    Ok(Some(updated))
}

async fn record_event(
    conn: &mut PgConnection,
    payment_id: Uuid,
    from: Option<PaymentStatus>,
    to: PaymentStatus,
    evidence: &str,
    detail: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO payment_events (id, payment_id, from_status, to_status, evidence, detail)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(payment_id)
    .bind(from)
    .bind(to)
    .bind(evidence)
    .bind(detail)
    .execute(conn)
    .await?;
    Ok(())
}

async fn reschedule(pool: &PgPool, id: Uuid, secs: i64) -> Result<()> {
    sqlx::query(
        "UPDATE payments SET next_check_at = now() + make_interval(secs => $2) WHERE id = $1",
    )
    .bind(id)
    .bind(secs as f64)
    .execute(pool)
    .await?;
    Ok(())
}

/// Checks up to `batch` payments that are due. Safe on several worker replicas:
/// rows are leased by pushing `next_check_at` forward before they are worked on.
pub async fn reconcile_due(pool: &PgPool, providers: &Providers, batch: i64) -> Result<usize> {
    let rows = sqlx::query_as::<_, PaymentRow>(&format!(
        "UPDATE payments SET next_check_at = now() + interval '60 seconds'
          WHERE id IN (
                SELECT id FROM payments
                 WHERE status IN ('created', 'pending', 'expired') AND next_check_at <= now()
                 ORDER BY next_check_at
                 LIMIT $1
                 FOR UPDATE SKIP LOCKED)
        RETURNING {COLUMNS}"
    ))
    .bind(batch)
    .fetch_all(pool)
    .await?;
    let count = rows.len();
    for row in rows {
        if let Err(err) = reconcile_one(pool, providers, row).await {
            tracing::error!(error = ?err, "payment reconciliation failed");
        }
    }
    Ok(count)
}

/// Asks the provider about one payment, now (used when a provider callback arrives).
pub async fn check_now(pool: &PgPool, payment_id: Uuid) -> Result<()> {
    sqlx::query(
        "UPDATE payments SET next_check_at = now()
          WHERE id = $1 AND status IN ('created', 'pending', 'expired')",
    )
    .bind(payment_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn reconcile_one(pool: &PgPool, providers: &Providers, row: PaymentRow) -> Result<()> {
    let now = Utc::now();
    if row.status == PaymentStatus::Created {
        // The API stored it but crashed before dispatching.
        dispatch(pool, providers, row).await?;
        return Ok(());
    }
    if row.status == PaymentStatus::Expired
        && now > row.expires_at + chrono::Duration::hours(LATE_CONFIRMATION_WINDOW_HOURS)
    {
        return reschedule(pool, row.id, 100 * 365 * 86_400).await;
    }
    let Some(provider) = providers.router(row.environment).provider(row.provider) else {
        return reschedule(pool, row.id, 300).await;
    };
    let outcome = match provider.collection_status(&row.id.to_string()).await {
        Ok(outcome) => outcome,
        Err(err) => {
            tracing::warn!(payment_id = %row.id, error = %err, "status query failed");
            return reschedule(pool, row.id, 30).await;
        }
    };
    let verified = |reference: &str| Evidence::ProviderVerified {
        provider: row.provider,
        provider_reference: reference.to_owned(),
        method: VerificationMethod::StatusQuery,
    };
    match outcome {
        ProviderOutcome::Successful { provider_reference } => {
            transition(
                pool,
                &row,
                PaymentStatus::Succeeded,
                &verified(&provider_reference),
                Change {
                    provider_reference: Some(provider_reference.clone()),
                    ..Change::default()
                },
            )
            .await?;
        }
        ProviderOutcome::Failed { reason } if row.status == PaymentStatus::Pending => {
            transition(
                pool,
                &row,
                PaymentStatus::Failed,
                &verified(&row.id.to_string()),
                Change {
                    failure_reason: Some(reason.to_lowercase()),
                    ..Change::default()
                },
            )
            .await?;
        }
        // An expired payment the provider also failed: nothing more to learn.
        ProviderOutcome::Failed { .. } => reschedule(pool, row.id, 100 * 365 * 86_400).await?,
        ProviderOutcome::Pending | ProviderOutcome::Unknown
            if row.status == PaymentStatus::Expired =>
        {
            reschedule(pool, row.id, 600).await?;
        }
        _ if now > row.expires_at => {
            transition(
                pool,
                &row,
                PaymentStatus::Expired,
                &Evidence::Internal {
                    reason: "no_final_answer",
                },
                Change {
                    failure_reason: Some("expired".into()),
                    ..Change::default()
                },
            )
            .await?;
        }
        ProviderOutcome::Unknown if row.dispatch_attempts < MAX_DISPATCH_ATTEMPTS => {
            // The provider has no record: re-send with the same reference (idempotent).
            let result = provider
                .request_collection(&row.collection_request()?)
                .await;
            sqlx::query(
                "UPDATE payments SET dispatch_attempts = dispatch_attempts + 1,
                        next_check_at = now() + interval '10 seconds' WHERE id = $1",
            )
            .bind(row.id)
            .execute(pool)
            .await?;
            if let Err(ProviderError::Rejected { code, .. }) = result {
                tracing::warn!(payment_id = %row.id, code, "re-sent request rejected");
            }
        }
        _ => {
            // Poll quickly at first, then every 30 seconds.
            let age = (now - row.created_at).num_seconds();
            reschedule(pool, row.id, if age < 60 { 5 } else { 30 }).await?;
        }
    }
    Ok(())
}

/// A payment visible to an API key: same project and environment.
pub async fn get_for_key(
    pool: &PgPool,
    principal: &ApiKeyPrincipal,
    payment_id: Uuid,
) -> Result<Payment> {
    sqlx::query_as::<_, PaymentRow>(&format!(
        "SELECT {COLUMNS} FROM payments WHERE id = $1 AND project_id = $2 AND environment = $3"
    ))
    .bind(payment_id)
    .bind(principal.project_id)
    .bind(principal.environment)
    .fetch_optional(pool)
    .await?
    .map(|r| r.view())
    .ok_or(Error::NotFound("payment"))
}

/// Most recent payments first. `before` pages by `created_at`.
pub async fn list_for_key(
    pool: &PgPool,
    principal: &ApiKeyPrincipal,
    limit: i64,
    before: Option<DateTime<Utc>>,
) -> Result<Vec<Payment>> {
    list(
        pool,
        principal.project_id,
        Some(principal.environment),
        limit,
        before,
    )
    .await
}

async fn list(
    pool: &PgPool,
    project_id: Uuid,
    environment: Option<Environment>,
    limit: i64,
    before: Option<DateTime<Utc>>,
) -> Result<Vec<Payment>> {
    Ok(sqlx::query_as::<_, PaymentRow>(&format!(
        "SELECT {COLUMNS} FROM payments
          WHERE project_id = $1 AND ($2::text IS NULL OR environment = $2)
            AND ($3::timestamptz IS NULL OR created_at < $3)
          ORDER BY created_at DESC LIMIT $4"
    ))
    .bind(project_id)
    .bind(environment)
    .bind(before)
    .bind(limit.clamp(1, 100))
    .fetch_all(pool)
    .await?
    .iter()
    .map(PaymentRow::view)
    .collect())
}

/// Dashboard: payments of a project in the caller's organization.
pub async fn list_for_project(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    environment: Option<Environment>,
    limit: i64,
    before: Option<DateTime<Utc>>,
) -> Result<Vec<Payment>> {
    access.require(Permission::TransactionsRead)?;
    ensure_project(pool, access, project_id).await?;
    list(pool, project_id, environment, limit, before).await
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PaymentEvent {
    pub from_status: Option<PaymentStatus>,
    pub to_status: PaymentStatus,
    /// `internal`, `provider_status_query` or `provider_callback`.
    pub evidence: String,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PaymentDetail {
    pub payment: Payment,
    pub events: Vec<PaymentEvent>,
    /// Refunds of this payment, oldest first.
    pub refunds: Vec<crate::refunds::Refund>,
}

/// Dashboard: one payment with its status history.
pub async fn detail_for_project(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
    payment_id: Uuid,
) -> Result<PaymentDetail> {
    access.require(Permission::TransactionsRead)?;
    let row = sqlx::query_as::<_, PaymentRow>(&format!(
        "SELECT {COLUMNS} FROM payments WHERE id = $1 AND project_id = $2 AND organization_id = $3"
    ))
    .bind(payment_id)
    .bind(project_id)
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("payment"))?;
    detail_of(pool, &row).await
}

pub async fn detail_of(pool: &PgPool, row: &PaymentRow) -> Result<PaymentDetail> {
    let events = sqlx::query_as::<_, PaymentEvent>(
        "SELECT from_status, to_status, evidence, detail, created_at
           FROM payment_events WHERE payment_id = $1 ORDER BY created_at, id",
    )
    .bind(row.id)
    .fetch_all(pool)
    .await?;
    Ok(PaymentDetail {
        payment: row.view(),
        events,
        refunds: crate::refunds::for_payment(pool, row.id).await?,
    })
}

pub(crate) async fn ensure_project(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Uuid,
) -> Result<()> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM projects WHERE id = $1 AND organization_id = $2")
            .bind(project_id)
            .bind(access.organization_id)
            .fetch_optional(pool)
            .await?;
    found.map(|_| ()).ok_or(Error::NotFound("project"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_numbers() {
        assert_eq!(mask("256772123456"), "256*******456");
    }
}
