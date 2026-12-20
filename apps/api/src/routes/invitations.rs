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

// ---- Staff invitations (Kivanta Control) ----------------------------------------

use kivanta_organizations::staff_invitations::{self, JoinStaffInput, StaffInvitationPreview};

use crate::routes::auth::AuthSession;

/// Show a staff invitation before joining.
#[utoipa::path(post, operation_id = "staff_invitations_preview", path = "/v1/staff-invitations/preview", tag = "admin",
    request_body = TokenInput,
    responses((status = 200, body = Data<StaffInvitationPreview>), (status = 404, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn staff_preview(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<TokenInput>,
) -> ApiResult<Json<Data<StaffInvitationPreview>>> {
    limit(&state, "staff-invite-preview", ctx.ip_address.as_deref())?;
    Ok(Data::new(
        staff_invitations::preview(&state.db, &input.token).await?,
    ))
}

/// Create an account from a staff invitation (name and password) and sign in.
#[utoipa::path(post, operation_id = "staff_invitations_join", path = "/v1/staff-invitations/join", tag = "admin",
    request_body = JoinStaffInput,
    responses(
        (status = 201, body = Data<AuthSession>),
        (status = 409, body = ErrorBody, description = "Invitation no longer valid, or the address already has an account"),
        (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody),
        (status = 429, body = ErrorBody),
    ))]
pub async fn staff_join(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<JoinStaffInput>,
) -> ApiResult<(axum::http::StatusCode, Json<Data<AuthSession>>)> {
    limit(&state, "staff-invite-join", ctx.ip_address.as_deref())?;
    let user = staff_invitations::join_new(&state.db, input, &ctx).await?;
    let (token, session) =
        kivanta_identity::sessions::create(&state.db, &user, state.config.session_ttl, &ctx)
            .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Data::new(AuthSession {
            token,
            expires_at: session.expires_at,
            user,
        }),
    ))
}

/// Accept a staff invitation with the signed-in account (its email must match).
#[utoipa::path(post, operation_id = "staff_invitations_accept", path = "/v1/staff-invitations/accept", tag = "admin",
    security(("session" = [])), request_body = TokenInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn staff_accept(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<TokenInput>,
) -> ApiResult<axum::http::StatusCode> {
    staff_invitations::accept(&state.db, &current.user, &input.token, &current.ctx).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

fn limit(state: &AppState, key: &str, ip: Option<&str>) -> Result<(), Error> {
    state
        .auth_limiter
        .check(&format!("{key}:ip:{}", ip.unwrap_or("unknown")))
        .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })
}
