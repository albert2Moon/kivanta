use axum::{extract::State, http::StatusCode};
use kivanta_access::PlatformAccess;
use kivanta_identity::{
    User,
    account::{self, ChangePasswordInput, ProfileInput, SessionSummary},
    email_change::{self, EmailChange, EmailChangeInput},
    notification_prefs::{self, NotificationPreference, NotificationPreferenceInput},
};
use kivanta_organizations::{Organization, onboarding::OnboardingRecord};
use serde::Serialize;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path},
    routes::{Data, auth::rate_limit},
    state::AppState,
};

#[derive(Serialize, utoipa::ToSchema)]
pub struct MembershipSummary {
    pub organization: Organization,
    pub role: String,
    /// Effective permissions in this organization, computed by the server.
    pub permissions: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct MeResponse {
    pub user: User,
    pub memberships: Vec<MembershipSummary>,
    /// Platform (staff) roles. Empty for ordinary users.
    pub platform: PlatformAccess,
    pub onboarding: Option<OnboardingRecord>,
}

/// The signed-in user, their organizations and effective permissions.
///
/// Clients may use this to shape navigation, but the server re-authorizes every
/// request regardless.
#[utoipa::path(get, operation_id = "me", path = "/v1/me", tag = "identity", security(("session" = [])),
    responses((status = 200, body = Data<MeResponse>), (status = 401, body = ErrorBody)))]
pub async fn me(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<MeResponse>>> {
    let user_id = current.user.id;
    let organizations = kivanta_organizations::list_for_user(&state.db, user_id).await?;
    let mut memberships = Vec::with_capacity(organizations.len());
    for membership in organizations {
        let permissions =
            kivanta_access::load_membership(&state.db, user_id, membership.organization.id)
                .await?
                .map(|access| access.permissions.into_iter().collect())
                .unwrap_or_default();
        memberships.push(MembershipSummary {
            organization: membership.organization,
            role: membership.role,
            permissions,
        });
    }
    let platform = kivanta_access::load_platform_access(&state.db, user_id).await?;
    let onboarding = kivanta_organizations::onboarding::current(&state.db, user_id).await?;
    Ok(Data::new(MeResponse {
        user: current.user,
        memberships,
        platform,
        onboarding,
    }))
}

/// Change your name and phone number.
#[utoipa::path(patch, operation_id = "me_update_profile", path = "/v1/me", tag = "identity", security(("session" = [])),
    request_body = ProfileInput,
    responses((status = 200, body = Data<User>), (status = 401, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update_profile(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<ProfileInput>,
) -> ApiResult<Json<Data<User>>> {
    Ok(Data::new(
        account::update_profile(&state.db, current.user.id, input, &current.ctx).await?,
    ))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PasswordChanged {
    /// How many other sessions were signed out.
    pub other_sessions_signed_out: u64,
}

/// Change your password (current password required). Signs out every other session.
#[utoipa::path(post, operation_id = "me_change_password", path = "/v1/me/password", tag = "identity", security(("session" = [])),
    request_body = ChangePasswordInput,
    responses((status = 200, body = Data<PasswordChanged>), (status = 401, body = ErrorBody),
        (status = 422, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn change_password(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<ChangePasswordInput>,
) -> ApiResult<Json<Data<PasswordChanged>>> {
    rate_limit(&state, format!("password-change:user:{}", current.user.id))?;
    let other_sessions_signed_out = account::change_password(
        &state.db,
        current.user.id,
        current.session.id,
        &input,
        &current.ctx,
    )
    .await?;
    Ok(Data::new(PasswordChanged {
        other_sessions_signed_out,
    }))
}

/// Your active sessions (signed-in devices), most recently used first.
#[utoipa::path(get, operation_id = "me_sessions", path = "/v1/me/sessions", tag = "identity", security(("session" = [])),
    responses((status = 200, body = Data<Vec<SessionSummary>>), (status = 401, body = ErrorBody)))]
pub async fn sessions(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<SessionSummary>>>> {
    Ok(Data::new(
        account::list_sessions(&state.db, current.user.id, current.session.id).await?,
    ))
}

/// Sign out one of your sessions.
#[utoipa::path(post, operation_id = "me_revoke_session", path = "/v1/me/sessions/{session_id}/revoke", tag = "identity",
    security(("session" = [])), params(("session_id" = Uuid, Path)),
    responses((status = 204), (status = 401, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn revoke_session(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(session_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    account::revoke_session(&state.db, current.user.id, session_id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SessionsSignedOut {
    pub signed_out: u64,
}

/// Sign out every session except this one.
#[utoipa::path(post, operation_id = "me_revoke_other_sessions", path = "/v1/me/sessions/revoke-others", tag = "identity",
    security(("session" = [])),
    responses((status = 200, body = Data<SessionsSignedOut>), (status = 401, body = ErrorBody)))]
pub async fn revoke_other_sessions(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<SessionsSignedOut>>> {
    let signed_out = account::revoke_other_sessions(
        &state.db,
        current.user.id,
        current.session.id,
        &current.ctx,
    )
    .await?;
    Ok(Data::new(SessionsSignedOut { signed_out }))
}

/// Change your sign-in email (password required). Both the current and the new
/// address get a confirmation link; the email changes once both are used
/// within 24 hours. Replaces any pending change.
#[utoipa::path(post, operation_id = "me_request_email_change", path = "/v1/me/email-change", tag = "identity", security(("session" = [])),
    request_body = EmailChangeInput,
    responses((status = 202, body = Data<EmailChange>), (status = 401, body = ErrorBody),
        (status = 422, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn request_email_change(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<EmailChangeInput>,
) -> ApiResult<(StatusCode, Json<Data<EmailChange>>)> {
    rate_limit(&state, format!("email-change:user:{}", current.user.id))?;
    let change = email_change::request(&state.db, current.user.id, &input, &current.ctx).await?;
    Ok((StatusCode::ACCEPTED, Data::new(change)))
}

/// Your pending email change, or `null`.
#[utoipa::path(get, operation_id = "me_email_change", path = "/v1/me/email-change", tag = "identity", security(("session" = [])),
    responses((status = 200, body = Data<Option<EmailChange>>), (status = 401, body = ErrorBody)))]
pub async fn email_change_status(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Option<EmailChange>>>> {
    Ok(Data::new(
        email_change::pending(&state.db, current.user.id).await?,
    ))
}

/// Cancel your pending email change.
#[utoipa::path(delete, operation_id = "me_cancel_email_change", path = "/v1/me/email-change", tag = "identity", security(("session" = [])),
    responses((status = 204), (status = 401, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn cancel_email_change(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<StatusCode> {
    email_change::cancel_mine(&state.db, current.user.id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Your email preferences for routine emails (only the kinds that apply to
/// you). Security and account emails are always sent.
#[utoipa::path(get, operation_id = "me_notifications", path = "/v1/me/notifications", tag = "identity",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<NotificationPreference>>), (status = 401, body = ErrorBody)))]
pub async fn notifications(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<NotificationPreference>>>> {
    Ok(Data::new(
        notification_prefs::list(&state.db, current.user.id).await?,
    ))
}

/// Turn one kind of routine email on or off.
#[utoipa::path(put, operation_id = "me_set_notification", path = "/v1/me/notifications", tag = "identity",
    security(("session" = [])), request_body = NotificationPreferenceInput,
    responses((status = 200, body = Data<Vec<NotificationPreference>>), (status = 401, body = ErrorBody),
        (status = 422, body = ErrorBody)))]
pub async fn set_notification(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<NotificationPreferenceInput>,
) -> ApiResult<Json<Data<Vec<NotificationPreference>>>> {
    Ok(Data::new(
        notification_prefs::set(&state.db, current.user.id, input, &current.ctx).await?,
    ))
}
