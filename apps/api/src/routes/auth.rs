use axum::{extract::State, http::StatusCode};
use chrono::{DateTime, Utc};
use kivanta_core::{Error, validation::normalize_email};
use kivanta_identity::{
    LoginInput, RegisterInput, User,
    mfa::{self, MfaCodeInput, MfaDisableInput, MfaLoginInput, MfaSetup, MfaStatus, RecoveryCodes},
    recovery::{self, PasswordResetConfirmInput, PasswordResetRequestInput, TokenInput},
    sessions, users,
};
use serde::Serialize;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ClientContext, CurrentUser, Json},
    routes::Data,
    state::AppState,
};

/// A newly issued session. The token is returned once; clients must store it in
/// an HttpOnly cookie (the web app does this server-side) and never in JS storage.
#[derive(Serialize, utoipa::ToSchema)]
pub struct AuthSession {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub user: User,
}

/// Password accepted for an account with two-factor sign-in: trade the
/// challenge and a code for a session at `POST /v1/auth/login/mfa`.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MfaChallenge {
    pub mfa_challenge: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Serialize, utoipa::ToSchema)]
#[serde(untagged)]
pub enum LoginResponse {
    Session(AuthSession),
    Mfa(MfaChallenge),
}

pub(crate) fn rate_limit(state: &AppState, key: String) -> Result<(), Error> {
    state
        .auth_limiter
        .check(&key)
        .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })
}

/// Create an account and sign in.
#[utoipa::path(post, operation_id = "auth_register", path = "/v1/auth/register", tag = "auth", request_body = RegisterInput,
    responses(
        (status = 201, body = Data<AuthSession>),
        (status = 409, body = ErrorBody, description = "Email already registered"),
        (status = 422, body = ErrorBody),
        (status = 429, body = ErrorBody),
    ))]
pub async fn register(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<RegisterInput>,
) -> ApiResult<(StatusCode, Json<Data<AuthSession>>)> {
    rate_limit(
        &state,
        format!(
            "register:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ),
    )?;
    let user = users::register(&state.db, input, &ctx).await?;
    let (token, session) =
        sessions::create(&state.db, &user, state.config.session_ttl, &ctx).await?;
    Ok((
        StatusCode::CREATED,
        Data::new(AuthSession {
            token,
            expires_at: session.expires_at,
            user,
        }),
    ))
}

/// Exchange email and password for a session token.
#[utoipa::path(post, operation_id = "auth_login", path = "/v1/auth/login", tag = "auth", request_body = LoginInput,
    responses(
        (status = 200, body = Data<LoginResponse>, description = "A session, or a two-factor challenge"),
        (status = 401, body = ErrorBody),
        (status = 429, body = ErrorBody),
    ))]
pub async fn login(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<LoginInput>,
) -> ApiResult<Json<Data<LoginResponse>>> {
    rate_limit(
        &state,
        format!(
            "login:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ),
    )?;
    rate_limit(
        &state,
        format!("login:email:{}", normalize_email(&input.email)),
    )?;
    let user = users::verify_credentials(&state.db, &input, &ctx).await?;
    if user.mfa_enabled {
        let challenge = mfa::start_login(&state.db, user.id).await?;
        return Ok(Data::new(LoginResponse::Mfa(MfaChallenge {
            mfa_challenge: challenge,
            expires_at: Utc::now() + chrono::Duration::minutes(5),
        })));
    }
    let (token, session) =
        sessions::create(&state.db, &user, state.config.session_ttl, &ctx).await?;
    kivanta_identity::security_alerts::sign_in(&state.db, user.id, session.id, &ctx).await?;
    Ok(Data::new(LoginResponse::Session(AuthSession {
        token,
        expires_at: session.expires_at,
        user,
    })))
}

/// Finish signing in with the code from the authenticator app (or a recovery code).
#[utoipa::path(post, operation_id = "auth_login_mfa", path = "/v1/auth/login/mfa", tag = "auth", request_body = MfaLoginInput,
    responses(
        (status = 200, body = Data<AuthSession>),
        (status = 409, body = ErrorBody, description = "Challenge expired"),
        (status = 422, body = ErrorBody, description = "Wrong code"),
        (status = 429, body = ErrorBody),
    ))]
pub async fn login_mfa(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<MfaLoginInput>,
) -> ApiResult<Json<Data<AuthSession>>> {
    rate_limit(
        &state,
        format!("mfa:ip:{}", ctx.ip_address.as_deref().unwrap_or("unknown")),
    )?;
    // At most a few guesses per challenge (1 in 200,000 per guess with drift).
    let key = kivanta_identity::token::hash(input.challenge.trim());
    rate_limit(&state, format!("mfa:challenge:{}", hex(&key)))?;
    let user = mfa::finish_login(&state.db, &state.secrets, &input, &ctx).await?;
    let (token, session) =
        sessions::create(&state.db, &user, state.config.session_ttl, &ctx).await?;
    kivanta_identity::security_alerts::sign_in(&state.db, user.id, session.id, &ctx).await?;
    Ok(Data::new(AuthSession {
        token,
        expires_at: session.expires_at,
        user,
    }))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Two-factor sign-in status for the signed-in user.
#[utoipa::path(get, operation_id = "mfa_status", path = "/v1/me/mfa", tag = "identity", security(("session" = [])),
    responses((status = 200, body = Data<MfaStatus>), (status = 401, body = ErrorBody)))]
pub async fn mfa_status(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<MfaStatus>>> {
    Ok(Data::new(mfa::status(&state.db, current.user.id).await?))
}

/// Start setting up an authenticator app. Returns the secret and an
/// `otpauth://` link to show as a QR code.
#[utoipa::path(post, operation_id = "mfa_setup", path = "/v1/me/mfa/setup", tag = "identity", security(("session" = [])),
    responses((status = 200, body = Data<MfaSetup>), (status = 409, body = ErrorBody)))]
pub async fn mfa_setup(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<MfaSetup>>> {
    rate_limit(&state, format!("mfa-setup:user:{}", current.user.id))?;
    Ok(Data::new(
        mfa::begin_setup(&state.db, &state.secrets, &current.user).await?,
    ))
}

/// Confirm a code from the app to turn two-factor on. Returns recovery codes
/// once. Other sessions are signed out.
#[utoipa::path(post, operation_id = "mfa_enable", path = "/v1/me/mfa/enable", tag = "identity", security(("session" = [])),
    request_body = MfaCodeInput,
    responses((status = 200, body = Data<RecoveryCodes>), (status = 422, body = ErrorBody)))]
pub async fn mfa_enable(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<MfaCodeInput>,
) -> ApiResult<Json<Data<RecoveryCodes>>> {
    rate_limit(&state, format!("mfa-enable:user:{}", current.user.id))?;
    Ok(Data::new(
        mfa::enable(
            &state.db,
            &state.secrets,
            current.user.id,
            current.session.id,
            &input,
            &current.ctx,
        )
        .await?,
    ))
}

/// Turn two-factor off (password and a current code). Staff lose Control access.
#[utoipa::path(post, operation_id = "mfa_disable", path = "/v1/me/mfa/disable", tag = "identity", security(("session" = [])),
    request_body = MfaDisableInput,
    responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn mfa_disable(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<MfaDisableInput>,
) -> ApiResult<StatusCode> {
    rate_limit(&state, format!("mfa-disable:user:{}", current.user.id))?;
    mfa::disable(
        &state.db,
        &state.secrets,
        current.user.id,
        &input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// New recovery codes; the old ones stop working.
#[utoipa::path(post, operation_id = "mfa_recovery_codes", path = "/v1/me/mfa/recovery-codes", tag = "identity", security(("session" = [])),
    request_body = MfaCodeInput,
    responses((status = 200, body = Data<RecoveryCodes>), (status = 422, body = ErrorBody)))]
pub async fn mfa_recovery_codes(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<MfaCodeInput>,
) -> ApiResult<Json<Data<RecoveryCodes>>> {
    rate_limit(&state, format!("mfa-codes:user:{}", current.user.id))?;
    Ok(Data::new(
        mfa::regenerate_recovery_codes(
            &state.db,
            &state.secrets,
            current.user.id,
            &input,
            &current.ctx,
        )
        .await?,
    ))
}

/// Revoke the current session.
#[utoipa::path(post, operation_id = "auth_logout", path = "/v1/auth/logout", tag = "auth", security(("session" = [])),
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn logout(State(state): State<AppState>, current: CurrentUser) -> ApiResult<StatusCode> {
    sessions::revoke(&state.db, &current.session, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Email a new verification link to the signed-in user. Earlier links stop working.
#[utoipa::path(post, operation_id = "auth_request_email_verification", path = "/v1/auth/email-verification/request", tag = "auth",
    security(("session" = [])),
    responses((status = 202, description = "Queued (or already verified)"), (status = 401, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn request_email_verification(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<StatusCode> {
    rate_limit(&state, format!("verify:user:{}", current.user.id))?;
    recovery::request_email_verification(&state.db, &current.user).await?;
    Ok(StatusCode::ACCEPTED)
}

/// Confirm an email address with the token from the verification link.
#[utoipa::path(post, operation_id = "auth_confirm_email", path = "/v1/auth/email-verification/confirm", tag = "auth",
    request_body = TokenInput,
    responses(
        (status = 200, body = Data<User>),
        (status = 409, body = ErrorBody, description = "Link invalid, expired or already used"),
        (status = 429, body = ErrorBody),
    ))]
pub async fn confirm_email(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<TokenInput>,
) -> ApiResult<Json<Data<User>>> {
    rate_limit(
        &state,
        format!(
            "verify-confirm:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ),
    )?;
    Ok(Data::new(
        recovery::confirm_email(&state.db, &input.token, &ctx).await?,
    ))
}

/// Request a password reset email. Always returns 202, whether or not an
/// account uses the address, so accounts cannot be discovered.
#[utoipa::path(post, operation_id = "auth_request_password_reset", path = "/v1/auth/password-reset/request", tag = "auth",
    request_body = PasswordResetRequestInput,
    responses((status = 202), (status = 429, body = ErrorBody)))]
pub async fn request_password_reset(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<PasswordResetRequestInput>,
) -> ApiResult<StatusCode> {
    rate_limit(
        &state,
        format!(
            "reset:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ),
    )?;
    rate_limit(
        &state,
        format!("reset:email:{}", normalize_email(&input.email)),
    )?;
    recovery::request_password_reset(&state.db, &input, &ctx).await?;
    Ok(StatusCode::ACCEPTED)
}

/// Set a new password with the token from the reset link. Signs the user out everywhere.
#[utoipa::path(post, operation_id = "auth_confirm_password_reset", path = "/v1/auth/password-reset/confirm", tag = "auth",
    request_body = PasswordResetConfirmInput,
    responses(
        (status = 204),
        (status = 409, body = ErrorBody, description = "Link invalid, expired or already used"),
        (status = 422, body = ErrorBody),
        (status = 429, body = ErrorBody),
    ))]
pub async fn confirm_password_reset(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<PasswordResetConfirmInput>,
) -> ApiResult<StatusCode> {
    rate_limit(
        &state,
        format!(
            "reset-confirm:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ),
    )?;
    recovery::confirm_password_reset(&state.db, input, &ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Use an email-change link (from the current or the new address). No
/// sign-in needed: the link is the proof.
#[utoipa::path(post, operation_id = "auth_confirm_email_change", path = "/v1/auth/email-change/confirm", tag = "auth",
    request_body = kivanta_identity::email_change::EmailChangeTokenInput,
    responses((status = 200, body = Data<kivanta_identity::email_change::EmailChangeConfirmed>),
        (status = 409, body = ErrorBody, description = "Expired or replaced link, or the address is now taken"),
        (status = 429, body = ErrorBody)))]
pub async fn confirm_email_change(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<kivanta_identity::email_change::EmailChangeTokenInput>,
) -> ApiResult<Json<Data<kivanta_identity::email_change::EmailChangeConfirmed>>> {
    rate_limit(
        &state,
        format!(
            "email-change:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ),
    )?;
    Ok(Data::new(
        kivanta_identity::email_change::confirm(&state.db, &input.token, &ctx).await?,
    ))
}

/// Cancel an email change with the link sent to the current address.
#[utoipa::path(post, operation_id = "auth_cancel_email_change", path = "/v1/auth/email-change/cancel", tag = "auth",
    request_body = kivanta_identity::email_change::EmailChangeTokenInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn cancel_email_change(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<kivanta_identity::email_change::EmailChangeTokenInput>,
) -> ApiResult<StatusCode> {
    rate_limit(
        &state,
        format!(
            "email-change:ip:{}",
            ctx.ip_address.as_deref().unwrap_or("unknown")
        ),
    )?;
    kivanta_identity::email_change::cancel_by_token(&state.db, &input.token, &ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}
