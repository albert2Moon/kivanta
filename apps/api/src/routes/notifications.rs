//! Messages (SMS and email), credit bundles and notification settings.

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::Error;
use kivanta_notifications::{
    CreditKind,
    credits::CreditTransaction,
    messages::{
        self, Message, MessageDetail, MessageFilter, MessageSource, SendMessageInput, Sender,
    },
};
use kivanta_payments::{
    credits::{self, BuyBundleInput, CreditPurchase, CreditsOverview, NotificationSettings},
    message_templates::{
        self, MessagePreview, MessageTemplate, MessageTemplateInput, PreviewInput, TemplateLibrary,
    },
    project_credits::{self, MoveCreditsInput, ProjectCredits},
};
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ApiKeyAuth, CurrentUser, Json, Path, Query},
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

// ---- Developer API (API key) -------------------------------------------------

/// Send an SMS or email. Uses the organisation's credits for the key's
/// environment (a test key uses test credits and the provider's sandbox).
/// The response is `queued`; poll `GET /v1/messages/{id}` for delivery.
#[utoipa::path(post, operation_id = "messages_send", path = "/v1/messages", tag = "notifications",
    security(("api_key" = [])), request_body = SendMessageInput,
    responses((status = 201, body = Data<Message>), (status = 409, body = ErrorBody, description = "Not enough credits"),
        (status = 422, body = ErrorBody), (status = 401, body = ErrorBody)))]
pub async fn api_send(
    State(state): State<AppState>,
    ApiKeyAuth(principal): ApiKeyAuth,
    Json(input): Json<SendMessageInput>,
) -> ApiResult<(StatusCode, Json<Data<Message>>)> {
    let sender = Sender {
        organization_id: principal.organization_id,
        environment: principal.environment,
        source: MessageSource::Api,
        project_id: Some(principal.project_id),
        created_by: None,
        payment_id: None,
    };
    let mut tx = state.db.begin().await.map_err(Error::from)?;
    let row = messages::queue(&mut tx, &sender, &input).await?;
    tx.commit().await.map_err(Error::from)?;
    Ok((StatusCode::CREATED, Data::new(row.view())))
}

#[utoipa::path(get, operation_id = "messages_get", path = "/v1/messages/{message_id}", tag = "notifications",
    security(("api_key" = [])), params(("message_id" = Uuid, Path)),
    responses((status = 200, body = Data<MessageDetail>), (status = 404, body = ErrorBody)))]
pub async fn api_get(
    State(state): State<AppState>,
    ApiKeyAuth(principal): ApiKeyAuth,
    Path(message_id): Path<Uuid>,
) -> ApiResult<Json<Data<MessageDetail>>> {
    let detail = messages::detail(
        &state.db,
        principal.organization_id,
        Some(principal.project_id),
        message_id,
    )
    .await?;
    if detail.message.environment != principal.environment {
        return Err(Error::NotFound("message").into());
    }
    Ok(Data::new(detail))
}

// ---- Dashboard (session) -----------------------------------------------------

#[utoipa::path(get, operation_id = "credits_overview", path = "/v1/organizations/{organization_id}/credits", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<CreditsOverview>), (status = 403, body = ErrorBody)))]
pub async fn overview(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<CreditsOverview>>> {
    let access = access(&state, &current, organization_id, Permission::CreditsRead).await?;
    Ok(Data::new(credits::overview(&state.db, &access).await?))
}

#[utoipa::path(get, operation_id = "credits_history", path = "/v1/organizations/{organization_id}/credits/transactions", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<CreditTransaction>>)))]
pub async fn history(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<CreditTransaction>>>> {
    let access = access(&state, &current, organization_id, Permission::CreditsRead).await?;
    Ok(Data::new(credits::history(&state.db, &access).await?))
}

/// Buy a bundle: a mobile money prompt is sent to `phone`. Credits are added
/// only when the provider confirms the payment. Requires an `Idempotency-Key`
/// header, so a repeated submission is not charged twice.
#[utoipa::path(post, operation_id = "credits_buy", path = "/v1/organizations/{organization_id}/credits/purchases", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = BuyBundleInput,
    responses((status = 201, body = Data<CreditPurchase>), (status = 200, body = Data<CreditPurchase>, description = "Replay"), (status = 422, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn buy(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    headers: HeaderMap,
    Json(input): Json<BuyBundleInput>,
) -> ApiResult<(StatusCode, Json<Data<CreditPurchase>>)> {
    let access = access(&state, &current, organization_id, Permission::CreditsManage).await?;
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let (purchase, created) = credits::buy(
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
    Ok((status, Data::new(purchase)))
}

#[utoipa::path(get, operation_id = "credits_purchases", path = "/v1/organizations/{organization_id}/credits/purchases", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<CreditPurchase>>)))]
pub async fn purchases(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<CreditPurchase>>>> {
    let access = access(&state, &current, organization_id, Permission::CreditsRead).await?;
    Ok(Data::new(credits::purchases(&state.db, &access).await?))
}

#[utoipa::path(get, operation_id = "credits_purchase", path = "/v1/organizations/{organization_id}/credits/purchases/{purchase_id}", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("purchase_id" = Uuid, Path)),
    responses((status = 200, body = Data<CreditPurchase>), (status = 404, body = ErrorBody)))]
pub async fn purchase(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, purchase_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<CreditPurchase>>> {
    let access = access(&state, &current, organization_id, Permission::CreditsRead).await?;
    Ok(Data::new(
        credits::get_purchase(&state.db, &access, purchase_id).await?,
    ))
}

/// Messages of the organisation, newest first (all sources and environments).
#[utoipa::path(get, operation_id = "messages_list", path = "/v1/organizations/{organization_id}/messages", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path), MessageFilter),
    responses((status = 200, body = Data<Vec<Message>>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(filter): Query<MessageFilter>,
) -> ApiResult<Json<Data<Vec<Message>>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsRead,
    )
    .await?;
    Ok(Data::new(
        messages::list(&state.db, access.organization_id, None, &filter).await?,
    ))
}

#[utoipa::path(post, operation_id = "messages_send_dashboard", path = "/v1/organizations/{organization_id}/messages", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = SendMessageInput,
    responses((status = 201, body = Data<Message>), (status = 409, body = ErrorBody, description = "Not enough credits"), (status = 422, body = ErrorBody)))]
pub async fn send(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<SendMessageInput>,
) -> ApiResult<(StatusCode, Json<Data<Message>>)> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsManage,
    )
    .await?;
    let message = credits::send_message(&state.db, &access, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(message)))
}

#[utoipa::path(get, operation_id = "messages_detail", path = "/v1/organizations/{organization_id}/messages/{message_id}", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("message_id" = Uuid, Path)),
    responses((status = 200, body = Data<MessageDetail>), (status = 404, body = ErrorBody)))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, message_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<MessageDetail>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsRead,
    )
    .await?;
    Ok(Data::new(
        messages::detail(&state.db, access.organization_id, None, message_id).await?,
    ))
}

#[utoipa::path(get, operation_id = "notification_settings_get", path = "/v1/organizations/{organization_id}/notification-settings", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<NotificationSettings>)))]
pub async fn get_settings(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<NotificationSettings>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsRead,
    )
    .await?;
    Ok(Data::new(credits::settings(&state.db, &access).await?))
}

#[utoipa::path(put, operation_id = "notification_settings_update", path = "/v1/organizations/{organization_id}/notification-settings", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = NotificationSettings,
    responses((status = 200, body = Data<NotificationSettings>), (status = 403, body = ErrorBody)))]
pub async fn update_settings(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<NotificationSettings>,
) -> ApiResult<Json<Data<NotificationSettings>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsManage,
    )
    .await?;
    Ok(Data::new(
        credits::update_settings(&state.db, &access, input, &current.ctx).await?,
    ))
}

// ---- Provider delivery reports -------------------------------------------------

/// Africa's Talking delivery report (form encoded: `id`, `status`,
/// `failureReason`). Reports are unsigned, so they only change the shown status
/// of a message that was sent, never credits. Always answers 200.
#[utoipa::path(post, operation_id = "sms_delivery_report", path = "/v1/provider-callbacks/africastalking/sms", tag = "notifications",
    request_body(content = String, content_type = "application/x-www-form-urlencoded"),
    responses((status = 200)))]
pub async fn africastalking_report(State(state): State<AppState>, body: Bytes) -> StatusCode {
    let fields: Vec<(String, String)> = form_urlencoded_pairs(&body);
    let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    if let (Some(id), Some(status)) = (get("id"), get("status")) {
        let outcome = match status {
            "Success" => Some((true, "delivered to the phone".to_owned())),
            "Failed" | "Rejected" => Some((
                false,
                match get("failureReason") {
                    Some(r) if !r.is_empty() => format!("not delivered: {r}"),
                    _ => "not delivered".to_owned(),
                },
            )),
            _ => None,
        };
        if let Some((delivered, detail)) = outcome
            && let Err(err) =
                messages::delivery_report(&state.db, "africastalking", id, delivered, &detail).await
        {
            tracing::warn!(error = ?err, "could not record delivery report");
        }
    }
    StatusCode::OK
}

fn form_urlencoded_pairs(body: &[u8]) -> Vec<(String, String)> {
    serde_urlencoded::from_bytes(body).unwrap_or_default()
}

// ---- Message templates ---------------------------------------------------------

#[utoipa::path(get, operation_id = "message_templates_list", path = "/v1/organizations/{organization_id}/message-templates", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<TemplateLibrary>)))]
pub async fn list_templates(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<TemplateLibrary>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsRead,
    )
    .await?;
    Ok(Data::new(
        message_templates::list(&state.db, &access).await?,
    ))
}

#[utoipa::path(post, operation_id = "message_templates_create", path = "/v1/organizations/{organization_id}/message-templates", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = MessageTemplateInput,
    responses((status = 201, body = Data<MessageTemplate>), (status = 409, body = ErrorBody, description = "Name taken, or the plan has no custom templates"), (status = 422, body = ErrorBody)))]
pub async fn create_template(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<MessageTemplateInput>,
) -> ApiResult<(StatusCode, Json<Data<MessageTemplate>>)> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsManage,
    )
    .await?;
    let row = message_templates::create(&state.db, &access, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(row)))
}

#[utoipa::path(put, operation_id = "message_templates_update", path = "/v1/organizations/{organization_id}/message-templates/{template_id}", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("template_id" = Uuid, Path)), request_body = MessageTemplateInput,
    responses((status = 200, body = Data<MessageTemplate>), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update_template(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, template_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<MessageTemplateInput>,
) -> ApiResult<Json<Data<MessageTemplate>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsManage,
    )
    .await?;
    Ok(Data::new(
        message_templates::update(&state.db, &access, template_id, input, &current.ctx).await?,
    ))
}

#[utoipa::path(delete, operation_id = "message_templates_delete", path = "/v1/organizations/{organization_id}/message-templates/{template_id}", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("template_id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete_template(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, template_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsManage,
    )
    .await?;
    message_templates::delete(&state.db, &access, template_id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- Credits set aside for projects ------------------------------------------------

/// Each active project and the credits set aside for it (organisation's environment).
#[utoipa::path(get, operation_id = "project_credits_list", path = "/v1/organizations/{organization_id}/project-credits", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<ProjectCredits>>)))]
pub async fn list_project_credits(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<ProjectCredits>>>> {
    let access = access(&state, &current, organization_id, Permission::CreditsRead).await?;
    Ok(Data::new(project_credits::list(&state.db, &access).await?))
}

/// Move credits to a project (it then sends API messages only from its own
/// credits) or back to the organisation.
#[utoipa::path(post, operation_id = "project_credits_move", path = "/v1/organizations/{organization_id}/projects/{project_id}/credits", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("project_id" = Uuid, Path)), request_body = MoveCreditsInput,
    responses((status = 200, body = Data<ProjectCredits>), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "Not enough credits"), (status = 422, body = ErrorBody)))]
pub async fn move_project_credits(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, project_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<MoveCreditsInput>,
) -> ApiResult<Json<Data<ProjectCredits>>> {
    let access = access(&state, &current, organization_id, Permission::CreditsManage).await?;
    Ok(Data::new(
        project_credits::move_credits(&state.db, &access, project_id, input, &current.ctx).await?,
    ))
}

/// Return what is left and let the project share the organisation's credits again.
#[utoipa::path(delete, operation_id = "project_credits_close", path = "/v1/organizations/{organization_id}/projects/{project_id}/credits/{kind}", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("project_id" = Uuid, Path), ("kind" = CreditKind, Path)),
    responses((status = 200, body = Data<ProjectCredits>), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn close_project_credits(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, project_id, kind)): Path<(Uuid, Uuid, CreditKind)>,
) -> ApiResult<Json<Data<ProjectCredits>>> {
    let access = access(&state, &current, organization_id, Permission::CreditsManage).await?;
    Ok(Data::new(
        project_credits::close(&state.db, &access, project_id, kind, &current.ctx).await?,
    ))
}

/// A message exactly as the customer will get it: text being written, a
/// template, or a message Kivanta sends for you (receipt, invoice reminder).
/// Placeholders without a value get example values. Nothing is sent.
#[utoipa::path(post, operation_id = "message_preview", path = "/v1/organizations/{organization_id}/message-previews", tag = "notifications",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = PreviewInput,
    responses((status = 200, body = Data<MessagePreview>), (status = 422, body = ErrorBody)))]
pub async fn preview_message(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<PreviewInput>,
) -> ApiResult<Json<Data<MessagePreview>>> {
    let access = access(
        &state,
        &current,
        organization_id,
        Permission::NotificationsRead,
    )
    .await?;
    Ok(Data::new(
        message_templates::preview(
            &state.db,
            Some(access.organization_id),
            input,
            &state.config.app_base_url,
        )
        .await?,
    ))
}
