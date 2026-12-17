//! Provider adapters.
//!
//! - [`mtn`]: MTN MoMo Collection API, tested against the MTN sandbox. Going live
//!   still needs MTN's production onboarding and commercial approval.
//! - [`airtel`]: placeholder returning [`crate::ProviderError::NotImplemented`].

pub mod airtel;
pub mod mtn;
