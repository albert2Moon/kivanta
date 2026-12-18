//! Control (platform staff) views of payments, providers, webhooks, messages
//! and credits. Authorised by platform roles only.

use axum::{extract::State, http::StatusCode};
use kivanta_access::PlatformPermission;
use kivanta_payments::{
    control::{
        self, ControlCreditsOverview, ControlEndpoint, ControlPayment, ControlPaymentFilter,
        FailedDelivery, NotificationsOverview, ProvidersOverview,
    },
    engine::PaymentDetail,
};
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
