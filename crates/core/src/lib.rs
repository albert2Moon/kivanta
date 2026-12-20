//! Shared primitives used by every Kivanta crate.
//!
//! This crate has no knowledge of HTTP or of any business domain. It provides:
//! - [`Error`]: the domain error type returned by service functions,
//! - [`validation`]: small, dependency-free input validation helpers,
//! - [`money`]: integer minor-unit money (no floating point, ever),
//! - [`secret::Secret`]: a wrapper that keeps secrets out of logs,
//! - [`RequestContext`]: request metadata carried into audit records,
//! - [`text_enum!`]: string-backed enums that map to Postgres `text` columns.

pub mod error;
pub mod money;
pub mod sealed;
pub mod secret;
mod text_enum;
pub mod validation;

pub use error::{Error, FieldError, PlanLimitError, Result};

/// Metadata about the request that triggered an operation. Used for auditing.
#[derive(Debug, Clone, Default)]
pub struct RequestContext {
    pub request_id: Option<String>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

/// Error returned when parsing a [`text_enum!`] value fails.
#[derive(Debug, thiserror::Error)]
#[error("invalid {kind} value: {value:?}")]
pub struct ParseEnumError {
    pub kind: &'static str,
    pub value: String,
}
