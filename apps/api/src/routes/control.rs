//! Control (platform staff) views of payments, providers, webhooks, messages
//! and credits. Authorised by platform roles only.

use axum::{extract::State, http::StatusCode};
use kivanta_access::PlatformPermission;
use kivanta_notifications::credits::Bundle;
use kivanta_payments::{
    control::{
        self, ControlCreditsOverview, ControlEndpoint, ControlPayment, ControlPaymentFilter,
        CreateBundleInput, FailedDelivery, NotificationsOverview, ProvidersOverview,
        UpdateBundleInput,
    },
    engine::PaymentDetail,
    message_templates::{
        self, ControlMessageTemplate, ControlTemplateFilter, MessagePreview, MessageTemplate,
        MessageTemplateInput, PreviewInput,
    },
    provider_credentials::{self, ConnectionCheck, CredentialProvider, SaveCredentialsInput},
};
use kivanta_projects::Environment;
use serde::Serialize;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path, Query},
    routes::Data,
    state::AppState,
};

async fn platform(
    state: &AppState,
    current: &CurrentUser,
    permission: PlatformPermission,
) -> ApiResult<()> {
    kivanta_access::require_platform_permission(&state.db, current.user.id, permission).await?;
    Ok(())
}

/// Which provider connections are configured, and payment outcomes per provider
/// over the last 24 hours.
#[utoipa::path(get, operation_id = "control_providers", path = "/v1/admin/providers", tag = "admin",
    security(("session" = [])), responses((status = 200, body = Data<ProvidersOverview>), (status = 404, body = ErrorBody)))]
pub async fn providers(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<ProvidersOverview>>> {
    platform(&state, &current, PlatformPermission::ProvidersManage).await?;
    Ok(Data::new(control::providers(&state.db).await?))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SavedCredentials {
    /// Names of the fields that changed; empty when nothing did. Never values.
    pub changed: Vec<String>,
}

async fn reload(state: &AppState) {
    if let Err(err) = state.providers.refresh(&state.db).await {
        tracing::error!(error = ?err, "reloading provider credentials failed");
    }
}

/// Store credentials for a provider and environment (super admins). Secrets are
/// encrypted and never returned; leave a secret out to keep the stored one.
/// Takes effect within seconds, replacing the environment file's credentials.
#[utoipa::path(put, operation_id = "control_save_provider_credentials", path = "/v1/admin/providers/{provider}/{environment}/credentials", tag = "admin",
    security(("session" = [])),
    params(("provider" = String, Path, description = "`mtn_momo_ug` or `africastalking`"), ("environment" = String, Path, description = "`sandbox` or `live`")),
    request_body = SaveCredentialsInput,
    responses((status = 200, body = Data<SavedCredentials>), (status = 422, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn save_provider_credentials(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((provider, environment)): Path<(CredentialProvider, Environment)>,
    Json(input): Json<SaveCredentialsInput>,
) -> ApiResult<Json<Data<SavedCredentials>>> {
    platform(&state, &current, PlatformPermission::ProvidersManage).await?;
    let changed = provider_credentials::save(
        &state.db,
        &state.secrets,
        current.user.id,
        provider,
        environment,
        input,
        &current.ctx,
    )
    .await?;
    reload(&state).await;
    Ok(Data::new(SavedCredentials {
        changed: changed.into_iter().map(str::to_owned).collect(),
    }))
}

/// Delete the stored credentials; the environment file's apply again, if any.
#[utoipa::path(delete, operation_id = "control_remove_provider_credentials", path = "/v1/admin/providers/{provider}/{environment}/credentials", tag = "admin",
    security(("session" = [])),
    params(("provider" = String, Path, description = "`mtn_momo_ug` or `africastalking`"), ("environment" = String, Path, description = "`sandbox` or `live`")),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove_provider_credentials(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((provider, environment)): Path<(CredentialProvider, Environment)>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::ProvidersManage).await?;
    provider_credentials::remove(
        &state.db,
        current.user.id,
        provider,
        environment,
        &current.ctx,
    )
    .await?;
    reload(&state).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Ask the provider whether the credentials in use work. Moves no money and
/// sends no message.
#[utoipa::path(post, operation_id = "control_check_provider_connection", path = "/v1/admin/providers/{provider}/{environment}/check", tag = "admin",
    security(("session" = [])),
    params(("provider" = String, Path, description = "`mtn_momo_ug` or `africastalking`"), ("environment" = String, Path, description = "`sandbox` or `live`")),
    responses((status = 200, body = Data<ConnectionCheck>), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn check_provider_connection(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((provider, environment)): Path<(CredentialProvider, Environment)>,
) -> ApiResult<Json<Data<ConnectionCheck>>> {
    platform(&state, &current, PlatformPermission::ProvidersManage).await?;
    Ok(Data::new(
        provider_credentials::check(&state.db, &state.secrets, provider, environment).await?,
    ))
}

#[utoipa::path(get, operation_id = "control_payments", path = "/v1/admin/payments", tag = "admin",
    security(("session" = [])), params(ControlPaymentFilter),
    responses((status = 200, body = Data<Vec<ControlPayment>>), (status = 404, body = ErrorBody)))]
pub async fn payments(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<ControlPaymentFilter>,
) -> ApiResult<Json<Data<Vec<ControlPayment>>>> {
    platform(&state, &current, PlatformPermission::TransactionsRead).await?;
    Ok(Data::new(control::payments(&state.db, &filter).await?))
}

#[utoipa::path(get, operation_id = "control_payment", path = "/v1/admin/payments/{payment_id}", tag = "admin",
    security(("session" = [])), params(("payment_id" = Uuid, Path)),
    responses((status = 200, body = Data<PaymentDetail>), (status = 404, body = ErrorBody)))]
pub async fn payment(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(payment_id): Path<Uuid>,
) -> ApiResult<Json<Data<PaymentDetail>>> {
    platform(&state, &current, PlatformPermission::TransactionsRead).await?;
    Ok(Data::new(
        control::payment_detail(&state.db, payment_id).await?,
    ))
}

/// Ask the worker to check an open or expired payment with its provider now.
#[utoipa::path(post, operation_id = "control_payment_recheck", path = "/v1/admin/payments/{payment_id}/recheck", tag = "admin",
    security(("session" = [])), params(("payment_id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn recheck(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(payment_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    control::recheck_payment(&state.db, current.user.id, payment_id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, operation_id = "control_webhook_endpoints", path = "/v1/admin/webhooks/endpoints", tag = "admin",
    security(("session" = [])), responses((status = 200, body = Data<Vec<ControlEndpoint>>), (status = 404, body = ErrorBody)))]
pub async fn webhook_endpoints(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<ControlEndpoint>>>> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    Ok(Data::new(control::webhook_endpoints(&state.db).await?))
}

#[utoipa::path(get, operation_id = "control_failed_deliveries", path = "/v1/admin/webhooks/failed-deliveries", tag = "admin",
    security(("session" = [])), responses((status = 200, body = Data<Vec<FailedDelivery>>), (status = 404, body = ErrorBody)))]
pub async fn failed_deliveries(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<FailedDelivery>>>> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    Ok(Data::new(control::failed_deliveries(&state.db).await?))
}

/// Send a failed webhook delivery again (same event id and payload).
#[utoipa::path(post, operation_id = "control_redeliver", path = "/v1/admin/webhooks/deliveries/{delivery_id}/redeliver", tag = "admin",
    security(("session" = [])), params(("delivery_id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn redeliver(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(delivery_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    control::redeliver(&state.db, current.user.id, delivery_id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, operation_id = "control_notifications", path = "/v1/admin/notifications", tag = "admin",
    security(("session" = [])), responses((status = 200, body = Data<NotificationsOverview>), (status = 404, body = ErrorBody)))]
pub async fn notifications(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<NotificationsOverview>>> {
    platform(&state, &current, PlatformPermission::ProvidersManage).await?;
    Ok(Data::new(control::notifications(&state.db).await?))
}

#[utoipa::path(get, operation_id = "control_credits", path = "/v1/admin/credits", tag = "admin",
    security(("session" = [])), responses((status = 200, body = Data<ControlCreditsOverview>), (status = 404, body = ErrorBody)))]
pub async fn credits(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<ControlCreditsOverview>>> {
    platform(&state, &current, PlatformPermission::PricingManage).await?;
    Ok(Data::new(control::credits(&state.db).await?))
}

/// Risk flags for review (default: open ones) and the rules that raise them.
#[utoipa::path(get, operation_id = "control_risk", path = "/v1/admin/risk", tag = "admin",
    security(("session" = [])), params(kivanta_payments::risk::RiskFilter),
    responses((status = 200, body = Data<kivanta_payments::risk::RiskOverview>), (status = 404, body = ErrorBody)))]
pub async fn risk(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<kivanta_payments::risk::RiskFilter>,
) -> ApiResult<Json<Data<kivanta_payments::risk::RiskOverview>>> {
    platform(&state, &current, PlatformPermission::TransactionsRead).await?;
    Ok(Data::new(
        kivanta_payments::risk::overview(&state.db, &filter).await?,
    ))
}

/// Record a decision on an open flag. Flags never block payments.
#[utoipa::path(post, operation_id = "control_risk_review", path = "/v1/admin/risk/{flag_id}/review", tag = "admin",
    security(("session" = [])), params(("flag_id" = Uuid, Path)), request_body = kivanta_payments::risk::ReviewInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn risk_review(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(flag_id): Path<Uuid>,
    Json(input): Json<kivanta_payments::risk::ReviewInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::risk::review(&state.db, current.user.id, flag_id, input, &current.ctx)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Pause an organisation's payouts. Payouts already sent to MTN finish.
#[utoipa::path(post, operation_id = "control_payouts_pause", path = "/v1/admin/organizations/{organization_id}/payouts/pause", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = kivanta_payments::payouts::PauseInput,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn payouts_pause(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<kivanta_payments::payouts::PauseInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::payouts::pause(
        &state.db,
        current.user.id,
        organization_id,
        input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Resume an organisation's payouts after a staff pause.
#[utoipa::path(post, operation_id = "control_payouts_resume", path = "/v1/admin/organizations/{organization_id}/payouts/resume", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody)))]
pub async fn payouts_resume(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::payouts::resume(&state.db, current.user.id, organization_id, &current.ctx)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Daily reconciliation runs and any environment-wide payout pauses.
#[utoipa::path(get, operation_id = "control_reconciliation", path = "/v1/admin/reconciliation", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<kivanta_payments::reconciliation::ReconciliationOverview>), (status = 404, body = ErrorBody)))]
pub async fn reconciliation(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<kivanta_payments::reconciliation::ReconciliationOverview>>> {
    platform(&state, &current, PlatformPermission::TransactionsRead).await?;
    Ok(Data::new(
        kivanta_payments::reconciliation::overview(&state.db).await?,
    ))
}

/// Reconcile yesterday now (replaces that day's run). A mismatch pauses payouts.
#[utoipa::path(post, operation_id = "control_reconciliation_run", path = "/v1/admin/reconciliation/{environment}/run", tag = "admin",
    security(("session" = [])), params(("environment" = String, Path, description = "`sandbox` or `live`")),
    responses((status = 200, body = Data<kivanta_payments::reconciliation::ReconciliationRun>), (status = 404, body = ErrorBody)))]
pub async fn reconciliation_run(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(environment): Path<Environment>,
) -> ApiResult<Json<Data<kivanta_payments::reconciliation::ReconciliationRun>>> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    let snapshot = state.providers.snapshot();
    let mtn = kivanta_payments::reconciliation::adapters(&snapshot, environment);
    Ok(Data::new(
        kivanta_payments::reconciliation::run(
            &state.db,
            environment,
            chrono::Utc::now(),
            &mtn,
            Some((current.user.id, &current.ctx)),
        )
        .await?,
    ))
}

/// Resume an environment's payouts after a reconciliation mismatch is resolved.
#[utoipa::path(post, operation_id = "control_reconciliation_resume", path = "/v1/admin/reconciliation/{environment}/resume", tag = "admin",
    security(("session" = [])), params(("environment" = String, Path, description = "`sandbox` or `live`")),
    responses((status = 204), (status = 409, body = ErrorBody)))]
pub async fn reconciliation_resume(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(environment): Path<Environment>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::reconciliation::resume(&state.db, current.user.id, environment, &current.ctx)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Money held for payees, payouts under review, all payouts and paused organisations.
#[utoipa::path(get, operation_id = "control_payouts", path = "/v1/admin/payouts", tag = "admin",
    security(("session" = [])), params(kivanta_payments::payouts::ControlPayoutFilter),
    responses((status = 200, body = Data<kivanta_payments::payouts::ControlPayoutsOverview>), (status = 404, body = ErrorBody)))]
pub async fn payouts(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<kivanta_payments::payouts::ControlPayoutFilter>,
) -> ApiResult<Json<Data<kivanta_payments::payouts::ControlPayoutsOverview>>> {
    platform(&state, &current, PlatformPermission::TransactionsRead).await?;
    Ok(Data::new(
        kivanta_payments::payouts::control_overview(&state.db, &filter).await?,
    ))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RecheckResult {
    pub status: kivanta_payments::payouts::PayoutStatus,
}

/// Ask MTN again about a payout under review; settles it if MTN now knows.
#[utoipa::path(post, operation_id = "control_payout_recheck", path = "/v1/admin/payouts/{payout_id}/recheck", tag = "admin",
    security(("session" = [])), params(("payout_id" = Uuid, Path)),
    responses((status = 200, body = Data<RecheckResult>), (status = 409, body = ErrorBody)))]
pub async fn payout_recheck(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(payout_id): Path<Uuid>,
) -> ApiResult<Json<Data<RecheckResult>>> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    let snapshot = state.providers.snapshot();
    let status = kivanta_payments::payouts::control_recheck(
        &state.db,
        current.user.id,
        payout_id,
        |e, p| snapshot.payouts_for(e, p),
        &current.ctx,
    )
    .await?;
    Ok(Data::new(RecheckResult { status }))
}

/// Settle a payout under review from MTN's own records: paid (with MTN's
/// transaction id) or not sent (the money returns to the payee's balance).
#[utoipa::path(post, operation_id = "control_payout_resolve", path = "/v1/admin/payouts/{payout_id}/resolve", tag = "admin",
    security(("session" = [])), params(("payout_id" = Uuid, Path)), request_body = kivanta_payments::payouts::ResolvePayoutInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn payout_resolve(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(payout_id): Path<Uuid>,
    Json(input): Json<kivanta_payments::payouts::ResolvePayoutInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::payouts::control_resolve(
        &state.db,
        current.user.id,
        payout_id,
        input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- Refunds -------------------------------------------------------------------

/// The newest refunds of invoices paid after voiding; those under review first.
#[utoipa::path(get, operation_id = "control_refunds", path = "/v1/admin/refunds", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<kivanta_payments::refunds::ControlRefund>>), (status = 404, body = ErrorBody)))]
pub async fn refunds(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<kivanta_payments::refunds::ControlRefund>>>> {
    platform(&state, &current, PlatformPermission::TransactionsRead).await?;
    Ok(Data::new(
        kivanta_payments::refunds::control_list(&state.db).await?,
    ))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RefundRecheckResult {
    /// `succeeded`, `failed`, or still `review`.
    pub status: String,
}

/// Ask MTN again about a refund under review; settles it if MTN now knows.
#[utoipa::path(post, operation_id = "control_refund_recheck", path = "/v1/admin/refunds/{refund_id}/recheck", tag = "admin",
    security(("session" = [])), params(("refund_id" = Uuid, Path)),
    responses((status = 200, body = Data<RefundRecheckResult>), (status = 409, body = ErrorBody)))]
pub async fn refund_recheck(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(refund_id): Path<Uuid>,
) -> ApiResult<Json<Data<RefundRecheckResult>>> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    let snapshot = state.providers.snapshot();
    let status = kivanta_payments::refunds::control_recheck(
        &state.db,
        current.user.id,
        refund_id,
        |e, p| snapshot.payouts_for(e, p),
        &current.ctx,
    )
    .await?;
    Ok(Data::new(RefundRecheckResult { status }))
}

/// Settle a refund under review from MTN's own records: paid (with MTN's
/// transaction id) or not sent (the money returns to the business).
#[utoipa::path(post, operation_id = "control_refund_resolve", path = "/v1/admin/refunds/{refund_id}/resolve", tag = "admin",
    security(("session" = [])), params(("refund_id" = Uuid, Path)), request_body = kivanta_payments::payouts::ResolvePayoutInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn refund_resolve(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(refund_id): Path<Uuid>,
    Json(input): Json<kivanta_payments::payouts::ResolvePayoutInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::refunds::control_resolve(
        &state.db,
        current.user.id,
        refund_id,
        input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- Message templates ---------------------------------------------------------

/// Every organisation's message templates (at most 500).
#[utoipa::path(get, operation_id = "control_message_templates", path = "/v1/admin/message-templates", tag = "admin",
    security(("session" = [])), params(ControlTemplateFilter),
    responses((status = 200, body = Data<Vec<ControlMessageTemplate>>), (status = 404, body = ErrorBody)))]
pub async fn message_templates(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<ControlTemplateFilter>,
) -> ApiResult<Json<Data<Vec<ControlMessageTemplate>>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(
        message_templates::control_list(&state.db, &filter).await?,
    ))
}

/// Edit an organisation's template. Recorded in the audit log under your name.
#[utoipa::path(put, operation_id = "control_update_message_template", path = "/v1/admin/message-templates/{template_id}", tag = "admin",
    security(("session" = [])), params(("template_id" = Uuid, Path)), request_body = MessageTemplateInput,
    responses((status = 200, body = Data<MessageTemplate>), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update_message_template(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(template_id): Path<Uuid>,
    Json(input): Json<MessageTemplateInput>,
) -> ApiResult<Json<Data<MessageTemplate>>> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    Ok(Data::new(
        message_templates::control_update(
            &state.db,
            current.user.id,
            template_id,
            input,
            &current.ctx,
        )
        .await?,
    ))
}

/// Delete an organisation's template. Recorded in the audit log under your name.
#[utoipa::path(delete, operation_id = "control_delete_message_template", path = "/v1/admin/message-templates/{template_id}", tag = "admin",
    security(("session" = [])), params(("template_id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete_message_template(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(template_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    message_templates::control_delete(&state.db, current.user.id, template_id, &current.ctx)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Add one of Kivanta's default templates, available to every organisation.
#[utoipa::path(post, operation_id = "control_create_message_template", path = "/v1/admin/message-templates", tag = "admin",
    security(("session" = [])), request_body = MessageTemplateInput,
    responses((status = 201, body = Data<MessageTemplate>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create_message_template(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<MessageTemplateInput>,
) -> ApiResult<(StatusCode, Json<Data<MessageTemplate>>)> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    let row =
        message_templates::control_create(&state.db, current.user.id, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(row)))
}

/// Preview a template as a customer would get it (example values, business
/// shown as "Your business"). Nothing is sent.
#[utoipa::path(post, operation_id = "control_message_preview", path = "/v1/admin/message-previews", tag = "admin",
    security(("session" = [])), request_body = PreviewInput,
    responses((status = 200, body = Data<MessagePreview>), (status = 422, body = ErrorBody)))]
pub async fn preview_message(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<PreviewInput>,
) -> ApiResult<Json<Data<MessagePreview>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(
        message_templates::preview(&state.db, None, input, &state.config.app_base_url).await?,
    ))
}

// ---- Credit bundles -------------------------------------------------------------

/// Add a credit bundle; it goes on sale immediately.
#[utoipa::path(post, operation_id = "control_create_bundle", path = "/v1/admin/credit-bundles", tag = "admin",
    security(("session" = [])), request_body = CreateBundleInput,
    responses((status = 201, body = Data<Bundle>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create_bundle(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<CreateBundleInput>,
) -> ApiResult<(StatusCode, Json<Data<Bundle>>)> {
    platform(&state, &current, PlatformPermission::PricingManage).await?;
    let row = control::create_bundle(&state.db, current.user.id, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(row)))
}

/// Change a bundle's credits or price, or take it off sale. Past purchases keep
/// what they were bought at.
#[utoipa::path(put, operation_id = "control_update_bundle", path = "/v1/admin/credit-bundles/{code}", tag = "admin",
    security(("session" = [])), params(("code" = String, Path)), request_body = UpdateBundleInput,
    responses((status = 200, body = Data<Bundle>), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update_bundle(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(code): Path<String>,
    Json(input): Json<UpdateBundleInput>,
) -> ApiResult<Json<Data<Bundle>>> {
    platform(&state, &current, PlatformPermission::PricingManage).await?;
    Ok(Data::new(
        control::update_bundle(&state.db, current.user.id, &code, input, &current.ctx).await?,
    ))
}

/// An organisation's plan, overrides, add-ons, usage and holding period.
#[utoipa::path(get, operation_id = "control_organization_plan", path = "/v1/admin/organizations/{organization_id}/plan", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<kivanta_payments::plan_admin::OrganizationPlan>), (status = 404, body = ErrorBody)))]
pub async fn organization_plan(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<kivanta_payments::plan_admin::OrganizationPlan>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(
        kivanta_payments::plan_admin::organization_plan(&state.db, organization_id).await?,
    ))
}

/// Move an organisation to a plan (Enterprise included). Dearer plans apply at
/// once with proration; cheaper ones from the 1st of next month.
#[utoipa::path(put, operation_id = "control_organization_plan_change", path = "/v1/admin/organizations/{organization_id}/plan", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = kivanta_payments::plan_admin::StaffPlanInput,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn organization_plan_change(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<kivanta_payments::plan_admin::StaffPlanInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::plan_admin::change_plan(
        &state.db,
        current.user.id,
        organization_id,
        input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Replace an organisation's plan overrides (Enterprise terms); an empty body clears them.
#[utoipa::path(put, operation_id = "control_organization_plan_overrides", path = "/v1/admin/organizations/{organization_id}/plan/overrides", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = kivanta_payments::plan_admin::OverridesInput,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn organization_plan_overrides(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<kivanta_payments::plan_admin::OverridesInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::plan_admin::set_overrides(
        &state.db,
        current.user.id,
        organization_id,
        input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Set how many of an add-on an organisation has (0 removes it).
#[utoipa::path(put, operation_id = "control_organization_addon", path = "/v1/admin/organizations/{organization_id}/plan/addons/{addon_code}", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("addon_code" = String, Path)), request_body = kivanta_payments::plan_admin::AddonInput,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn organization_addon(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, addon_code)): Path<(Uuid, String)>,
    Json(input): Json<kivanta_payments::plan_admin::AddonInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::plan_admin::set_addon(
        &state.db,
        current.user.id,
        organization_id,
        &addon_code,
        input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Fix an organisation's holding period, or (`hold_hours: null`) return it to the earned rule.
#[utoipa::path(put, operation_id = "control_organization_hold", path = "/v1/admin/organizations/{organization_id}/hold", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = kivanta_payments::plan_admin::HoldInput,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn organization_hold(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<kivanta_payments::plan_admin::HoldInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    kivanta_payments::plan_admin::set_hold(
        &state.db,
        current.user.id,
        organization_id,
        input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
