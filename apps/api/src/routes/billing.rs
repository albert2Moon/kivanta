//! Kivanta's own billing: plans, invoices and paying them (session auth), and
//! the Control view (platform staff).

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
};
use kivanta_access::{MembershipAccess, Permission, PlatformPermission};
use kivanta_core::Error;
use kivanta_payments::billing::{
    self, BillingInvoice, BillingOverview, ChoosePlanInput, ControlBillingOverview,
    PayInvoiceInput, PlanQuote, VoidBillingInvoiceInput,
};
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path},
    routes::Data,
    state::AppState,
};

async fn access(
    state: &AppState,
    current: &CurrentUser,
    organization_id: Uuid,
    permission: Permission,
) -> Result<MembershipAccess, Error> {
    kivanta_access::require_org_permission(&state.db, current.user.id, organization_id, permission)
        .await
}

#[utoipa::path(get, operation_id = "billing_overview", path = "/v1/organizations/{organization_id}/billing", tag = "billing",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<BillingOverview>), (status = 403, body = ErrorBody)))]
pub async fn overview(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<BillingOverview>>> {
    let access = access(&state, &current, organization_id, Permission::BillingRead).await?;
    Ok(Data::new(billing::overview(&state.db, &access).await?))
}

/// Choose or change the plan. Cheaper plans start next month; dearer ones at
/// once, or for a verified business once the upgrade invoice is paid.
#[utoipa::path(put, operation_id = "billing_choose_plan", path = "/v1/organizations/{organization_id}/billing/subscription", tag = "billing",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = ChoosePlanInput,
    responses((status = 200, body = Data<BillingOverview>), (status = 422, body = ErrorBody)))]
pub async fn choose_plan(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<ChoosePlanInput>,
) -> ApiResult<Json<Data<BillingOverview>>> {
    let access = access(&state, &current, organization_id, Permission::BillingManage).await?;
    Ok(Data::new(
        billing::choose_plan(&state.db, &access, input, &current.ctx).await?,
    ))
}

#[derive(Debug, serde::Deserialize, utoipa::IntoParams)]
pub struct QuoteQuery {
    pub plan: String,
}

/// What choosing a plan would do and cost now, before confirming.
#[utoipa::path(get, operation_id = "billing_quote", path = "/v1/organizations/{organization_id}/billing/quote", tag = "billing",
    security(("session" = [])), params(("organization_id" = Uuid, Path), QuoteQuery),
    responses((status = 200, body = Data<PlanQuote>), (status = 422, body = ErrorBody)))]
pub async fn quote(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    axum::extract::Query(q): axum::extract::Query<QuoteQuery>,
) -> ApiResult<Json<Data<PlanQuote>>> {
    let access = access(&state, &current, organization_id, Permission::BillingRead).await?;
    Ok(Data::new(
        billing::quote(&state.db, &access, &q.plan).await?,
    ))
}

/// Drop an upgrade that is still waiting for payment.
#[utoipa::path(delete, operation_id = "billing_cancel_upgrade", path = "/v1/organizations/{organization_id}/billing/upgrade", tag = "billing",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<BillingOverview>), (status = 409, body = ErrorBody)))]
pub async fn cancel_upgrade(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<BillingOverview>>> {
    let access = access(&state, &current, organization_id, Permission::BillingManage).await?;
    Ok(Data::new(
        billing::cancel_upgrade(&state.db, &access, &current.ctx).await?,
    ))
}

/// Cancel the plan: no further invoices. Open invoices stay payable.
#[utoipa::path(delete, operation_id = "billing_cancel", path = "/v1/organizations/{organization_id}/billing/subscription", tag = "billing",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<BillingOverview>), (status = 409, body = ErrorBody)))]
pub async fn cancel(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<BillingOverview>>> {
    let access = access(&state, &current, organization_id, Permission::BillingManage).await?;
    Ok(Data::new(
        billing::cancel(&state.db, &access, &current.ctx).await?,
    ))
}

#[utoipa::path(get, operation_id = "billing_invoice", path = "/v1/organizations/{organization_id}/billing/invoices/{invoice_id}", tag = "billing",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invoice_id" = Uuid, Path)),
    responses((status = 200, body = Data<BillingInvoice>), (status = 404, body = ErrorBody)))]
pub async fn invoice(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invoice_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<BillingInvoice>>> {
    let access = access(&state, &current, organization_id, Permission::BillingRead).await?;
    Ok(Data::new(
        billing::invoice(&state.db, &access, invoice_id).await?,
    ))
}

/// Pay an open invoice with MTN Mobile Money or Airtel Money. Requires an
/// `Idempotency-Key`. The invoice is marked paid only when the network confirms.
#[utoipa::path(post, operation_id = "billing_pay_invoice", path = "/v1/organizations/{organization_id}/billing/invoices/{invoice_id}/pay", tag = "billing",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invoice_id" = Uuid, Path)), request_body = PayInvoiceInput,
    responses((status = 200, body = Data<BillingInvoice>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn pay(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invoice_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Json(input): Json<PayInvoiceInput>,
) -> ApiResult<Json<Data<BillingInvoice>>> {
    let access = access(&state, &current, organization_id, Permission::BillingManage).await?;
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    Ok(Data::new(
        billing::pay(
            &state.db,
            &state.providers.payments(),
            &access,
            key,
            invoice_id,
            input,
            &current.ctx,
        )
        .await?,
    ))
}

#[utoipa::path(get, operation_id = "control_billing", path = "/v1/admin/billing", tag = "admin",
    security(("session" = [])), responses((status = 200, body = Data<ControlBillingOverview>), (status = 404, body = ErrorBody)))]
pub async fn control_overview(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<ControlBillingOverview>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::PricingManage,
    )
    .await?;
    Ok(Data::new(billing::control_overview(&state.db).await?))
}

#[utoipa::path(post, operation_id = "control_billing_void", path = "/v1/admin/billing/invoices/{invoice_id}/void", tag = "admin",
    security(("session" = [])), params(("invoice_id" = Uuid, Path)), request_body = VoidBillingInvoiceInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn control_void(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(invoice_id): Path<Uuid>,
    Json(input): Json<VoidBillingInvoiceInput>,
) -> ApiResult<StatusCode> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::PricingManage,
    )
    .await?;
    billing::control_void(&state.db, current.user.id, invoice_id, input, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Kivanta's plans, fees and add-ons, for the public pricing page. No sign-in.
#[utoipa::path(get, operation_id = "public_pricing", path = "/v1/public/pricing", tag = "billing",
    responses((status = 200, body = Data<billing::PublicPricing>)))]
pub async fn public_pricing() -> Json<Data<billing::PublicPricing>> {
    Data::new(billing::public_pricing())
}
