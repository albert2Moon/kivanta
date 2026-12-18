//! SMTP delivery. Works with any provider that offers SMTP (Resend, Postmark,
//! Amazon SES, Mailgun …) and with local catchers such as Mailpit.

use async_trait::async_trait;
use kivanta_config::{SmtpConfig, SmtpTls};
use kivanta_observability::mask_email;
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart},
    transport::smtp::authentication::Credentials,
};

use crate::{DeliveryReceipt, EmailMessage, EmailSender, NotificationError};

pub struct SmtpSender {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpSender {
    pub fn new(config: &SmtpConfig, from: &str) -> Result<Self, NotificationError> {
        let builder = match config.tls {
            SmtpTls::None => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host),
            SmtpTls::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host)
                .map_err(|e| NotificationError::Provider(format!("invalid SMTP host: {e}")))?,
            SmtpTls::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host)
                .map_err(|e| NotificationError::Provider(format!("invalid SMTP host: {e}")))?,
        };
        let mut builder = builder.port(config.port);
        if let (Some(user), Some(password)) = (&config.username, &config.password) {
            builder =
                builder.credentials(Credentials::new(user.clone(), password.expose().clone()));
        }
        let from = from
            .parse::<Mailbox>()
            .map_err(|e| NotificationError::Provider(format!("invalid EMAIL_FROM: {e}")))?;
        Ok(Self {
            transport: builder.build(),
            from,
        })
    }
}

#[async_trait]
impl EmailSender for SmtpSender {
    async fn send_email(
        &self,
        message: &EmailMessage,
    ) -> Result<DeliveryReceipt, NotificationError> {
        let to = message
            .to
            .parse::<Mailbox>()
            .map_err(|_| NotificationError::InvalidRecipient)?;
        let body = match &message.html_body {
            Some(html) => {
                MultiPart::alternative_plain_html(message.text_body.clone(), html.clone())
            }
            None => MultiPart::alternative_plain_html(
                message.text_body.clone(),
                html_escape(&message.text_body),
            ),
        };
        let email = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(&message.subject)
            .multipart(body)
            .map_err(|e| NotificationError::Provider(format!("could not build message: {e}")))?;
        let response = self
            .transport
            .send(email)
            .await
            .map_err(|e| NotificationError::Temporary(format!("SMTP send failed: {e}")))?;
        tracing::info!(to = %mask_email(&message.to), code = %response.code(), "email accepted by SMTP server");
        Ok(DeliveryReceipt {
            provider: "smtp",
            provider_message_id: response.message().next().map(str::to_owned),
            delivered_to_provider: true,
        })
    }
}

fn html_escape(text: &str) -> String {
    format!(
        "<pre style=\"font-family:inherit;white-space:pre-wrap\">{}</pre>",
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    )
}
