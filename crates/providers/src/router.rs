use std::{collections::HashMap, sync::Arc};

use crate::{MobileMoneyProvider, Msisdn, ProviderId};

/// Selects the provider for a payer's number.
///
/// The prefix table is **provisional** and must be confirmed against the current
/// Uganda Communications Commission numbering plan before going live. Number
/// portability may make prefix routing insufficient; callers may pass an explicit
/// provider chosen by the payer, which always takes precedence.
pub struct ProviderRouter {
    providers: HashMap<ProviderId, Arc<dyn MobileMoneyProvider>>,
    prefixes: Vec<(&'static str, ProviderId)>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RoutingError {
    #[error("no provider serves this number")]
    NoRoute,
    #[error("provider {0} is not enabled")]
    ProviderUnavailable(ProviderId),
}

impl Default for ProviderRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderRouter {
    pub fn new() -> Self {
        Self {
            providers: HashMap::new(),
            // National two-digit prefixes after the leading 0 (e.g. 077 -> "77").
            prefixes: vec![
                ("76", ProviderId::MtnMomoUg),
                ("77", ProviderId::MtnMomoUg),
                ("78", ProviderId::MtnMomoUg),
                ("70", ProviderId::AirtelMoneyUg),
                ("74", ProviderId::AirtelMoneyUg),
                ("75", ProviderId::AirtelMoneyUg),
            ],
        }
    }

    pub fn register(&mut self, provider: Arc<dyn MobileMoneyProvider>) {
        self.providers.insert(provider.id(), provider);
    }

    /// The registered adapter for `id`, if any.
    pub fn provider(&self, id: ProviderId) -> Option<Arc<dyn MobileMoneyProvider>> {
        self.providers.get(&id).cloned()
    }

    pub fn provider_for_number(&self, msisdn: &Msisdn) -> Option<ProviderId> {
        let prefix = msisdn.national_prefix();
        self.prefixes
            .iter()
            .find(|(p, _)| *p == prefix)
            .map(|(_, id)| *id)
    }

    pub fn route(
        &self,
        msisdn: &Msisdn,
        preferred: Option<ProviderId>,
    ) -> Result<Arc<dyn MobileMoneyProvider>, RoutingError> {
        let id = preferred
            .or_else(|| self.provider_for_number(msisdn))
            .ok_or(RoutingError::NoRoute)?;
        self.providers
            .get(&id)
            .cloned()
            .ok_or(RoutingError::ProviderUnavailable(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::mtn::{MtnMomoAdapter, MtnMomoConfig};

    #[test]
    fn routes_by_prefix_and_reports_unavailable() {
        let mut router = ProviderRouter::new();
        let mtn_number = Msisdn::parse_ug("0772000000").expect("valid");
        let airtel_number = Msisdn::parse_ug("0752000000").expect("valid");
        assert_eq!(
            router.provider_for_number(&mtn_number),
            Some(ProviderId::MtnMomoUg)
        );
        assert_eq!(
            router.provider_for_number(&airtel_number),
            Some(ProviderId::AirtelMoneyUg)
        );

        assert!(matches!(
            router.route(&mtn_number, None),
            Err(RoutingError::ProviderUnavailable(ProviderId::MtnMomoUg))
        ));
        router.register(Arc::new(MtnMomoAdapter::new(MtnMomoConfig {
            base_url: "http://127.0.0.1:9".into(),
            subscription_key: "s".into(),
            api_user: "u".into(),
            api_key: "k".into(),
            target_environment: "sandbox".into(),
            callback_url: None,
        })));
        assert!(router.route(&mtn_number, None).is_ok());
        assert!(router.route(&airtel_number, None).is_err());
    }
}
