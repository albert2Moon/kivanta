//! Topic handlers. Handlers must be idempotent: delivery is at-least-once.

use std::{collections::HashMap, sync::Arc};

use anyhow::Context;
use async_trait::async_trait;
use kivanta_config::WorkerConfig;
use kivanta_database::PgPool;
use kivanta_notifications::{EmailMessage, EmailSender, LogSender};
use kivanta_outbox::{ClaimedEvent, topics};
use uuid::Uuid;

#[async_trait]
pub trait Handler: Send + Sync {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()>;
}

pub struct Registry {
    handlers: HashMap<&'static str, Arc<dyn Handler>>,
}

impl Registry {
    pub fn new(config: &WorkerConfig, pool: PgPool) -> Self {
        // A real email provider is not integrated yet. Outside development/test the
        // sender is absent, so email events fail visibly instead of pretending.
        let email: Option<Arc<dyn EmailSender>> = if config.env.is_production() {
            None
        } else {
            Some(Arc::new(LogSender))
        };

        let mut handlers: HashMap<&'static str, Arc<dyn Handler>> = HashMap::new();
        handlers.insert(
            topics::USER_REGISTERED,
            Arc::new(WelcomeEmail { pool, email }),
        );
        Self { handlers }
    }

    pub fn topics(&self) -> Vec<&'static str> {
        let mut topics: Vec<_> = self.handlers.keys().copied().collect();
        topics.sort_unstable();
        topics
    }

    pub async fn dispatch(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        match self.handlers.get(event.topic.as_str()) {
            Some(handler) => handler.handle(event).await,
            None => {
                // No subscriber yet (e.g. webhooks for this topic are not built).
                tracing::debug!("no handler registered; acknowledging");
                Ok(())
            }
        }
    }
}

/// Sends a welcome email after registration.
struct WelcomeEmail {
    pool: PgPool,
    email: Option<Arc<dyn EmailSender>>,
}

#[async_trait]
impl Handler for WelcomeEmail {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let sender = self
            .email
            .as_ref()
            .context("no email provider configured")?;
        let user_id: Uuid = event
            .payload
            .get("user_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.user_id missing")?;
        let Some(user) = kivanta_identity::users::find_by_id(&self.pool, user_id).await? else {
            tracing::warn!("user no longer exists; skipping");
            return Ok(());
        };
        let message = EmailMessage {
            to: user.email.clone(),
            subject: "Welcome to Kivanta".into(),
            text_body: format!(
                "Hi {},\n\nYour Kivanta account has been created. Sign in to finish onboarding.\n",
                user.full_name
            ),
            html_body: None,
        };
        let receipt = sender.send_email(&message).await?;
        tracing::info!(
            provider = receipt.provider,
            delivered = receipt.delivered_to_provider,
            "welcome email processed"
        );
        Ok(())
    }
}
