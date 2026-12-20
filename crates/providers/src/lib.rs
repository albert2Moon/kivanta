//! Payment provider integration boundary.
//!
//! ```text
//! Payment engine (kivanta-payments)
//!     └── ProviderRouter
//!           ├── MTN MoMo Uganda adapter      (sandbox-tested)
//!           ├── Airtel Money Uganda adapter  (not yet implemented)
//!           └── future providers
//! ```
//!
//! Adapters translate between Kivanta's normalised model and each provider's API.
//! They must: verify callbacks before trusting them, support status queries for
//! reconciliation, and never log credentials or full customer numbers.
//!
//! Only the MTN adapter is implemented, and only sandbox credentials exist.
//! Holding API access does not by itself authorise multi-merchant aggregation;
//! commercial/regulatory approval is a prerequisite for going live.

pub mod adapters;
mod msisdn;
mod router;

use async_trait::async_trait;
use kivanta_core::{money::Money, text_enum};

pub use payouts::{AccountBalance, PayoutProvider, TransferAccepted, TransferRequest};

mod payouts;

pub use msisdn::{Msisdn, MsisdnError};
pub use router::{ProviderRouter, RoutingError};

text_enum! {
    pub enum ProviderId {
        MtnMomoUg => "mtn_momo_ug",
        AirtelMoneyUg => "airtel_money_ug",
    }
}

/// A request to collect money from a customer's mobile money account.
#[derive(Debug, Clone)]
pub struct CollectionRequest {
    /// Kivanta's payment attempt id, sent to the provider as the external reference.
    pub reference: String,
    pub amount: Money,
    pub payer: Msisdn,
    /// Short text shown to the payer by the provider, where supported.
    pub description: String,
}

/// The provider accepted the request for processing (NOT a successful payment).
#[derive(Debug, Clone)]
pub struct CollectionAccepted {
    pub provider_reference: String,
}

/// Provider outcome normalised across providers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderOutcome {
    Pending,
    Successful {
        provider_reference: String,
    },
    Failed {
        reason: String,
    },
    /// The provider could not tell us; must be retried / reconciled.
    Unknown,
}

/// A callback whose authenticity has been verified by the adapter.
#[derive(Debug, Clone)]
pub struct VerifiedCallback {
    pub reference: String,
    pub outcome: ProviderOutcome,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("provider {0} is not configured")]
    NotConfigured(ProviderId),
    #[error("provider {0} integration is not implemented yet")]
    NotImplemented(ProviderId),
    #[error("provider rejected the request: {code}")]
    Rejected { code: String, message: String },
    #[error("callback failed verification")]
    InvalidCallback,
    #[error("provider request timed out")]
    Timeout,
    #[error("provider transport error: {0}")]
    Transport(String),
}

/// The registered holder of an active mobile money account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountHolder {
    /// The name the provider has registered for the number, e.g. "Jane Nakato".
    pub name: String,
}

/// Contract every mobile money adapter implements.
#[async_trait]
pub trait MobileMoneyProvider: Send + Sync {
    fn id(&self) -> ProviderId;

    /// Requests a collection. Must be idempotent on `request.reference`.
    async fn request_collection(
        &self,
        request: &CollectionRequest,
    ) -> Result<CollectionAccepted, ProviderError>;

    /// Queries the provider for the authoritative status of a collection.
    async fn collection_status(&self, reference: &str) -> Result<ProviderOutcome, ProviderError>;

    /// Verifies an inbound callback. Unverifiable callbacks must be rejected; the
    /// engine additionally confirms outcomes with [`Self::collection_status`].
    fn verify_callback(
        &self,
        headers: &http::HeaderMap,
        body: &[u8],
    ) -> Result<VerifiedCallback, ProviderError>;

    /// Looks up who holds `msisdn`. `Ok(None)` when it is not an active account.
    /// Used to confirm a payout number before money is sent to it.
    async fn account_holder(
        &self,
        _msisdn: &Msisdn,
    ) -> Result<Option<AccountHolder>, ProviderError> {
        Err(ProviderError::NotImplemented(self.id()))
    }

    /// The available balance of Kivanta's collection account (reconciliation).
    async fn collection_balance(&self) -> Result<AccountBalance, ProviderError> {
        Err(ProviderError::NotImplemented(self.id()))
    }
}

/// A plain explanation of why a payment failed, for the payer, the business
/// and developers. `reason` is what the network said (MTN codes or Airtel
/// messages, lowercased by the engine); unknown reasons get a general message.
pub fn failure_message(reason: &str) -> &'static str {
    let r = reason.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| r.contains(w));
    if has(&["expired", "timeout", "timed out", "no_final_answer"]) {
        "The prompt wasn't approved in time. Try again and approve it on the phone."
    } else if has(&["low_balance_or_payee_limit"]) {
        "The payer's balance or mobile money limits don't allow this payment."
    } else if has(&["balance", "funds", "insufficient"]) {
        "There isn't enough money on the mobile money account. Top up and try again."
    } else if has(&["pin"]) {
        "A wrong PIN was entered. Try again with the right PIN."
    } else if has(&["rejected", "declined", "cancel", "refused"]) {
        "The payment was declined on the phone."
    } else if has(&[
        "not_found",
        "not found",
        "not registered",
        "invalid_msisdn",
        "invalid msisdn",
        "invalid number",
    ]) {
        "This number isn't registered for mobile money. Check the number and try again."
    } else if has(&["limit"]) {
        "A mobile money limit was reached. Try a smaller amount or contact the network."
    } else {
        "The network couldn't complete the payment. Try again in a few minutes."
    }
}

#[cfg(test)]
mod failure_tests {
    use super::failure_message;

    #[test]
    fn known_reasons_are_explained() {
        assert!(failure_message("expired").contains("in time"));
        assert!(failure_message("not_enough_funds").contains("enough money"));
        assert!(failure_message("approval_rejected").contains("declined"));
        assert!(failure_message("payer_not_found").contains("registered"));
        assert!(
            failure_message("low_balance_or_payee_limit_reached_or_not_allowed").contains("limits")
        );
        assert!(failure_message("Incorrect PIN entered").contains("PIN"));
        assert!(failure_message("internal_processing_error").contains("few minutes"));
    }
}
