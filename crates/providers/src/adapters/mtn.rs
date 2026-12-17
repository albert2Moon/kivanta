//! MTN Mobile Money Uganda (MoMo Open API: collections product).
//!
//! Planned integration points:
//! - request collection (request-to-pay) with Kivanta's reference as external id,
//! - transaction status query (authoritative for reconciliation),
//! - callback verification (callbacks are never trusted without verification and
//!   a confirming status query).

use async_trait::async_trait;

use crate::{
    CollectionAccepted, CollectionRequest, MobileMoneyProvider, ProviderError, ProviderId,
    ProviderOutcome, VerifiedCallback,
};

#[derive(Debug, Default)]
pub struct MtnMomoAdapter;

impl MtnMomoAdapter {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl MobileMoneyProvider for MtnMomoAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::MtnMomoUg
    }

    async fn request_collection(
        &self,
        _request: &CollectionRequest,
    ) -> Result<CollectionAccepted, ProviderError> {
        Err(ProviderError::NotImplemented(self.id()))
    }

    async fn collection_status(&self, _reference: &str) -> Result<ProviderOutcome, ProviderError> {
        Err(ProviderError::NotImplemented(self.id()))
    }

    fn verify_callback(
        &self,
        _headers: &http::HeaderMap,
        _body: &[u8],
    ) -> Result<VerifiedCallback, ProviderError> {
        Err(ProviderError::InvalidCallback)
    }
}
