//! Request extractors: JSON/path/query with consistent errors, request context,
//! session authentication and API-key authentication.

use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, FromRequest, FromRequestParts},
    http::{HeaderMap, header::AUTHORIZATION, request::Parts},
};
use kivanta_core::{Error, RequestContext};
use kivanta_identity::{Session, User, sessions};
use kivanta_projects::api_keys::{self, ApiKeyPrincipal};

use crate::{error::ApiError, state::AppState};

/// `axum::Json` with Kivanta's error format on rejection.
#[derive(Debug, FromRequest)]
#[from_request(via(axum::Json), rejection(ApiError))]
pub struct Json<T>(pub T);

impl<T: serde::Serialize> axum::response::IntoResponse for Json<T> {
    fn into_response(self) -> axum::response::Response {
        axum::Json(self.0).into_response()
    }
}

#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(ApiError))]
pub struct Path<T>(pub T);

#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(ApiError))]
pub struct Query<T>(pub T);

/// Request metadata for audit records.
#[derive(Debug, Clone)]
pub struct ClientContext(pub RequestContext);

impl FromRequestParts<AppState> for ClientContext {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(Self(request_context(
            parts,
            state.config.trust_proxy_headers,
        )))
    }
}

pub fn request_context(parts: &Parts, trust_proxy: bool) -> RequestContext {
    let header = |name: &str| {
        parts
            .headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let forwarded_ip = trust_proxy
        .then(|| header("x-forwarded-for"))
        .flatten()
        .and_then(|v| v.split(',').next().map(|ip| ip.trim().to_owned()))
        .filter(|ip| ip.parse::<std::net::IpAddr>().is_ok());
    let peer_ip = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip().to_string());
    RequestContext {
        request_id: header("x-request-id"),
        ip_address: forwarded_ip.or(peer_ip),
        user_agent: header("user-agent"),
    }
}

pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

/// An authenticated dashboard user (session bearer token).
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub user: User,
    pub session: Session,
    pub ctx: RequestContext,
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers).ok_or(Error::Unauthenticated)?;
        let auth = sessions::authenticate(&state.db, token)
            .await?
            .ok_or(Error::Unauthenticated)?;
        Ok(Self {
            user: auth.user,
            session: auth.session,
            ctx: request_context(parts, state.config.trust_proxy_headers),
        })
    }
}

/// A server-to-server caller authenticated with a project secret key.
#[derive(Debug, Clone)]
pub struct ApiKeyAuth(pub ApiKeyPrincipal);

/// Filled by [`ApiKeyAuth`] so the request-log layer knows which key was used.
#[derive(Debug, Clone, Default)]
pub struct ApiKeySlot(pub std::sync::Arc<std::sync::OnceLock<ApiKeyPrincipal>>);

impl FromRequestParts<AppState> for ApiKeyAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers).ok_or(Error::Unauthenticated)?;
        let principal = api_keys::authenticate(&state.db, token)
            .await?
            .ok_or(Error::Unauthenticated)?;
        // Per organisation, by plan (`api_rate_per_minute`).
        let org = principal.organization_id;
        let limit = match state.api_limiter.cached_limit(org) {
            Some(limit) => limit,
            None => {
                let mut conn = state.db.acquire().await.map_err(Error::from)?;
                let plan = kivanta_payments::plan_limits::effective(&mut conn, org).await?;
                let limit = plan
                    .limit(kivanta_payments::plan_limits::Limit::ApiRatePerMinute)
                    .map(|l| u32::try_from(l).unwrap_or(u32::MAX));
                state.api_limiter.remember_limit(org, limit);
                limit
            }
        };
        state
            .api_limiter
            .check(org, limit)
            .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })?;
        if let Some(slot) = parts.extensions.get::<ApiKeySlot>() {
            let _ = slot.0.set(principal.clone());
        }
        Ok(Self(principal))
    }
}
