//! Sending money out of Kivanta's provider account to a payee (payouts).

use async_trait::async_trait;
use kivanta_core::money::Money;

use crate::{Msisdn, ProviderError, ProviderId, ProviderOutcome};

/// A request to send money from Kivanta's account to a mobile money number.
#[derive(Debug, Clone)]
pub struct TransferRequest {
    /// Kivanta's payout id (a UUID), sent as the provider's external reference.
    /// Retrying with the same reference must never send the money twice.
    pub reference: String,
    pub amount: Money,
    pub payee: Msisdn,
    /// Short text shown to the payee, where supported.
    pub note: String,
}

/// The provider accepted the transfer for processing (NOT a completed transfer).
#[derive(Debug, Clone)]
pub struct TransferAccepted {
    pub provider_reference: String,
}

/// Money available in Kivanta's own provider account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountBalance {
    /// As the provider reports it, e.g. "125000" or "10.50".
    pub available: String,
    /// The provider's currency code; `EUR` in MTN's sandbox.
    pub currency: String,
}

/// Contract every payout (disbursement) adapter implements.
#[async_trait]
pub trait PayoutProvider: Send + Sync {
    fn id(&self) -> ProviderId;

    /// Starts a transfer. Must be idempotent on `request.reference`.
    async fn transfer(&self, request: &TransferRequest) -> Result<TransferAccepted, ProviderError>;

    /// The provider's authoritative status of a transfer. `Unknown` when the
    /// provider has no record yet: the caller must not assume it failed.
    async fn transfer_status(&self, reference: &str) -> Result<ProviderOutcome, ProviderError>;

    /// The available balance of Kivanta's payout account.
    async fn balance(&self) -> Result<AccountBalance, ProviderError>;
}
