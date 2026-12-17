//! The invitee's side of an invitation. The token travels in the request body,
//! never in a URL, so it doesn't end up in access logs.

use axum::extract::State;
use kivanta_core::Error;
use kivanta_identity::recovery::TokenInput;
use kivanta_organizations::invitations::{self, AcceptedInvitation, InvitationPreview};

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ClientContext, CurrentUser, Json},
    routes::Data,
    state::AppState,
};

/// Show who sent an invitation and to which organization, before accepting.
#[utoipa::path(post, operation_id = "invitations_preview", path = "/v1/invitations/preview", tag = "organizations",
    request_body = TokenInput,
    responses((status = 200, body = Data<InvitationPreview>), (status = 404, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn preview(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<TokenInput>,
) -> ApiResult<Json<Data<InvitationPreview>>> {
    state
        .auth_limiter
        .check(&format!(
            "invite-preview:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ))
        .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })?;
    Ok(Data::new(
        invitations::preview(&state.db, &input.token).await?,
    ))
}

/// Join the organization. The signed-in user's email must match the invitation.
#[utoipa::path(post, operation_id = "invitations_accept", path = "/v1/invitations/accept", tag = "organizations",
    security(("session" = [])), request_body = TokenInput,
    responses(
        (status = 200, body = Data<AcceptedInvitation>),
        (status = 409, body = ErrorBody, description = "Invitation no longer valid, sent to another address, or already a member"),
        (status = 404, body = ErrorBody),
        (status = 401, body = ErrorBody),
    ))]
pub async fn accept(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<TokenInput>,
) -> ApiResult<Json<Data<AcceptedInvitation>>> {
    Ok(Data::new(
        invitations::accept(&state.db, &current.user, &input.token, &current.ctx).await?,
    ))
}
