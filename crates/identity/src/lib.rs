//! Identity: user accounts, password hashing and opaque session tokens.
//!
//! - Passwords are hashed with Argon2id; raw passwords are never stored or logged.
//! - Session tokens are 256-bit random values. Only their SHA-256 hash is stored,
//!   so a database leak does not reveal usable tokens.
//! - Login is constant-shape: unknown emails still run a password verification so
//!   response timing does not reveal which emails are registered.

pub mod account;
pub mod closure;
pub mod email_change;
pub mod mfa;
pub mod notification_prefs;
pub mod password;
pub mod recovery;
pub mod security_alerts;
pub mod sessions;
pub mod token;
pub mod user_tokens;
pub mod users;

pub use sessions::{AuthenticatedSession, Session};
pub use users::{LoginInput, RegisterInput, User, UserStatus};
