//! Africa's Talking SMS.
//!
//! `POST {base}/version1/messaging` (form encoded, `apiKey` header). The sandbox
//! (`https://api.sandbox.africastalking.com`, username `sandbox`) shows messages
//! in the Africa's Talking simulator and sends nothing to real phones.
//!
//! Per-recipient status codes: 100 Processed, 101 Sent, 102 Queued are accepted;
//! 401–407 are permanent refusals; 500–502 are temporary provider problems.

use std::time::Duration;

use async_trait::async_trait;
use kivanta_observability::mask_phone;
use reqwest::Client;
use serde::Deserialize;

use crate::{DeliveryReceipt, NotificationError, SmsMessage, SmsSender};

pub const SANDBOX_BASE_URL: &str = "https://api.sandbox.africastalking.com";
pub const LIVE_BASE_URL: &str = "https://api.africastalking.com";

#[derive(Clone)]
pub struct AfricasTalkingConfig {
    pub username: String,
    pub api_key: String,
    /// Registered sender ID or short code; the account default when absent.
    pub sender_id: Option<String>,
    pub base_url: String,
}

impl std::fmt::Debug for AfricasTalkingConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AfricasTalkingConfig")
            .field("username", &self.username)
            .field("api_key", &"[redacted]")
            .field("sender_id", &self.sender_id)
            .field("base_url", &self.base_url)
            .finish()
    }
}

impl AfricasTalkingConfig {
    /// Reads `AFRICASTALKING_USERNAME`, `AFRICASTALKING_API_KEY`, optional
    /// `AFRICASTALKING_SENDER_ID` and `AFRICASTALKING_BASE_URL`. The username
    /// `sandbox` selects the sandbox. `None` when not configured.
    pub fn from_env() -> Option<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let username = var("AFRICASTALKING_USERNAME")?;
        let api_key = var("AFRICASTALKING_API_KEY")?;
        let base_url = var("AFRICASTALKING_BASE_URL").unwrap_or_else(|| {
            if username == "sandbox" {
                SANDBOX_BASE_URL.into()
            } else {
                LIVE_BASE_URL.into()
            }
        });
        Some(Self {
            username,
            api_key,
            sender_id: var("AFRICASTALKING_SENDER_ID"),
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    pub fn is_sandbox(&self) -> bool {
        self.username == "sandbox"
    }
}

pub struct AfricasTalkingSms {
    config: AfricasTalkingConfig,
    client: Client,
}

impl AfricasTalkingSms {
    pub fn new(config: AfricasTalkingConfig) -> Self {
        // Africa's Talking's firewall answers 403 to requests without a User-Agent.
        let client = Client::builder()
            .user_agent(concat!("kivanta/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("reqwest client");
        Self { config, client }
    }
}

impl AfricasTalkingSms {
    /// Reads the account's user data (`GET /version1/user`): proves the username
    /// and API key work. Sends no message.
    pub async fn check_credentials(&self) -> Result<(), NotificationError> {
        let response = self
            .client
            .get(format!("{}/version1/user", self.config.base_url))
            .query(&[("username", self.config.username.as_str())])
            .header("apiKey", &self.config.api_key)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                NotificationError::Temporary(format!(
                    "Africa's Talking unreachable: {}",
                    e.without_url()
                ))
            })?;
        let status = response.status();
        if status.is_success() {
            Ok(())
        } else if status.is_server_error() {
            Err(NotificationError::Temporary(format!(
                "Africa's Talking returned {}",
                status.as_u16()
            )))
        } else {
            Err(NotificationError::Provider(format!(
                "Africa's Talking refused the username or API key ({})",
                status.as_u16()
            )))
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Response {
    #[serde(rename = "SMSMessageData")]
    data: Data,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Data {
    #[serde(default)]
    message: String,
    #[serde(default)]
    recipients: Vec<Recipient>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recipient {
    status_code: u16,
    #[serde(default)]
    status: String,
    #[serde(default)]
    message_id: Option<String>,
}

#[async_trait]
impl SmsSender for AfricasTalkingSms {
    async fn send_sms(&self, message: &SmsMessage) -> Result<DeliveryReceipt, NotificationError> {
        let to = format!("+{}", message.to.trim_start_matches('+'));
        let mut form = vec![
            ("username", self.config.username.as_str()),
            ("to", to.as_str()),
            ("message", message.body.as_str()),
        ];
        if let Some(from) = &self.config.sender_id {
            form.push(("from", from.as_str()));
        }
        let response = self
            .client
            .post(format!("{}/version1/messaging", self.config.base_url))
            .header("apiKey", &self.config.api_key)
            .header("Accept", "application/json")
            .form(&form)
            .send()
            .await
            .map_err(|e| {
                NotificationError::Temporary(format!("Africa's Talking unreachable: {e}"))
            })?;
        let status = response.status();
        if status.is_server_error() || status.as_u16() == 429 {
            return Err(NotificationError::Temporary(format!(
                "Africa's Talking returned {status}"
            )));
        }
        if !status.is_success() {
            // 401 bad key, 400 bad request: our configuration, not the message.
            return Err(NotificationError::Temporary(format!(
                "Africa's Talking refused the request ({status}); check the username and API key"
            )));
        }
        let body: Response = response
            .json()
            .await
            .map_err(|e| NotificationError::Temporary(format!("unexpected response: {e}")))?;
        let Some(recipient) = body.data.recipients.into_iter().next() else {
            return Err(NotificationError::Provider(format!(
                "not sent: {}",
                body.data.message
            )));
        };
        tracing::info!(to = %mask_phone(&message.to), code = recipient.status_code, "sms handed to Africa's Talking");
        match recipient.status_code {
            100..=102 => Ok(DeliveryReceipt {
                provider: "africastalking",
                provider_message_id: recipient.message_id,
                delivered_to_provider: true,
            }),
            403 | 404 | 406 => Err(NotificationError::InvalidRecipient),
            500..=599 | 405 => Err(NotificationError::Temporary(format!(
                "Africa's Talking: {}",
                recipient.status
            ))),
            _ => Err(NotificationError::Provider(format!(
                "refused by Africa's Talking: {}",
                recipient.status
            ))),
        }
    }
}
