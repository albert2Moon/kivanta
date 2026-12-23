//! Payments: the developer API (API key auth), provider callbacks, and the
//! dashboard views of payments and webhook endpoints (session auth).

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, Utc};
use kivanta_access::Permission;
use kivanta_payments::{
    deliveries::{self, Delivery},
    endpoints::{
        self, CreateEndpointInput, CreatedEndpoint, EndpointStatusInput, RotateSecretInput,
        RotatedSecret, WebhookEndpoint,
    },
    engine::{self, CreatePaymentInput, Payment, PaymentDetail},
    refunds::{self, Refund, RefundInput},
};
use kivanta_projects::Environment;
use kivanta_providers::ProviderId;
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ApiKeyAuth, CurrentUser, Json, Path, Query},
    routes::{Data, projects::project_access},
    state::AppState,
};

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct PaymentListQuery {
    /// 1–100, default 25.
    pub limit: Option<i64>,
    /// Only payments created before this time (for paging).
    pub before: Option<DateTime<Utc>>,
    /// Dashboard only: `sandbox` or `live`. Default: both.
    pub environment: Option<Environment>,
}

/// Request a payment from a customer's mobile money account.
///
/// Requires an `Idempotency-Key` header: retrying with the same key and body
/// returns the original payment (200) instead of charging twice. The response
/// is never `succeeded`: poll `GET /v1/payments/{id}` or use webhooks.
#[utoipa::path(post, operation_id = "payments_create", path = "/v1/payments", tag = "payments",
    security(("api_key" = [])), request_body = CreatePaymentInput,
    params(("Idempotency-Key" = String, Header, description = "1–255 visible ASCII characters, unique per payment")),
    responses(
        (status = 201, body = Data<Payment>, description = "Created and sent to the provider"),
        (status = 200, body = Data<Payment>, description = "Replay of an earlier request with the same key"),
        (status = 409, body = ErrorBody, description = "Key reused with a different body, or provider not available"),
        (status = 422, body = ErrorBody),
        (status = 401, body = ErrorBody),
    ))]
pub async fn create(
    State(state): State<AppState>,
    ApiKeyAuth(principal): ApiKeyAuth,
    headers: HeaderMap,
    Json(input): Json<CreatePaymentInput>,
) -> ApiResult<(StatusCode, Json<Data<Payment>>)> {
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let (payment, created) = engine::create(
        &state.db,
        &state.providers.payments(),
        &principal,
        key,
        input,
    )
    .await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Data::new(payment)))
}

#[utoipa::path(get, operation_id = "payments_get", path = "/v1/payments/{payment_id}", tag = "payments",
    security(("api_key" = [])), params(("payment_id" = Uuid, Path)),
    responses((status = 200, body = Data<Payment>), (status = 404, body = ErrorBody), (status = 401, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    ApiKeyAuth(principal): ApiKeyAuth,
    Path(payment_id): Path<Uuid>,
) -> ApiResult<Json<Data<Payment>>> {
    Ok(Data::new(
        engine::get_for_key(&state.db, &principal, payment_id).await?,
    ))
}

/// Payments made with keys of the same project and environment, newest first.
#[utoipa::path(get, operation_id = "payments_list", path = "/v1/payments", tag = "payments",
    security(("api_key" = [])), params(PaymentListQuery),
    responses((status = 200, body = Data<Vec<Payment>>), (status = 401, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    ApiKeyAuth(principal): ApiKeyAuth,
    Query(query): Query<PaymentListQuery>,
) -> ApiResult<Json<Data<Vec<Payment>>>> {
    Ok(Data::new(
        engine::list_for_key(
            &state.db,
            &principal,
            query.limit.unwrap_or(25),
            query.before,
        )
        .await?,
    ))
}

/// Provider callback. Never trusted: it only makes the worker check the payment's
/// status with the provider now. Always answers 200 so nothing is revealed.
#[utoipa::path(post, operation_id = "payments_provider_callback", path = "/v1/provider-callbacks/{provider}", tag = "payments",
    params(("provider" = ProviderId, Path)), request_body(content = String, content_type = "application/json"),
    responses((status = 200)))]
pub async fn provider_callback(
    State(state): State<AppState>,
    Path(provider): Path<ProviderId>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    for environment in [Environment::Sandbox, Environment::Live] {
        let providers = state.providers.payments();
        let Some(adapter) = providers.router(environment).provider(provider) else {
            continue;
        };
        if let Ok(callback) = adapter.verify_callback(&headers, &body)
            && let Ok(id) = Uuid::parse_str(&callback.reference)
        {
            if let Err(err) = engine::check_now(&state.db, id).await {
                tracing::error!(error = ?err, "callback handling failed");
            }
            break;
        }
    }
    StatusCode::OK
}

#[utoipa::path(get, operation_id = "projects_list_payments", path = "/v1/projects/{project_id}/payments", tag = "payments",
    security(("session" = [])), params(("project_id" = Uuid, Path), PaymentListQuery),
    responses((status = 200, body = Data<Vec<Payment>>), (status = 404, body = ErrorBody)))]
pub async fn project_payments(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
    Query(query): Query<PaymentListQuery>,
) -> ApiResult<Json<Data<Vec<Payment>>>> {
    let access = project_access(&state, &current, project_id, Permission::TransactionsRead).await?;
    Ok(Data::new(
        engine::list_for_project(
            &state.db,
            &access,
            project_id,
            query.environment,
            query.limit.unwrap_or(50),
            query.before,
        )
        .await?,
    ))
}

#[utoipa::path(get, operation_id = "projects_get_payment", path = "/v1/projects/{project_id}/payments/{payment_id}", tag = "payments",
    security(("session" = [])), params(("project_id" = Uuid, Path), ("payment_id" = Uuid, Path)),
    responses((status = 200, body = Data<PaymentDetail>), (status = 404, body = ErrorBody)))]
pub async fn project_payment(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((project_id, payment_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<PaymentDetail>>> {
    let access = project_access(&state, &current, project_id, Permission::TransactionsRead).await?;
    Ok(Data::new(
        engine::detail_for_project(&state.db, &access, project_id, payment_id).await?,
    ))
}

#[utoipa::path(get, operation_id = "projects_list_webhook_endpoints", path = "/v1/projects/{project_id}/webhook-endpoints", tag = "webhooks",
    security(("session" = [])), params(("project_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<WebhookEndpoint>>), (status = 404, body = ErrorBody)))]
pub async fn list_endpoints(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<WebhookEndpoint>>>> {
    let access = project_access(&state, &current, project_id, Permission::WebhooksRead).await?;
    Ok(Data::new(
        endpoints::list(&state.db, &access, project_id).await?,
    ))
}

/// Add an endpoint. The signing `secret` is returned only in this response.
#[utoipa::path(post, operation_id = "projects_create_webhook_endpoint", path = "/v1/projects/{project_id}/webhook-endpoints", tag = "webhooks",
    security(("session" = [])), params(("project_id" = Uuid, Path)), request_body = CreateEndpointInput,
    responses((status = 201, body = Data<CreatedEndpoint>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn create_endpoint(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
    Json(input): Json<CreateEndpointInput>,
) -> ApiResult<(StatusCode, Json<Data<CreatedEndpoint>>)> {
    let access = project_access(&state, &current, project_id, Permission::WebhooksManage).await?;
    let created = endpoints::create(
        &state.db,
        &access,
        &state.secrets,
        project_id,
        input,
        &current.ctx,
    )
    .await?;
    Ok((StatusCode::CREATED, Data::new(created)))
}

/// Disable or re-enable an endpoint.
#[utoipa::path(post, operation_id = "projects_set_webhook_endpoint_status", path = "/v1/projects/{project_id}/webhook-endpoints/{endpoint_id}/status", tag = "webhooks",
    security(("session" = [])), params(("project_id" = Uuid, Path), ("endpoint_id" = Uuid, Path)), request_body = EndpointStatusInput,
    responses((status = 200, body = Data<WebhookEndpoint>), (status = 404, body = ErrorBody)))]
pub async fn set_endpoint_status(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((project_id, endpoint_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<EndpointStatusInput>,
) -> ApiResult<Json<Data<WebhookEndpoint>>> {
    let access = project_access(&state, &current, project_id, Permission::WebhooksManage).await?;
    Ok(Data::new(
        endpoints::set_status(
            &state.db,
            &access,
            project_id,
            endpoint_id,
            input,
            &current.ctx,
        )
        .await?,
    ))
}

/// Replace the signing secret. The new `secret` is returned only in this response.
/// The previous secret keeps signing alongside it for `previous_secret_valid_hours`.
#[utoipa::path(post, operation_id = "projects_rotate_webhook_secret", path = "/v1/projects/{project_id}/webhook-endpoints/{endpoint_id}/rotate-secret", tag = "webhooks",
    security(("session" = [])), params(("project_id" = Uuid, Path), ("endpoint_id" = Uuid, Path)), request_body = RotateSecretInput,
    responses((status = 200, body = Data<RotatedSecret>), (status = 422, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn rotate_endpoint_secret(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((project_id, endpoint_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<RotateSecretInput>,
) -> ApiResult<Json<Data<RotatedSecret>>> {
    let access = project_access(&state, &current, project_id, Permission::WebhooksManage).await?;
    Ok(Data::new(
        endpoints::rotate_secret(
            &state.db,
            &access,
            &state.secrets,
            project_id,
            endpoint_id,
            input,
            &current.ctx,
        )
        .await?,
    ))
}

#[utoipa::path(get, operation_id = "projects_list_webhook_deliveries", path = "/v1/projects/{project_id}/webhook-endpoints/{endpoint_id}/deliveries", tag = "webhooks",
    security(("session" = [])), params(("project_id" = Uuid, Path), ("endpoint_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<Delivery>>), (status = 404, body = ErrorBody)))]
pub async fn list_deliveries(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((project_id, endpoint_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<Vec<Delivery>>>> {
    let access = project_access(&state, &current, project_id, Permission::WebhooksRead).await?;
    Ok(Data::new(
        deliveries::list_for_endpoint(&state.db, &access, project_id, endpoint_id).await?,
    ))
}

/// Refund all or part of a successful payment.
///
/// Leave out `amount_minor` to refund everything not yet refunded. Requires an
/// `Idempotency-Key` header. The payer gets the amount back from the payee's
/// balance; the network's transfer fee is also taken from it. Refunds above
/// Kivanta's approval threshold start `awaiting_approval` until an owner or
/// admin approves them in the dashboard. You get `refund.succeeded` or
/// `refund.failed` webhooks when the network answers.
#[utoipa::path(post, operation_id = "payments_refund", path = "/v1/payments/{payment_id}/refunds", tag = "payments",
    security(("api_key" = [])), request_body = RefundInput,
    params(("payment_id" = Uuid, Path),
        ("Idempotency-Key" = String, Header, description = "1–255 visible ASCII characters, unique per refund")),
    responses(
        (status = 201, body = Data<Refund>, description = "Created (queued or awaiting approval)"),
        (status = 200, body = Data<Refund>, description = "Replay of an earlier request with the same key"),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "Not refundable now: not succeeded, already refunded in full, balance too low, or key reused for a different refund"),
        (status = 422, body = ErrorBody),
        (status = 401, body = ErrorBody),
    ))]
pub async fn refund(
    State(state): State<AppState>,
    ApiKeyAuth(principal): ApiKeyAuth,
    Path(payment_id): Path<Uuid>,
    headers: HeaderMap,
    Json(input): Json<RefundInput>,
) -> ApiResult<(StatusCode, Json<Data<Refund>>)> {
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let (refund, created) =
        refunds::request_from_api(&state.db, &principal, payment_id, input, key).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Data::new(refund)))
}

/// A payment's refunds, oldest first.
#[utoipa::path(get, operation_id = "payments_refunds", path = "/v1/payments/{payment_id}/refunds", tag = "payments",
    security(("api_key" = [])), params(("payment_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<Refund>>), (status = 404, body = ErrorBody), (status = 401, body = ErrorBody)))]
pub async fn refunds_list(
    State(state): State<AppState>,
    ApiKeyAuth(principal): ApiKeyAuth,
    Path(payment_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<Refund>>>> {
    Ok(Data::new(
        refunds::list_for_api(&state.db, &principal, payment_id).await?,
    ))
}
