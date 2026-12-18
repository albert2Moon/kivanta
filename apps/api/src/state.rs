use kivanta_payments::engine::Providers;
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
    /// Mobile money adapters per environment. Empty unless configured.
    pub providers: Arc<Providers>,
    /// Seals webhook signing secrets before they are stored.
    pub webhook_secrets: Arc<kivanta_webhooks::SecretsKey>,
}

impl AppState {
    pub fn new(db: PgPool, config: ApiConfig) -> Self {
        let limiter =
            FixedWindowLimiter::new(config.auth_rate_limit_per_minute, Duration::from_secs(60));
        let store = Arc::new(LocalStore::new(config.storage_dir.clone()));
        let webhook_secrets = Arc::new(kivanta_webhooks::SecretsKey::new(
            config.webhook_secrets_key.expose(),
        ));
        Self {
            db,
            config: Arc::new(config),
            auth_limiter: Arc::new(limiter),
            store,
            providers: Arc::new(Providers::default()),
            webhook_secrets,
        }
    }

    /// Uses these provider adapters (from the environment in `main`, fakes in tests).
    pub fn with_providers(mut self, providers: Providers) -> Self {
        self.providers = Arc::new(providers);
        self
    }
}
