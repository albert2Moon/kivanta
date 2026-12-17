//! Provider adapters. Each is a placeholder that documents its integration
//! points and returns [`crate::ProviderError::NotImplemented`]; none moves money.
//! Implementing an adapter requires sandbox credentials, certification with the
//! provider and a security review of callback verification.

pub mod airtel;
pub mod mtn;
