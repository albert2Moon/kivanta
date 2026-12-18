//! Kivanta HTTP API.
//!
//! The API is the single authority for business rules. The web app (and future
//! SDKs) are clients; nothing they send — organization ids, roles, permissions —
//! is trusted without server-side authorization.

pub mod app;
pub mod error;
pub mod extract;
pub mod openapi;
pub mod rate_limit;
pub mod request_log;
pub mod routes;
pub mod state;

pub use app::build_router;
pub use state::AppState;
