//! The public contact form and its Control inbox.

use axum::{extract::State, http::StatusCode};
use kivanta_access::PlatformPermission;
use kivanta_core::Error;
use kivanta_payments::contact::{self, ContactInput, ContactRequest};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ClientContext, CurrentUser, Json, Path, Query},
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

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ContactFilter {
    /// Include messages already handled.
    #[serde(default)]
    pub all: bool,
}

/// Contact form messages, newest first (open ones unless `all`).
#[utoipa::path(get, operation_id = "admin_contact_requests", path = "/v1/admin/contact-requests", tag = "admin",
    security(("session" = [])), params(ContactFilter),
    responses((status = 200, body = Data<Vec<ContactRequest>>), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<ContactFilter>,
) -> ApiResult<Json<Data<Vec<ContactRequest>>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::UsersRead,
    )
    .await?;
    Ok(Data::new(contact::list(&state.db, filter.all).await?))
}

/// Mark a message handled once someone has replied.
#[utoipa::path(post, operation_id = "admin_contact_request_handled", path = "/v1/admin/contact-requests/{request_id}/handled", tag = "admin",
    security(("session" = [])), params(("request_id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn mark_handled(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::UsersRead,
    )
    .await?;
    if !contact::mark_handled(&state.db, id, current.user.id).await? {
        return Err(Error::NotFound("message").into());
    }
    Ok(StatusCode::NO_CONTENT)
}
