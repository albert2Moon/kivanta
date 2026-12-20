use kivanta_payments::{engine::Providers, provider_credentials::ProviderRegistry};
use std::{sync::Arc, time::Duration};

use kivanta_config::ApiConfig;
use kivanta_database::PgPool;
use kivanta_storage::{LocalStore, ObjectStore};

use crate::rate_limit::{FixedWindowLimiter, RateLimiter};

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<ApiConfig>,
    /// Limits authentication attempts per client and per account.
    pub auth_limiter: Arc<dyn RateLimiter>,
    /// Uploaded files (verification documents).
    pub store: Arc<dyn ObjectStore>,
    /// Provider adapters per environment, rebuilt when credentials change.
    pub providers: Arc<ProviderRegistry>,
    /// Seals secrets before they are stored (webhook secrets, provider credentials).
    pub secrets: Arc<kivanta_webhooks::SecretsKey>,
    /// API key requests per organisation, sized by its plan.
    pub api_limiter: Arc<crate::rate_limit::PlanRateLimiter>,
}

impl AppState {
    pub fn new(db: PgPool, config: ApiConfig) -> Self {
        let limiter =
            FixedWindowLimiter::new(config.auth_rate_limit_per_minute, Duration::from_secs(60));
        let store = Arc::new(LocalStore::new(config.storage_dir.clone()));
        let secrets = Arc::new(kivanta_webhooks::SecretsKey::new(
            config.secrets_key.expose(),
        ));
        Self {
            db,
            config: Arc::new(config),
            auth_limiter: Arc::new(limiter),
            store,
            providers: Arc::new(ProviderRegistry::fixed(Providers::default())),
            secrets,
            api_limiter: Arc::default(),
        }
    }

    /// Uses these provider adapters (from the environment in `main`, fakes in tests).
    pub fn with_providers(mut self, providers: Providers) -> Self {
        self.providers = Arc::new(ProviderRegistry::fixed(providers));
        self
    }

    /// Uses credentials from the database and environment file, refreshed by `main`.
    pub fn with_registry(mut self, registry: Arc<ProviderRegistry>) -> Self {
        self.providers = registry;
        self
    }
}
