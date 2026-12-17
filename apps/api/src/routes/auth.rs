use axum::{extract::State, http::StatusCode};
use chrono::{DateTime, Utc};
use kivanta_core::{Error, validation::normalize_email};
use kivanta_identity::{LoginInput, RegisterInput, User, sessions, users};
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

fn rate_limit(state: &AppState, key: String) -> Result<(), Error> {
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
        (status = 200, body = Data<AuthSession>),
        (status = 401, body = ErrorBody),
        (status = 429, body = ErrorBody),
    ))]
pub async fn login(
    State(state): State<AppState>,
    ClientContext(ctx): ClientContext,
    Json(input): Json<LoginInput>,
) -> ApiResult<Json<Data<AuthSession>>> {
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
    let (token, session) =
        sessions::create(&state.db, &user, state.config.session_ttl, &ctx).await?;
    Ok(Data::new(AuthSession {
        token,
        expires_at: session.expires_at,
        user,
    }))
}

/// Revoke the current session.
#[utoipa::path(post, operation_id = "auth_logout", path = "/v1/auth/logout", tag = "auth", security(("session" = [])),
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn logout(State(state): State<AppState>, current: CurrentUser) -> ApiResult<StatusCode> {
    sessions::revoke(&state.db, &current.session, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}
