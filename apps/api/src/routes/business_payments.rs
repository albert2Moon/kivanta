//! Business payments (session) and the public payment-link checkout (no auth).

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::Error;
use kivanta_payments::{
    business::{self, PaymentFilter, PaymentSummary, RequestPaymentInput},
    engine::{Payment, PaymentDetail},
    invoice_reminders::{self, InvoiceReminder},
    invoices::{self, CreateInvoiceInput, Invoice},
    links::{
        self, CreateLinkInput, LinkStatusInput, PaymentLink, PublicLink, PublicPayInput,
        PublicPayment,
    },
    refunds::{self, LatePaymentInput},
    refunds::{OrganizationRefund, Refund, RefundDecisionInput, RefundInput, RefundListQuery},
    reports::{self, DailyReport, ReportRange},
};
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ClientContext, CurrentUser, Json, Path, Query},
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

/// Ask a customer to pay: a prompt is sent to their phone. Requires an
/// `Idempotency-Key` header (the dashboard sends one per form submission).
#[utoipa::path(post, operation_id = "business_request_payment", path = "/v1/organizations/{organization_id}/payments", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = RequestPaymentInput,
    responses((status = 201, body = Data<Payment>), (status = 200, body = Data<Payment>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn request_payment(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    headers: HeaderMap,
    Json(input): Json<RequestPaymentInput>,
) -> ApiResult<(StatusCode, Json<Data<Payment>>)> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::PaymentsCreate,
    )
    .await?;
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let (payment, created) = business::request(
        &state.db,
        &state.providers.payments(),
        &access,
        key,
        input,
        &current.ctx,
    )
    .await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Data::new(payment)))
}

#[utoipa::path(get, operation_id = "business_list_payments", path = "/v1/organizations/{organization_id}/payments", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), PaymentFilter),
    responses((status = 200, body = Data<Vec<Payment>>), (status = 404, body = ErrorBody)))]
pub async fn list_payments(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(filter): Query<PaymentFilter>,
) -> ApiResult<Json<Data<Vec<Payment>>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(
        business::list(&state.db, &access, &filter).await?,
    ))
}

#[utoipa::path(get, operation_id = "business_get_payment", path = "/v1/organizations/{organization_id}/payments/{payment_id}", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("payment_id" = Uuid, Path)),
    responses((status = 200, body = Data<PaymentDetail>), (status = 404, body = ErrorBody)))]
pub async fn get_payment(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, payment_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<PaymentDetail>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(
        business::detail(&state.db, &access, payment_id).await?,
    ))
}

#[utoipa::path(get, operation_id = "business_payment_summary", path = "/v1/organizations/{organization_id}/payment-summary", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<PaymentSummary>), (status = 404, body = ErrorBody)))]
pub async fn summary(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<PaymentSummary>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(business::summary(&state.db, &access).await?))
}

#[utoipa::path(get, operation_id = "business_list_payment_links", path = "/v1/organizations/{organization_id}/payment-links", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<PaymentLink>>), (status = 404, body = ErrorBody)))]
pub async fn list_links(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<PaymentLink>>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(links::list(&state.db, &access).await?))
}

#[utoipa::path(post, operation_id = "business_create_payment_link", path = "/v1/organizations/{organization_id}/payment-links", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = CreateLinkInput,
    responses((status = 201, body = Data<PaymentLink>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create_link(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<CreateLinkInput>,
) -> ApiResult<(StatusCode, Json<Data<PaymentLink>>)> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::PaymentsCreate,
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Data::new(links::create(&state.db, &access, input, &current.ctx).await?),
    ))
}

/// Disable or re-enable a link. Disabled links stop accepting payments.
#[utoipa::path(post, operation_id = "business_set_payment_link_status", path = "/v1/organizations/{organization_id}/payment-links/{link_id}/status", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("link_id" = Uuid, Path)), request_body = LinkStatusInput,
    responses((status = 200, body = Data<PaymentLink>), (status = 404, body = ErrorBody)))]
pub async fn set_link_status(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, link_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<LinkStatusInput>,
) -> ApiResult<Json<Data<PaymentLink>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::PaymentsCreate,
    )
    .await?;
    Ok(Data::new(
        links::set_status(&state.db, &access, link_id, input, &current.ctx).await?,
    ))
}

/// The branch's QR code payment link, created on first request.
#[utoipa::path(post, operation_id = "business_branch_qr", path = "/v1/organizations/{organization_id}/branches/{branch_id}/qr-link", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("branch_id" = Uuid, Path)),
    responses((status = 200, body = Data<PaymentLink>), (status = 422, body = ErrorBody)))]
pub async fn branch_qr(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, branch_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<PaymentLink>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::PaymentsCreate,
    )
    .await?;
    Ok(Data::new(
        links::branch_qr(&state.db, &access, branch_id, &current.ctx).await?,
    ))
}

fn limit(state: &AppState, ctx: &kivanta_core::RequestContext, what: &str) -> Result<(), Error> {
    let key = format!(
        "{what}:ip:{}",
        ctx.ip_address.as_deref().unwrap_or("unknown")
    );
    state
        .auth_limiter
        .check(&key)
        .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })
}

#[utoipa::path(get, operation_id = "public_get_payment_link", path = "/v1/public/payment-links/{slug}", tag = "public",
    params(("slug" = String, Path)), responses((status = 200, body = Data<PublicLink>), (status = 404, body = ErrorBody)))]
pub async fn public_link(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> ApiResult<Json<Data<PublicLink>>> {
    Ok(Data::new(links::public_get(&state.db, &slug).await?))
}

/// Pay through a link: sends an approval prompt to the payer's phone.
#[utoipa::path(post, operation_id = "public_pay_payment_link", path = "/v1/public/payment-links/{slug}/payments", tag = "public",
    params(("slug" = String, Path)), request_body = PublicPayInput,
    responses((status = 200, body = Data<PublicPayment>), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn public_pay(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Path(slug): Path<String>,
    Json(input): Json<PublicPayInput>,
) -> ApiResult<Json<Data<PublicPayment>>> {
    limit(&state, &ctx, "checkout")?;
    Ok(Data::new(
        links::public_pay(&state.db, &state.providers.payments(), &slug, input).await?,
    ))
}

#[utoipa::path(get, operation_id = "public_payment_status", path = "/v1/public/payment-links/{slug}/payments/{payment_id}", tag = "public",
    params(("slug" = String, Path), ("payment_id" = Uuid, Path)),
    responses((status = 200, body = Data<PublicPayment>), (status = 404, body = ErrorBody)))]
pub async fn public_status(
    State(state): State<AppState>,
    Path((slug, payment_id)): Path<(String, Uuid)>,
) -> ApiResult<Json<Data<PublicPayment>>> {
    Ok(Data::new(
        links::public_status(&state.db, &slug, payment_id).await?,
    ))
}

#[utoipa::path(get, operation_id = "business_list_invoices", path = "/v1/organizations/{organization_id}/invoices", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<Invoice>>), (status = 404, body = ErrorBody)))]
pub async fn list_invoices(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<Invoice>>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(invoices::list(&state.db, &access).await?))
}

#[utoipa::path(post, operation_id = "business_create_invoice", path = "/v1/organizations/{organization_id}/invoices", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = CreateInvoiceInput,
    responses((status = 201, body = Data<Invoice>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create_invoice(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<CreateInvoiceInput>,
) -> ApiResult<(StatusCode, Json<Data<Invoice>>)> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::PaymentsCreate,
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Data::new(invoices::create(&state.db, &access, input, &current.ctx).await?),
    ))
}

#[utoipa::path(get, operation_id = "business_get_invoice", path = "/v1/organizations/{organization_id}/invoices/{invoice_id}", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invoice_id" = Uuid, Path)),
    responses((status = 200, body = Data<Invoice>), (status = 404, body = ErrorBody)))]
pub async fn get_invoice(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invoice_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<Invoice>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(
        invoices::get(&state.db, &access, invoice_id).await?,
    ))
}

/// Void an open invoice; its payment link stops working.
#[utoipa::path(post, operation_id = "business_void_invoice", path = "/v1/organizations/{organization_id}/invoices/{invoice_id}/void", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invoice_id" = Uuid, Path)),
    responses((status = 200, body = Data<Invoice>), (status = 409, body = ErrorBody)))]
pub async fn void_invoice(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invoice_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<Invoice>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::PaymentsCreate,
    )
    .await?;
    Ok(Data::new(
        invoices::void(&state.db, &access, invoice_id, &current.ctx).await?,
    ))
}

/// Keep or refund a payment that arrived after the invoice was voided.
#[utoipa::path(post, operation_id = "business_decide_late_payment", path = "/v1/organizations/{organization_id}/invoices/{invoice_id}/late-payment", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invoice_id" = Uuid, Path)),
    request_body = LatePaymentInput,
    responses((status = 200, body = Data<Invoice>), (status = 409, body = ErrorBody)))]
pub async fn decide_late_payment(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invoice_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<LatePaymentInput>,
) -> ApiResult<Json<Data<Invoice>>> {
    let access = access(&state, &current, organization_id, Permission::PayoutsManage).await?;
    Ok(Data::new(
        refunds::decide(&state.db, &access, invoice_id, input, &current.ctx).await?,
    ))
}

/// The invoice's reminders to the customer, newest first.
#[utoipa::path(get, operation_id = "business_invoice_reminders", path = "/v1/organizations/{organization_id}/invoices/{invoice_id}/reminders", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invoice_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<InvoiceReminder>>), (status = 404, body = ErrorBody)))]
pub async fn invoice_reminders(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invoice_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<Vec<InvoiceReminder>>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(
        invoice_reminders::list(&state.db, &access, invoice_id).await?,
    ))
}

/// Remind the customer now, by SMS (or email when the invoice has no phone
/// number). Uses the business's credits; at most one an hour per invoice.
#[utoipa::path(post, operation_id = "business_send_invoice_reminder", path = "/v1/organizations/{organization_id}/invoices/{invoice_id}/reminders", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invoice_id" = Uuid, Path)),
    responses((status = 201, body = Data<InvoiceReminder>), (status = 409, body = ErrorBody, description = "Not open, sent recently, or no credits"),
        (status = 422, body = ErrorBody)))]
pub async fn send_invoice_reminder(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invoice_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<Data<InvoiceReminder>>)> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsManage,
    )
    .await?;
    let reminder = invoice_reminders::send_now(
        &state.db,
        &access,
        invoice_id,
        &state.config.app_base_url,
        &current.ctx,
    )
    .await?;
    Ok((StatusCode::CREATED, Data::new(reminder)))
}

#[utoipa::path(get, operation_id = "business_daily_report", path = "/v1/organizations/{organization_id}/reports/daily", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ReportRange),
    responses((status = 200, body = Data<DailyReport>), (status = 422, body = ErrorBody)))]
pub async fn daily_report(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(range): Query<ReportRange>,
) -> ApiResult<Json<Data<DailyReport>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(reports::daily(&state.db, &access, &range).await?))
}

/// Payments in the range as CSV (payer numbers masked).
#[utoipa::path(get, operation_id = "business_transactions_csv", path = "/v1/organizations/{organization_id}/reports/transactions.csv", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ReportRange),
    responses((status = 200, content_type = "text/csv", body = String), (status = 422, body = ErrorBody)))]
pub async fn transactions_csv(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(range): Query<ReportRange>,
) -> ApiResult<([(axum::http::HeaderName, String); 3], String)> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    let csv = reports::transactions_csv(&state.db, &access, &range).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "text/csv; charset=utf-8".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"kivanta-transactions-{}-to-{}.csv\"",
                    range.from, range.to
                ),
            ),
            (axum::http::header::CACHE_CONTROL, "no-store".to_owned()),
        ],
        csv,
    ))
}

// ---- Refunds --------------------------------------------------------------------------

/// Refund all or part of a successful payment of this organisation (business
/// or any of its projects). Owners and admins. Requires an `Idempotency-Key`.
/// Refunds above the approval threshold start `awaiting_approval`.
#[utoipa::path(post, operation_id = "organization_refund_payment", path = "/v1/organizations/{organization_id}/payments/{payment_id}/refunds", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("payment_id" = Uuid, Path),
        ("Idempotency-Key" = String, Header, description = "1–255 visible ASCII characters, unique per refund")),
    request_body = RefundInput,
    responses((status = 201, body = Data<Refund>), (status = 200, body = Data<Refund>, description = "Replay"),
        (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody),
        (status = 422, body = ErrorBody)))]
pub async fn refund_payment(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, payment_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Json(input): Json<RefundInput>,
) -> ApiResult<(StatusCode, Json<Data<Refund>>)> {
    let access = access(&state, &current, organization_id, Permission::RefundsManage).await?;
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let (refund, created) =
        refunds::request_from_dashboard(&state.db, &access, payment_id, input, key, &current.ctx)
            .await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Data::new(refund)))
}

/// The organisation's newest payment refunds; those awaiting approval first.
#[utoipa::path(get, operation_id = "organization_refunds", path = "/v1/organizations/{organization_id}/refunds", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), RefundListQuery),
    responses((status = 200, body = Data<Vec<OrganizationRefund>>), (status = 403, body = ErrorBody)))]
pub async fn list_refunds(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(query): Query<RefundListQuery>,
) -> ApiResult<Json<Data<Vec<OrganizationRefund>>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::TransactionsRead,
    )
    .await?;
    Ok(Data::new(
        refunds::list_for_organization(&state.db, &access, query.status.as_deref()).await?,
    ))
}

/// Approve (send) or reject a refund awaiting approval. The person who asked
/// for it can reject (cancel) it but not approve it.
#[utoipa::path(post, operation_id = "organization_decide_refund", path = "/v1/organizations/{organization_id}/refunds/{refund_id}/decision", tag = "business-payments",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("refund_id" = Uuid, Path)),
    request_body = RefundDecisionInput,
    responses((status = 200, body = Data<Refund>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)))]
pub async fn decide_refund(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, refund_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<RefundDecisionInput>,
) -> ApiResult<Json<Data<Refund>>> {
    let access = access(&state, &current, organization_id, Permission::RefundsManage).await?;
    Ok(Data::new(
        refunds::decide_refund(&state.db, &access, refund_id, input, &current.ctx).await?,
    ))
}
