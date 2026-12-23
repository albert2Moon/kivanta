//! Topic handlers. Handlers must be idempotent: delivery is at-least-once.

use std::{collections::HashMap, sync::Arc};

use anyhow::Context;
use async_trait::async_trait;
use kivanta_config::{EmailTransport, WorkerConfig};
use kivanta_database::PgPool;
use kivanta_identity::{
    User, UserStatus,
    user_tokens::{self, TokenPurpose},
};
use kivanta_notifications::{EmailSender, LogSender, smtp::SmtpSender};
use kivanta_outbox::{ClaimedEvent, topics};
use uuid::Uuid;

use crate::emails::{self, Recipient};

/// The configured email transport.
pub fn email_sender(config: &WorkerConfig) -> anyhow::Result<Arc<dyn EmailSender>> {
    Ok(match &config.email.transport {
        EmailTransport::Smtp(smtp) => Arc::new(SmtpSender::new(smtp, &config.email.from)?),
        // Configuration refuses the log transport in production.
        EmailTransport::Log => Arc::new(LogSender),
    })
}

#[async_trait]
pub trait Handler: Send + Sync {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()>;
}

pub struct Registry {
    handlers: HashMap<&'static str, Arc<dyn Handler>>,
}

impl Registry {
    pub fn new(
        config: &WorkerConfig,
        pool: PgPool,
        providers: Arc<kivanta_payments::provider_credentials::ProviderRegistry>,
    ) -> anyhow::Result<Self> {
        let sender = email_sender(config)?;
        let mailer = Arc::new(Mailer {
            pool,
            sender,
            base_url: config.email.app_base_url.clone(),
        });

        let mut handlers: HashMap<&'static str, Arc<dyn Handler>> = HashMap::new();
        // A new account gets its verification email straight away.
        handlers.insert(
            topics::USER_REGISTERED,
            Arc::new(SendEmail {
                mailer: mailer.clone(),
                kind: Kind::Verification,
            }),
        );
        handlers.insert(
            topics::EMAIL_VERIFICATION_REQUESTED,
            Arc::new(SendEmail {
                mailer: mailer.clone(),
                kind: Kind::Verification,
            }),
        );
        handlers.insert(
            topics::PASSWORD_RESET_REQUESTED,
            Arc::new(SendEmail {
                mailer: mailer.clone(),
                kind: Kind::PasswordReset,
            }),
        );
        handlers.insert(
            topics::INVITATION_SEND_REQUESTED,
            Arc::new(SendInvitation {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::STAFF_INVITATION_SEND_REQUESTED,
            Arc::new(SendStaffInvitation {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::VERIFICATION_DECIDED,
            Arc::new(SendVerificationDecision {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::BILLING_REMINDER_DUE,
            Arc::new(SendBillingReminder {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::PAYOUT_ACCOUNT_CHANGED,
            Arc::new(SendPayoutAccountChanged {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::API_KEY_CREATED,
            Arc::new(SendApiKeyCreated {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::EXPORT_REQUESTED,
            Arc::new(BuildExport {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::ACCOUNT_CLOSED,
            Arc::new(SendAccountClosed {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::PAYOUT_FINISHED,
            Arc::new(SendPayoutFinished {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::SECURITY_ALERT,
            Arc::new(SendSecurityAlert {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::EMAIL_CHANGE_REQUESTED,
            Arc::new(SendEmailChange {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::REFUND_APPROVAL_NEEDED,
            Arc::new(SendRefundApprovalNeeded {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::ORGANIZATION_MFA_REQUIRED,
            Arc::new(SendMfaRequired {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::WORK_ASSIGNED,
            Arc::new(SendWorkAssigned {
                mailer: mailer.clone(),
            }),
        );
        handlers.insert(
            topics::STAFF_ALERT,
            Arc::new(SendStaffAlert { mailer, providers }),
        );
        Ok(Self { handlers })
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

struct Mailer {
    pool: PgPool,
    sender: Arc<dyn EmailSender>,
    base_url: String,
}

#[derive(Clone, Copy)]
enum Kind {
    Verification,
    PasswordReset,
}

struct SendEmail {
    mailer: Arc<Mailer>,
    kind: Kind,
}

#[async_trait]
impl Handler for SendEmail {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let user_id: Uuid = event
            .payload
            .get("user_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.user_id missing")?;
        let Some(user) = kivanta_identity::users::find_by_id(&self.mailer.pool, user_id).await?
        else {
            tracing::warn!("user no longer exists; skipping");
            return Ok(());
        };
        if skip(&user, self.kind) {
            tracing::info!("nothing to send for this user's current state");
            return Ok(());
        }

        // Create the token right before sending, so its plaintext exists only in the email.
        let purpose = match self.kind {
            Kind::Verification => TokenPurpose::EmailVerification,
            Kind::PasswordReset => TokenPurpose::PasswordReset,
        };
        let mut conn = self.mailer.pool.acquire().await?;
        let token = user_tokens::issue(&mut conn, user.id, purpose).await?;
        drop(conn);

        let recipient = Recipient {
            email: &user.email,
            name: &user.full_name,
        };
        let message = match self.kind {
            Kind::Verification => emails::email_verification(
                &recipient,
                &format!("{}/auth/verify-email?token={token}", self.mailer.base_url),
            ),
            Kind::PasswordReset => emails::password_reset(
                &recipient,
                &format!("{}/auth/reset-password?token={token}", self.mailer.base_url),
            ),
        };
        let receipt = self.mailer.sender.send_email(&message).await?;
        tracing::info!(provider = receipt.provider, delivered = receipt.delivered_to_provider, subject = %message.subject, "email processed");
        Ok(())
    }
}

/// Verification emails are pointless once verified; resets only go to active accounts.
fn skip(user: &User, kind: Kind) -> bool {
    match kind {
        Kind::Verification => user.email_verified_at.is_some(),
        Kind::PasswordReset => user.status != UserStatus::Active,
    }
}

/// Sends (or resends) an invitation with a fresh link.
struct SendInvitation {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendInvitation {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let invitation_id: Uuid = event
            .payload
            .get("invitation_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.invitation_id missing")?;
        let mut conn = self.mailer.pool.acquire().await?;
        let Some(details) =
            kivanta_organizations::invitations::prepare_email(&mut conn, invitation_id).await?
        else {
            tracing::info!("invitation is no longer pending; nothing to send");
            return Ok(());
        };
        drop(conn);
        let expires_on = details.expires_at.format("%-d %b %Y").to_string();
        let message = emails::invitation(
            &details.email,
            &emails::InvitationDetails {
                inviter: &details.inviter_name,
                organization: &details.organization_name,
                role: details.role.label(),
                expires_on: &expires_on,
            },
            &format!(
                "{}/invitations/accept?token={}",
                self.mailer.base_url, details.token
            ),
        );
        let receipt = self.mailer.sender.send_email(&message).await?;
        tracing::info!(
            provider = receipt.provider,
            delivered = receipt.delivered_to_provider,
            "invitation email processed"
        );
        Ok(())
    }
}

struct SendStaffInvitation {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendStaffInvitation {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let invitation_id: Uuid = event
            .payload
            .get("invitation_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.invitation_id missing")?;
        let mut conn = self.mailer.pool.acquire().await?;
        let Some(details) =
            kivanta_organizations::staff_invitations::prepare_email(&mut conn, invitation_id)
                .await?
        else {
            tracing::info!("staff invitation is no longer pending; nothing to send");
            return Ok(());
        };
        drop(conn);
        let expires_on = details.expires_at.format("%-d %b %Y").to_string();
        let role = if details.role.as_str() == "platform_super_admin" {
            "a super admin"
        } else {
            "support staff"
        };
        let message = emails::staff_invitation(
            &details.email,
            &details.inviter_name,
            role,
            &expires_on,
            &format!(
                "{}/invitations/staff?token={}",
                self.mailer.base_url, details.token
            ),
        );
        self.mailer.sender.send_email(&message).await?;
        tracing::info!("staff invitation email processed");
        Ok(())
    }
}

/// Emails an organisation's owners and admins about a verification decision.
struct SendVerificationDecision {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendVerificationDecision {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let id: Uuid = event
            .payload
            .get("verification_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.verification_id missing")?;
        let Some(details) =
            kivanta_organizations::verification::decision_email(&self.mailer.pool, id).await?
        else {
            return Ok(());
        };
        let section = match details.organization_kind {
            kivanta_organizations::OrganizationKind::Business => "business",
            kivanta_organizations::OrganizationKind::Developer => "developer",
        };
        let link = format!("{}/dashboard/{section}/verification", self.mailer.base_url);
        let outcome = emails::VerificationOutcome {
            organization: &details.organization_name,
            approved: details.approved,
            reason: details.reason.as_deref(),
        };
        // At-least-once delivery: a retry may resend to recipients that already got it.
        for (email, name) in &details.recipients {
            let message = emails::verification_decided(&Recipient { email, name }, &outcome, &link);
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::info!(
            recipients = details.recipients.len(),
            approved = details.approved,
            "verification decision emailed"
        );
        Ok(())
    }
}

/// Emails an organisation's owners and admins about an unpaid Kivanta invoice.
struct SendBillingReminder {
    mailer: Arc<Mailer>,
}

/// "UGX 30,000".
fn ugx(amount_minor: i64) -> String {
    let digits = amount_minor.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("UGX {out}")
}

#[async_trait]
impl Handler for SendBillingReminder {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let id: Uuid = event
            .payload
            .get("invoice_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.invoice_id missing")?;
        let kind: kivanta_payments::overdue::ReminderKind = event
            .payload
            .get("kind")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.kind missing")?;
        // Paid or voided since: nothing to remind about.
        let Some(details) =
            kivanta_payments::overdue::reminder_email(&self.mailer.pool, id, kind).await?
        else {
            return Ok(());
        };
        let section = if details.organization_kind == "business" {
            "business"
        } else {
            "developer"
        };
        let link = format!("{}/dashboard/{section}/billing", self.mailer.base_url);
        let invoice = format!("KV-{:06}", details.invoice_number);
        let amount = ugx(details.amount_minor);
        let due = details.due_date.format("%-d %b %Y").to_string();
        let reminder = emails::BillingReminder {
            kind,
            organization: &details.organization_name,
            invoice: &invoice,
            amount: &amount,
            due: &due,
            plan: &details.plan_name,
            current_plan: &details.current_plan_name,
            hold_after_days: kivanta_payments::overdue::HOLD_AFTER_DAYS,
        };
        // At-least-once delivery: a retry may resend to recipients that already got it.
        for (email, name) in &details.recipients {
            let message = emails::billing_reminder(&Recipient { email, name }, &reminder, &link);
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::info!(recipients = details.recipients.len(), kind = %kind, "billing reminder emailed");
        Ok(())
    }
}

/// Builds a data export ZIP, then emails the person who asked for it.
struct BuildExport {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for BuildExport {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let Some(r) =
            kivanta_payments::exports::build(&self.mailer.pool, event.aggregate_id).await?
        else {
            return Ok(());
        };
        let link = match (&r.organization_kind, r.scope) {
            (Some(kind), kivanta_payments::exports::ExportScope::Organization) => format!(
                "{}/dashboard/{}/settings#data",
                self.mailer.base_url,
                if kind == "business" {
                    "business"
                } else {
                    "developer"
                }
            ),
            _ => format!("{}/account#data", self.mailer.base_url),
        };
        let until = (r.expires_at + chrono::Duration::hours(3))
            .format("%-d %b %Y")
            .to_string();
        let message = emails::export_ready(
            &Recipient {
                email: &r.email,
                name: &r.full_name,
            },
            r.organization_name.as_deref(),
            &until,
            &link,
        );
        self.mailer.sender.send_email(&message).await?;
        tracing::info!(scope = %r.scope.as_str(), "data export ready and emailed");
        Ok(())
    }
}

/// Confirms an account closure to the old address.
struct SendAccountClosed {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendAccountClosed {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let field = |key: &str| {
            event
                .payload
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .with_context(|| format!("payload.{key} missing"))
        };
        let (email, name) = (field("email")?, field("full_name")?);
        let message = emails::account_closed(
            &Recipient {
                email: &email,
                name: &name,
            },
            &format!("{}/contact", self.mailer.base_url),
        );
        self.mailer.sender.send_email(&message).await?;
        tracing::info!("account closure emailed");
        Ok(())
    }
}

/// Tells everyone who can manage API keys that a key was created.
struct SendApiKeyCreated {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendApiKeyCreated {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let p = &event.payload;
        let Some(d) =
            kivanta_projects::api_keys::created_email(&self.mailer.pool, event.aggregate_id)
                .await?
        else {
            return Ok(());
        };
        let actor = match p
            .get("by_user_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse::<Uuid>().ok())
        {
            Some(id) => kivanta_identity::users::find_by_id(&self.mailer.pool, id).await?,
            None => None,
        };
        let device = emails::device_label(p.get("user_agent").and_then(|v| v.as_str()));
        let who = actor.map_or_else(|| "a team member".to_owned(), |u| u.full_name);
        let by = match p.get("ip_address").and_then(|v| v.as_str()) {
            Some(ip) => format!("{who} from {device} (IP address {ip})"),
            None => format!("{who} from {device}"),
        };
        let eat = chrono::FixedOffset::east_opt(3 * 3600).context("offset")?;
        let when = event
            .created_at
            .with_timezone(&eat)
            .format("%-d %b %Y, %H:%M EAT")
            .to_string();
        let project = format!("{} ({})", d.project_name, d.organization_name);
        let key = emails::ApiKeyCreated {
            key_name: &d.key_name,
            key_prefix: &d.key_prefix,
            live: d.environment == kivanta_projects::Environment::Live,
            project: &project,
            by: &by,
            when: &when,
        };
        let link = format!("{}/dashboard/developer/api-keys", self.mailer.base_url);
        for (email, name) in &d.recipients {
            let message = emails::api_key_created(&Recipient { email, name }, &key, &link);
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::info!(recipients = d.recipients.len(), "api key creation emailed");
        Ok(())
    }
}

/// Tells every owner that the payout number was set or changed.
struct SendPayoutAccountChanged {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendPayoutAccountChanged {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let id: Uuid = event
            .payload
            .get("payout_account_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.payout_account_id missing")?;
        let Some(d) =
            kivanta_payments::payout_accounts::change_email(&self.mailer.pool, id).await?
        else {
            return Ok(());
        };
        let section = if d.organization_kind == "business" {
            "business"
        } else {
            "developer"
        };
        let link = format!("{}/dashboard/{section}/balance", self.mailer.base_url);
        let payee = match &d.project_name {
            Some(project) => format!("{project} ({})", d.organization_name),
            None => d.organization_name.clone(),
        };
        let pending = d.status == kivanta_payments::payout_accounts::PayoutAccountStatus::Pending;
        // East Africa Time is UTC+3 all year.
        let when = (d.activates_at + chrono::Duration::hours(3))
            .format("%-d %b %Y, %H:%M EAT")
            .to_string();
        let p = &event.payload;
        let kind = p
            .get("event")
            .and_then(|v| v.as_str())
            .unwrap_or(kivanta_payments::payout_accounts::CHANGE_REQUESTED);
        let actor = match p
            .get("by_user_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse::<Uuid>().ok())
        {
            Some(user_id) => {
                kivanta_identity::users::find_by_id(&self.mailer.pool, user_id).await?
            }
            None => None,
        };
        let by = actor.map(|u| {
            let device = emails::device_label(p.get("user_agent").and_then(|v| v.as_str()));
            match p.get("ip_address").and_then(|v| v.as_str()) {
                Some(ip) => format!("{} from {device} (IP address {ip})", u.full_name),
                None => format!("{} from {device}", u.full_name),
            }
        });
        let change = emails::PayoutNumberChange {
            event: kind,
            payee: &payee,
            number: &d.number,
            account_name: &d.account_name,
            takes_effect: if pending { Some(when.as_str()) } else { None },
            by: by.as_deref(),
        };
        for (email, name) in &d.recipients {
            let message = emails::payout_number_changed(&Recipient { email, name }, &change, &link);
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::info!(
            recipients = d.recipients.len(),
            kind,
            "payout number change emailed"
        );
        Ok(())
    }
}

/// Tells every owner that a payout was paid or refused.
struct SendPayoutFinished {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendPayoutFinished {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        use kivanta_payments::payouts::{PayoutStatus, finished_email};
        let id: Uuid = event
            .payload
            .get("payout_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.payout_id missing")?;
        let Some(d) = finished_email(&self.mailer.pool, id).await? else {
            return Ok(());
        };
        let section = if d.organization_kind == "business" {
            "business"
        } else {
            "developer"
        };
        let link = format!("{}/dashboard/{section}/balance", self.mailer.base_url);
        let payee = match &d.project_name {
            Some(project) => format!("{project} ({})", d.organization_name),
            None => d.organization_name.clone(),
        };
        let (amount, fee, sent) = (ugx(d.amount_minor), ugx(d.mtn_fee_minor), ugx(d.sent_minor));
        let finished = emails::PayoutFinished {
            payee: &payee,
            paid: d.status == PayoutStatus::Succeeded,
            test: d.environment == kivanta_projects::Environment::Sandbox,
            number: &d.number,
            account_name: &d.account_name,
            amount: &amount,
            fee: &fee,
            sent: &sent,
            reference: d.provider_reference.as_deref(),
            network: d.network,
        };
        for (email, name) in &d.recipients {
            let message = emails::payout_finished(&Recipient { email, name }, &finished, &link);
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::info!(recipients = d.recipients.len(), "payout result emailed");
        Ok(())
    }
}

struct SendSecurityAlert {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendSecurityAlert {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let p = &event.payload;
        let user_id: Uuid = p
            .get("user_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.user_id missing")?;
        let kind = p
            .get("kind")
            .and_then(|v| v.as_str())
            .context("payload.kind missing")?;
        let at: chrono::DateTime<chrono::Utc> = p
            .get("at")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.at missing")?;
        let Some(user) = kivanta_identity::users::find_by_id(&self.mailer.pool, user_id).await?
        else {
            return Ok(());
        };
        if user.status != kivanta_identity::UserStatus::Active {
            return Ok(());
        }
        let eat = chrono::FixedOffset::east_opt(3 * 3600).context("offset")?;
        let when = at
            .with_timezone(&eat)
            .format("%-d %b %Y, %H:%M EAT")
            .to_string();
        let device = emails::device_label(p.get("user_agent").and_then(|v| v.as_str()));
        let alert = emails::SecurityAlert {
            kind,
            when: &when,
            device: &device,
            ip_address: p.get("ip_address").and_then(|v| v.as_str()),
        };
        let message = emails::security_alert(
            &Recipient {
                email: &user.email,
                name: &user.full_name,
            },
            &alert,
            &format!("{}/account", self.mailer.base_url),
            &format!("{}/auth/forgot-password", self.mailer.base_url),
        );
        self.mailer.sender.send_email(&message).await?;
        tracing::info!(kind, "security alert emailed");
        Ok(())
    }
}

struct SendEmailChange {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendEmailChange {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let id: Uuid = event
            .payload
            .get("email_change_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.email_change_id missing")?;
        // Tokens are created right before sending, so they exist only in the emails.
        let mut conn = self.mailer.pool.acquire().await?;
        let Some(m) = kivanta_identity::email_change::prepare_emails(&mut conn, id).await? else {
            return Ok(());
        };
        drop(conn);
        let base = format!("{}/auth/email-change", self.mailer.base_url);
        let old = emails::email_change_old(
            &Recipient {
                email: &m.old_email,
                name: &m.full_name,
            },
            &m.new_email,
            &format!("{base}?token={}", m.old_token),
            &format!("{base}?token={}&action=cancel", m.old_token),
        );
        let new = emails::email_change_new(
            &Recipient {
                email: &m.new_email,
                name: &m.full_name,
            },
            &m.old_email,
            &format!("{base}?token={}", m.new_token),
        );
        self.mailer.sender.send_email(&old).await?;
        self.mailer.sender.send_email(&new).await?;
        tracing::info!("email change confirmations sent");
        Ok(())
    }
}

struct SendRefundApprovalNeeded {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendRefundApprovalNeeded {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let id: Uuid = event
            .payload
            .get("refund_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.refund_id missing")?;
        // Already approved or rejected: nothing to ask for.
        let Some(d) = kivanta_payments::refunds::approval_email(&self.mailer.pool, id).await?
        else {
            return Ok(());
        };
        let section = if d.organization_kind == "business" {
            "business"
        } else {
            "developer"
        };
        let link = format!("{}/dashboard/{section}/transactions", self.mailer.base_url);
        let payee = match &d.project_name {
            Some(project) => format!("{project} ({})", d.organization_name),
            None => d.organization_name.clone(),
        };
        let amount = ugx(d.amount_minor);
        let content = emails::RefundApproval {
            payee: &payee,
            amount: &amount,
            payer: &d.payer,
            description: &d.payment_description,
            requested_by: d.requested_by_name.as_deref(),
            reason: d.reason.as_deref(),
            test: d.environment == kivanta_projects::Environment::Sandbox,
        };
        for (email, name) in &d.recipients {
            let message =
                emails::refund_approval_needed(&Recipient { email, name }, &content, &link);
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::info!(
            recipients = d.recipients.len(),
            "refund approval request emailed"
        );
        Ok(())
    }
}

struct SendMfaRequired {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendMfaRequired {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        let id: Uuid = event
            .payload
            .get("organization_id")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse().ok())
            .context("payload.organization_id missing")?;
        // Turned off again before the email went: nothing to say.
        let Some(d) =
            kivanta_organizations::security::mfa_required_email(&self.mailer.pool, id).await?
        else {
            return Ok(());
        };
        let section = if d.organization_kind == "business" {
            "business"
        } else {
            "developer"
        };
        let link = format!("{}/dashboard/{section}", self.mailer.base_url);
        let content = emails::MfaRequired {
            organization: &d.organization_name,
            required_by: &d.required_by_name,
        };
        for (email, name) in &d.recipients {
            let message = emails::mfa_required(&Recipient { email, name }, &content, &link);
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::info!(
            recipients = d.recipients.len(),
            "two-factor requirement emailed"
        );
        Ok(())
    }
}

struct SendWorkAssigned {
    mailer: Arc<Mailer>,
}

#[async_trait]
impl Handler for SendWorkAssigned {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        use kivanta_payments::casework::{WorkTarget, assignment_email};
        let target: WorkTarget = serde_json::from_value(
            event
                .payload
                .get("target_type")
                .cloned()
                .context("payload.target_type missing")?,
        )
        .context("payload.target_type unknown")?;
        let uuid = |key: &str| -> anyhow::Result<Uuid> {
            event
                .payload
                .get(key)
                .and_then(|v| v.as_str())
                .and_then(|v| v.parse().ok())
                .with_context(|| format!("payload.{key} missing"))
        };
        let (id, assigned_to) = (uuid("target_id")?, uuid("assigned_to")?);
        // Reassigned, unassigned or finished since: nothing to say.
        let Some(e) = assignment_email(&self.mailer.pool, target, id, assigned_to).await? else {
            return Ok(());
        };
        let link = format!("{}{}", self.mailer.base_url, e.path);
        let message = emails::work_assigned(
            &Recipient {
                email: &e.email,
                name: &e.full_name,
            },
            &emails::WorkAssigned {
                title: &e.title,
                assigned_by: &e.assigned_by_name,
            },
            &link,
        );
        self.mailer.sender.send_email(&message).await?;
        tracing::info!(target_type = %target.as_str(), "work assignment emailed");
        Ok(())
    }
}

struct SendStaffAlert {
    mailer: Arc<Mailer>,
    providers: Arc<kivanta_payments::provider_credentials::ProviderRegistry>,
}

#[async_trait]
impl Handler for SendStaffAlert {
    async fn handle(&self, event: &ClaimedEvent) -> anyhow::Result<()> {
        use kivanta_payments::alerts::{Alert, recipients};
        let alert: Alert =
            serde_json::from_value(event.payload.clone()).context("payload is not an alert")?;
        let staff = recipients(&self.mailer.pool).await?;
        if staff.is_empty() {
            tracing::error!(kind = %alert.kind, title = %alert.title, "staff alert with no active super admin to email");
            return Ok(());
        }
        let link = format!("{}{}", self.mailer.base_url, alert.path);
        let content = emails::StaffAlert {
            title: &alert.title,
            detail: &alert.detail,
            test: alert.environment == kivanta_projects::Environment::Sandbox,
        };
        for s in &staff {
            let message = emails::staff_alert(
                &Recipient {
                    email: &s.email,
                    name: &s.full_name,
                },
                &content,
                &link,
            );
            self.mailer.sender.send_email(&message).await?;
        }
        tracing::warn!(kind = %alert.kind, recipients = staff.len(), "staff alert emailed");
        // Live alerts also go by SMS, through Kivanta's live Africa's Talking
        // account (not any organisation's credits). Test-mode alerts and contact
        // form messages are email only.
        if alert.environment == kivanta_projects::Environment::Live
            && alert.kind != kivanta_payments::contact::ALERT_KIND
        {
            let phones: Vec<&str> = staff
                .iter()
                .filter_map(|s| s.alert_phone.as_deref())
                .collect();
            if !phones.is_empty() {
                let snapshot = self.providers.snapshot();
                match snapshot.sms_live.as_ref() {
                    None => tracing::error!(
                        kind = %alert.kind,
                        "live staff alert not sent by SMS: Africa's Talking live is not set up"
                    ),
                    Some(sms) => {
                        let body = emails::staff_alert_sms(&alert.title, &link);
                        for to in phones {
                            // Emails already went: a failed SMS is logged, not retried,
                            // so a retry never emails everyone twice.
                            if let Err(err) = sms
                                .send_sms(&kivanta_notifications::SmsMessage {
                                    to: to.to_owned(),
                                    body: body.clone(),
                                })
                                .await
                            {
                                tracing::error!(kind = %alert.kind, error = %err, "staff alert SMS failed");
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod billing_tests {
    #[test]
    fn formats_ugx() {
        assert_eq!(super::ugx(30_000), "UGX 30,000");
        assert_eq!(super::ugx(1_000_000), "UGX 1,000,000");
        assert_eq!(super::ugx(500), "UGX 500");
    }
}
