use std::{sync::Arc, time::Duration};

use kivanta_config::ApiConfig;
use kivanta_database::PgPool;

use crate::rate_limit::{FixedWindowLimiter, RateLimiter};

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<ApiConfig>,
    /// Limits authentication attempts per client and per account.
    pub auth_limiter: Arc<dyn RateLimiter>,
}

impl AppState {
    pub fn new(db: PgPool, config: ApiConfig) -> Self {
        let limiter =
            FixedWindowLimiter::new(config.auth_rate_limit_per_minute, Duration::from_secs(60));
        Self {
            db,
            config: Arc::new(config),
            auth_limiter: Arc::new(limiter),
        }
    }
}
