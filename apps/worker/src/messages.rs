//! Sends queued messages (SMS and email) to their provider.

use std::sync::Arc;

use kivanta_config::WorkerConfig;
use kivanta_database::PgPool;
use kivanta_notifications::{
    Channel, EmailMessage, EmailSender, NotificationError, SmsMessage, SmsSender,
    africastalking::{AfricasTalkingConfig, AfricasTalkingSms},
    messages::{self, MessageRow},
};
use kivanta_projects::Environment;
use tokio_util::sync::CancellationToken;

pub struct Senders {
    email: Arc<dyn EmailSender>,
    sms_sandbox: Option<Arc<dyn SmsSender>>,
    sms_live: Option<Arc<dyn SmsSender>>,
}

impl Senders {
    pub fn new(config: &WorkerConfig) -> anyhow::Result<Self> {
        let mut senders = Self {
            email: crate::handlers::email_sender(config)?,
            sms_sandbox: None,
            sms_live: None,
        };
        match AfricasTalkingConfig::from_env() {
            Some(at) => {
                let sandbox = at.is_sandbox();
                let sender: Arc<dyn SmsSender> = Arc::new(AfricasTalkingSms::new(at));
                if sandbox {
                    senders.sms_sandbox = Some(sender);
                } else {
                    senders.sms_live = Some(sender);
                }
                tracing::info!(sandbox, "SMS through Africa's Talking");
            }
            None => {
                tracing::warn!("AFRICASTALKING_* not set: queued SMS will fail and be refunded")
            }
        }
        Ok(senders)
    }
}

pub async fn run(
    pool: PgPool,
    config: WorkerConfig,
    senders: Senders,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    loop {
        let due = match messages::claim_due(&pool, config.batch_size).await {
            Ok(due) => due,
            Err(err) => {
                tracing::error!(error = ?err, "claiming messages failed");
                Vec::new()
            }
        };
        let worked = due.len();
        for row in due {
            if let Err(err) = send(&pool, &senders, &row).await {
                tracing::error!(error = ?err, message_id = %row.id, "recording message outcome failed");
            }
        }
        if worked == 0 {
            tokio::select! {
                () = shutdown.cancelled() => return Ok(()),
                () = tokio::time::sleep(config.poll_interval) => {}
            }
        } else if shutdown.is_cancelled() {
            return Ok(());
        }
    }
}

async fn send(pool: &PgPool, senders: &Senders, row: &MessageRow) -> kivanta_core::Result<()> {
    let result = match row.channel {
        Channel::Sms => {
            let sender = match row.environment {
                Environment::Sandbox => senders.sms_sandbox.as_ref(),
                Environment::Live => senders.sms_live.as_ref(),
            };
            let Some(sender) = sender else {
                return messages::mark_failed(
                    pool,
                    row,
                    "SMS sending is not set up for this environment",
                )
                .await;
            };
            sender
                .send_sms(&SmsMessage {
                    to: row.recipient.clone(),
                    body: row.body.clone(),
                })
                .await
        }
        Channel::Email => {
            senders
                .email
                .send_email(&EmailMessage {
                    to: row.recipient.clone(),
                    subject: row.subject.clone().unwrap_or_default(),
                    text_body: row.body.clone(),
                    html_body: None,
                })
                .await
        }
    };
    match result {
        Ok(receipt) if receipt.delivered_to_provider => {
            messages::mark_sent(
                pool,
                row.id,
                receipt.provider,
                receipt.provider_message_id.as_deref(),
            )
            .await
        }
        Ok(_) => {
            messages::mark_failed(pool, row, "email sending is not set up on this server").await
        }
        Err(NotificationError::Temporary(reason)) => {
            tracing::warn!(message_id = %row.id, %reason, "message will be retried");
            messages::retry_later(pool, row, &reason).await
        }
        Err(NotificationError::InvalidRecipient) => {
            messages::mark_failed(pool, row, "the provider refused the recipient").await
        }
        Err(err) => messages::mark_failed(pool, row, &err.to_string()).await,
    }
}
