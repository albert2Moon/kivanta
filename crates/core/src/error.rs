use serde::Serialize;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A validation problem with a single input field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct FieldError {
    /// Dotted path of the offending field, e.g. `email` or `data.business_name`.
    pub field: String,
    pub message: String,
}

impl FieldError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

/// A plan limit was reached, or the plan lacks a feature (`plan_limit_reached`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PlanLimitError {
    /// Limit or feature key, e.g. `branches` or `auto_invoice_reminders`.
    pub limit: String,
    /// How many there are now (0 for a feature).
    pub current: i64,
    /// What the plan allows (0 for a missing feature).
    pub max: Option<i64>,
    /// The cheapest plan that allows more, if any.
    pub upgrade_to: Option<String>,
    pub message: String,
}

/// Domain error. The HTTP layer maps each variant to a status code; messages of
/// `Database` and `Internal` are never shown to clients.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("authentication required")]
    Unauthenticated,
    #[error("you do not have permission to perform this action")]
    Forbidden,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Conflict(String),
    #[error("validation failed")]
    Validation(Vec<FieldError>),
    #[error("{0}")]
    PreconditionFailed(String),
    #[error("{}", .0.message)]
    PlanLimit(Box<PlanLimitError>),
    /// Platform staff must turn on two-factor sign-in before using Control.
    #[error("turn on two-factor sign-in to use Kivanta Control")]
    MfaRequired,
    #[error("too many requests")]
    RateLimited { retry_after_secs: u64 },
    #[error("{0} is not available yet")]
    NotImplemented(&'static str),
    #[error("database error")]
    Database(#[source] sqlx::Error),
    #[error("internal error")]
    Internal(#[source] anyhow::Error),
}

impl Error {
    pub fn validation(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Validation(vec![FieldError::new(field, message)])
    }

    pub fn internal(err: impl Into<anyhow::Error>) -> Self {
        Self::Internal(err.into())
    }
}

impl From<sqlx::Error> for Error {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::RowNotFound => Error::NotFound("record"),
            other => Error::Database(other),
        }
    }
}

/// Returns true when `err` is a unique-constraint violation, optionally of a
/// specific constraint/index name.
pub fn is_unique_violation(err: &sqlx::Error, constraint: Option<&str>) -> bool {
    match err {
        sqlx::Error::Database(db) => {
            db.is_unique_violation() && constraint.is_none_or(|name| db.constraint() == Some(name))
        }
        _ => false,
    }
}
