//! The public contact form and its Control inbox.

use axum::{extract::State, http::StatusCode};
use kivanta_access::PlatformPermission;
use kivanta_core::Error;
use kivanta_payments::contact::{self, ContactInput, ContactPage, ContactSearch};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ClientContext, CurrentUser, Json, Query},
    routes::Data,
    state::AppState,
};

/// Send a message to the Kivanta team. No sign-in. Limited per address.
#[utoipa::path(post, operation_id = "public_contact", path = "/v1/public/contact", tag = "public",
    request_body = ContactInput,
    responses((status = 202), (status = 422, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn submit(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<ContactInput>,
) -> ApiResult<StatusCode> {
    state
        .auth_limiter
        .check(&format!(
            "contact:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ))
        .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })?;
    contact::submit(&state.db, input, &ctx).await?;
    Ok(StatusCode::ACCEPTED)
}

/// Contact form messages, newest first, a page at a time.
#[utoipa::path(get, operation_id = "admin_contact_requests", path = "/v1/admin/contact-requests", tag = "admin",
    security(("session" = [])), params(ContactSearch),
    responses((status = 200, body = Data<ContactPage>), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<ContactSearch>,
) -> ApiResult<Json<Data<ContactPage>>> {
    staff(&state, &current).await?;
    Ok(Data::new(contact::search(&state.db, &filter).await?))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ContactOpenCount {
    pub open: i64,
}

/// How many messages are waiting, for the Control menu.
#[utoipa::path(get, operation_id = "admin_contact_requests_open_count", path = "/v1/admin/contact-requests/open-count", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<ContactOpenCount>), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn open_count(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<ContactOpenCount>>> {
    staff(&state, &current).await?;
    Ok(Data::new(ContactOpenCount {
        open: contact::open_count(&state.db).await?,
    }))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct MarkHandledInput {
    /// 1 to 100 message IDs.
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MarkHandledResult {
    /// Messages that changed (already handled ones are skipped).
    pub updated: u64,
}

/// Mark one or more messages handled once someone has replied.
#[utoipa::path(post, operation_id = "admin_contact_requests_mark_handled", path = "/v1/admin/contact-requests/mark-handled", tag = "admin",
    security(("session" = [])), request_body = MarkHandledInput,
    responses((status = 200, body = Data<MarkHandledResult>), (status = 422, body = ErrorBody), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn mark_handled(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<MarkHandledInput>,
) -> ApiResult<Json<Data<MarkHandledResult>>> {
    staff(&state, &current).await?;
    let updated = contact::mark_handled(&state.db, &input.ids, current.user.id).await?;
    Ok(Data::new(MarkHandledResult { updated }))
}

async fn staff(state: &AppState, current: &CurrentUser) -> ApiResult<()> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::UsersRead,
    )
    .await?;
    Ok(())
}
