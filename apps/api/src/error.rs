//! Maps domain errors to HTTP responses with a consistent JSON shape:
//!
//! ```json
//! { "error": { "code": "validation_failed", "message": "...", "details": [ { "field": "email", "message": "..." } ] } }
//! ```
//!
//! Internal error details are logged (with the request id) and never returned.

use axum::{
    Json,
    extract::rejection::{JsonRejection, PathRejection, QueryRejection},
    http::{HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use kivanta_core::{Error, FieldError};
use serde::Serialize;

#[derive(Debug)]
pub struct ApiError(pub Error);

pub type ApiResult<T> = Result<T, ApiError>;

impl From<Error> for ApiError {
    fn from(err: Error) -> Self {
        Self(err)
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        Self(err.into())
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self(Error::validation("body", rejection.body_text()))
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self(Error::validation("query", rejection.body_text()))
    }
}

impl From<PathRejection> for ApiError {
    fn from(_: PathRejection) -> Self {
        // Malformed ids are indistinguishable from missing resources.
        Self(Error::NotFound("resource"))
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ErrorDetail {
    /// Stable, machine-readable error code.
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<FieldError>,
    /// Set when `code` is `plan_limit_reached`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_limit: Option<kivanta_core::PlanLimitError>,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self.0 {
            Error::Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated"),
            Error::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            Error::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Error::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            Error::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed"),
            Error::PreconditionFailed(_) => (StatusCode::CONFLICT, "precondition_failed"),
            Error::PlanLimit(_) => (StatusCode::FORBIDDEN, "plan_limit_reached"),
            Error::MfaRequired => (StatusCode::FORBIDDEN, "mfa_required"),
            Error::RateLimited { .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            Error::NotImplemented(_) => (StatusCode::NOT_IMPLEMENTED, "not_implemented"),
            Error::Database(_) | Error::Internal(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
            }
        };

        let message = match &self.0 {
            Error::Database(source) => {
                tracing::error!(error = ?source, "database error");
                "an internal error occurred".to_owned()
            }
            Error::Internal(source) => {
                tracing::error!(error = ?source, "internal error");
                "an internal error occurred".to_owned()
            }
            other => other.to_string(),
        };

        let retry_after = match &self.0 {
            Error::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
        let plan_limit = match &self.0 {
            Error::PlanLimit(p) => Some((**p).clone()),
            _ => None,
        };
        let details = match self.0 {
            Error::Validation(fields) => fields,
            _ => Vec::new(),
        };

        let mut response = (
            status,
            Json(ErrorBody {
                error: ErrorDetail {
                    code,
                    message,
                    details,
                    plan_limit,
                },
            }),
        )
            .into_response();
        if let Some(value) =
            retry_after.and_then(|secs| HeaderValue::from_str(&secs.to_string()).ok())
        {
            response.headers_mut().insert(RETRY_AFTER, value);
        }
        response
    }
}
