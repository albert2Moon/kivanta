//! Notification boundary (email and SMS).
//!
//! Architecture:
//! - Producers never send directly. They write an outbox event in their own
//!   transaction; the worker turns it into a delivery. A notification failure can
//!   therefore never roll back or block a payment.
//! - Delivery goes through the [`EmailSender`] / [`SmsSender`] traits so providers
//!   can be swapped per country or per channel.
//! - Usage is billed against organization-owned **credits**, purchased separately
//!   per [`CreditKind`] and optionally allocated to projects. Credit accounting is
//!   planned (tables `credit_accounts`, `credit_transactions`, `credit_allocations`)
//!   and is not implemented in this phase; balances will be integer unit counts.
//!
//! Only [`LogSender`] exists today: it records that a message *would* be sent and
//! delivers nothing. It is refused outside development/test by the worker.

pub mod smtp;

use async_trait::async_trait;
use kivanta_core::text_enum;
use kivanta_observability::{mask_email, mask_phone};

text_enum! {
    pub enum Channel {
        Email => "email",
        Sms => "sms",
    }
}

text_enum! {
    /// Credits are purchased per channel; one credit = one email / one SMS segment.
    pub enum CreditKind {
        Email => "email",
        Sms => "sms",
    }
}

#[derive(Debug, Clone)]
pub struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub text_body: String,
    pub html_body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SmsMessage {
    /// International format without `+`.
    pub to: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryReceipt {
    pub provider: &'static str,
    pub provider_message_id: Option<String>,
    /// False when the sender did not hand the message to a real provider.
    pub delivered_to_provider: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum NotificationError {
    #[error("recipient rejected")]
    InvalidRecipient,
    #[error("insufficient {0} credits")]
    InsufficientCredits(CreditKind),
    #[error("provider error: {0}")]
    Provider(String),
}

#[async_trait]
pub trait EmailSender: Send + Sync {
    async fn send_email(
        &self,
        message: &EmailMessage,
    ) -> Result<DeliveryReceipt, NotificationError>;
}

#[async_trait]
pub trait SmsSender: Send + Sync {
    async fn send_sms(&self, message: &SmsMessage) -> Result<DeliveryReceipt, NotificationError>;
}

/// Development sender: logs a masked summary and delivers nothing.
#[derive(Debug, Default, Clone)]
pub struct LogSender;

#[async_trait]
impl EmailSender for LogSender {
    async fn send_email(
        &self,
        message: &EmailMessage,
    ) -> Result<DeliveryReceipt, NotificationError> {
        tracing::info!(to = %mask_email(&message.to), subject = %message.subject, "email not delivered (log sender)");
        Ok(DeliveryReceipt {
            provider: "log",
            provider_message_id: None,
            delivered_to_provider: false,
        })
    }
}

#[async_trait]
impl SmsSender for LogSender {
    async fn send_sms(&self, message: &SmsMessage) -> Result<DeliveryReceipt, NotificationError> {
        tracing::info!(to = %mask_phone(&message.to), chars = message.body.chars().count(), "sms not delivered (log sender)");
        Ok(DeliveryReceipt {
            provider: "log",
            provider_message_id: None,
            delivered_to_provider: false,
        })
    }
}

/// Number of SMS segments a body uses (GSM-7: 160/153; otherwise UCS-2: 70/67).
/// Used for credit estimation.
pub fn sms_segments(body: &str) -> u32 {
    let gsm = body
        .chars()
        .all(|c| c.is_ascii() && !c.is_ascii_control() || c == '\n');
    let len = body.chars().count() as u32;
    let (single, multi) = if gsm { (160, 153) } else { (70, 67) };
    match len {
        0 => 0,
        n if n <= single => 1,
        n => n.div_ceil(multi),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments() {
        assert_eq!(sms_segments(""), 0);
        assert_eq!(sms_segments(&"a".repeat(160)), 1);
        assert_eq!(sms_segments(&"a".repeat(161)), 2);
        assert_eq!(sms_segments(&"ü".repeat(70)), 1);
        assert_eq!(sms_segments(&"ü".repeat(71)), 2);
    }
}
