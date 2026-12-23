//! Transactional email content. Plain text is the source of truth; the HTML
//! version is a light wrapper using the design system's colours (hex values are
//! needed because email clients don't support CSS variables).

use kivanta_notifications::EmailMessage;

pub struct Recipient<'a> {
    pub email: &'a str,
    pub name: &'a str,
}

pub fn email_verification(to: &Recipient<'_>, link: &str) -> EmailMessage {
    let first = first_name(to.name);
    let text = format!(
        "Hi {first},\n\nConfirm your email address to finish setting up your Kivanta account:\n\n{link}\n\n\
         The link works for 24 hours. If you didn't create a Kivanta account, you can ignore this email.\n"
    );
    EmailMessage {
        to: to.email.to_owned(),
        subject: "Confirm your email for Kivanta".into(),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            "Confirm your email address to finish setting up your Kivanta account.",
            "Confirm email",
            link,
            "The link works for 24 hours. If you didn't create a Kivanta account, you can ignore this email.",
        )),
        text_body: text,
    }
}

pub fn password_reset(to: &Recipient<'_>, link: &str) -> EmailMessage {
    let first = first_name(to.name);
    let text = format!(
        "Hi {first},\n\nUse this link to choose a new password for Kivanta:\n\n{link}\n\n\
         The link works for 1 hour and can be used once. If you didn't ask to reset your password, \
         ignore this email and your password won't change.\n"
    );
    EmailMessage {
        to: to.email.to_owned(),
        subject: "Reset your Kivanta password".into(),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            "Use the button below to choose a new password for Kivanta.",
            "Choose a new password",
            link,
            "The link works for 1 hour and can be used once. If you didn't ask to reset your password, ignore this email and your password won't change.",
        )),
        text_body: text,
    }
}

pub struct InvitationDetails<'a> {
    pub inviter: &'a str,
    pub organization: &'a str,
    pub role: &'a str,
    /// Human-readable expiry date, e.g. "24 Dec 2026".
    pub expires_on: &'a str,
}

pub fn invitation(to: &str, details: &InvitationDetails<'_>, link: &str) -> EmailMessage {
    let InvitationDetails {
        inviter,
        organization,
        role,
        expires_on,
    } = details;
    let text = format!(
        "{inviter} invited you to join {organization} on Kivanta as {role}.\n\nAccept the invitation:\n\n{link}\n\n\
         The invitation works until {expires_on}. If you weren't expecting it, you can ignore this email.\n"
    );
    EmailMessage {
        to: to.to_owned(),
        subject: format!("{inviter} invited you to join {organization} on Kivanta"),
        html_body: Some(layout(
            "Hi,",
            &format!(
                "{} invited you to join <strong>{}</strong> on Kivanta as {}.",
                escape(inviter),
                escape(organization),
                escape(role)
            ),
            "Accept invitation",
            link,
            &format!(
                "The invitation works until {}. If you weren't expecting it, you can ignore this email.",
                escape(expires_on)
            ),
        )),
        text_body: text,
    }
}

/// An invitation to Kivanta staff (Control).
pub fn staff_invitation(
    to: &str,
    inviter: &str,
    role: &str,
    expires_on: &str,
    link: &str,
) -> EmailMessage {
    let text = format!(
        "{inviter} invited you to join the Kivanta team as {role}, with access to Kivanta Control.\n\n\
         Set up your account:\n\n{link}\n\n\
         You'll choose a password and set up two-factor sign-in with an authenticator app on your phone. \
         The link works once, until {expires_on}. If you weren't expecting it, you can ignore this email.\n"
    );
    EmailMessage {
        to: to.to_owned(),
        subject: format!("{inviter} invited you to the Kivanta team"),
        html_body: Some(layout(
            "Hi,",
            &format!(
                "{} invited you to join the Kivanta team as {}, with access to Kivanta Control. You'll choose a password and set up two-factor sign-in with an authenticator app on your phone.",
                escape(inviter),
                escape(role)
            ),
            "Set up your account",
            link,
            &format!(
                "The link works once, until {}. If you weren't expecting it, you can ignore this email.",
                escape(expires_on)
            ),
        )),
        text_body: text,
    }
}

pub struct VerificationOutcome<'a> {
    pub organization: &'a str,
    pub approved: bool,
    pub reason: Option<&'a str>,
}

pub fn verification_decided(
    to: &Recipient<'_>,
    outcome: &VerificationOutcome<'_>,
    link: &str,
) -> EmailMessage {
    let first = first_name(to.name);
    let org = outcome.organization;
    if outcome.approved {
        return EmailMessage {
            to: to.email.to_owned(),
            subject: format!("{org} is verified on Kivanta"),
            text_body: format!(
                "Hi {first},\n\n{org} has been verified. You can now request live access.\n\n{link}\n"
            ),
            html_body: Some(layout(
                &format!("Hi {},", escape(first)),
                &format!(
                    "<strong>{}</strong> has been verified. You can now request live access.",
                    escape(org)
                ),
                "Open your dashboard",
                link,
                "Thank you for completing verification.",
            )),
        };
    }
    let reason = outcome.reason.unwrap_or("No reason was given.");
    EmailMessage {
        to: to.email.to_owned(),
        subject: format!("We couldn't verify {org} yet"),
        text_body: format!(
            "Hi {first},\n\nWe couldn't verify {org} yet. Our reviewer said:\n\n{reason}\n\n\
             Update your documents and submit again:\n\n{link}\n"
        ),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &format!(
                "We couldn't verify <strong>{}</strong> yet. Our reviewer said:</p><p style=\"margin:0 0 24px;padding:12px 16px;background:#F4F6F5;border-radius:6px;font-size:14px;line-height:20px\">{}",
                escape(org),
                escape(reason)
            ),
            "Update documents",
            link,
            "Reply to this email if anything is unclear.",
        )),
    }
}

pub struct BillingReminder<'a> {
    pub kind: kivanta_payments::overdue::ReminderKind,
    pub organization: &'a str,
    /// e.g. "KV-000123".
    pub invoice: &'a str,
    /// e.g. "UGX 30,000".
    pub amount: &'a str,
    /// e.g. "8 Jan 2027".
    pub due: &'a str,
    pub plan: &'a str,
    /// The plan in force now (for upgrade emails).
    pub current_plan: &'a str,
    pub hold_after_days: i64,
}

pub fn billing_reminder(to: &Recipient<'_>, r: &BillingReminder<'_>, link: &str) -> EmailMessage {
    use kivanta_payments::overdue::ReminderKind;
    let first = first_name(to.name);
    let (org, invoice, amount, due, plan, days) = (
        r.organization,
        r.invoice,
        r.amount,
        r.due,
        r.plan,
        r.hold_after_days,
    );
    let (subject, body, footer) = match r.kind {
        ReminderKind::Issued => (
            format!("Kivanta invoice {invoice} for {org}"),
            format!(
                "Your {plan} plan invoice {invoice} for {amount} is ready. It is due on {due}."
            ),
            "Pay with MTN Mobile Money or Airtel Money from the Billing page.".to_owned(),
        ),
        ReminderKind::DueSoon => (
            format!("Invoice {invoice} is due on {due}"),
            format!("Invoice {invoice} for {org} ({amount}) is due on {due}."),
            "If you've already paid, you can ignore this email.".to_owned(),
        ),
        ReminderKind::Overdue => (
            format!("Invoice {invoice} is overdue"),
            format!("Invoice {invoice} for {org} ({amount}) was due on {due} and is still unpaid."),
            format!(
                "Live payments are paused if it is still unpaid {days} days after the due date."
            ),
        ),
        ReminderKind::FinalNotice => (
            format!("Final notice: invoice {invoice} is overdue"),
            format!(
                "Invoice {invoice} for {org} ({amount}) was due on {due}. If it stays unpaid, live payments for {org} will be paused {days} days after the due date."
            ),
            "Test mode keeps working. Paying the invoice prevents the pause.".to_owned(),
        ),
        ReminderKind::UpgradeReminder => (
            format!("Your upgrade to {plan} is waiting for payment"),
            format!(
                "You chose {plan} for {org}, but it starts only once the upgrade is paid ({amount}). Pay by {due} or the upgrade lapses and you stay on {}.",
                r.current_plan
            ),
            "Pay with MTN Mobile Money or Airtel Money. If you changed your mind, you can cancel the upgrade on the Billing page.".to_owned(),
        ),
        ReminderKind::UpgradeLapsed => (
            format!("Your upgrade to {plan} wasn't completed"),
            format!(
                "The upgrade to {plan} for {org} wasn't paid by {due}, so it has lapsed. You're still on {} and nothing has changed.",
                r.current_plan
            ),
            "You can choose the plan again any time from the Billing page.".to_owned(),
        ),
        ReminderKind::Hold => (
            format!("Live payments for {org} are paused"),
            format!(
                "Invoice {invoice} ({amount}) is more than {days} days overdue, so new live payments for {org} are paused."
            ),
            "Pay the invoice and live payments resume straight away. Test mode keeps working."
                .to_owned(),
        ),
    };
    EmailMessage {
        to: to.email.to_owned(),
        subject,
        text_body: format!(
            "Hi {first},\n\n{body}\n\n{}\n\n{link}\n\n{footer}\n",
            if r.kind == ReminderKind::UpgradeLapsed {
                "Open Billing:"
            } else {
                "Pay it here:"
            }
        ),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Open Billing",
            link,
            &escape(&footer),
        )),
    }
}

pub struct PayoutNumberChange<'a> {
    /// `requested`, `cancelled` or `activated`.
    pub event: &'a str,
    /// The business, or "Project (Organisation)".
    pub payee: &'a str,
    /// Masked number.
    pub number: &'a str,
    pub account_name: &'a str,
    /// Set when a requested change waits, e.g. "20 Dec 2026, 14:00 EAT".
    pub takes_effect: Option<&'a str>,
    /// Who acted and from where, e.g. "Ann Owner from Chrome on Android
    /// (IP address 102.85.1.7)". `None` for the change taking effect.
    pub by: Option<&'a str>,
}

pub fn payout_number_changed(
    to: &Recipient<'_>,
    c: &PayoutNumberChange<'_>,
    link: &str,
) -> EmailMessage {
    let first = first_name(to.name);
    let by = c.by.map(|b| format!(" by {b}")).unwrap_or_default();
    let (subject, body, footer) = match (c.event, c.takes_effect) {
        ("cancelled", _) => (
            format!("Payout number change cancelled for {}", c.payee),
            format!(
                "The change of payout number for {} to {} (registered to {}) was cancelled{by}. Payouts keep going to the current number.",
                c.payee, c.number, c.account_name
            ),
            "If you didn't expect this, check the payout number on the Balance page.",
        ),
        ("activated", _) => (
            format!("New payout number in effect for {}", c.payee),
            format!(
                "Payouts for {} now go to {} (registered to {}). The waiting period for the change has ended.",
                c.payee, c.number, c.account_name
            ),
            "If this number isn't yours, pause payouts by contacting Kivanta support straight away and change your password.",
        ),
        (_, Some(when)) => (
            format!("Payout number for {} is changing", c.payee),
            format!(
                "The payout number for {} is being changed to {} (registered to {}){by}. It takes effect on {when}; until then payouts keep going to the current number.",
                c.payee, c.number, c.account_name
            ),
            "If you didn't make this change, cancel it from the Balance page and change your password.",
        ),
        (_, None) => (
            format!("Payout number set for {}", c.payee),
            format!(
                "Payouts for {} will go to {} (registered to {}). It was set{by}.",
                c.payee, c.number, c.account_name
            ),
            "If you didn't set this number, contact Kivanta support and change your password.",
        ),
    };
    EmailMessage {
        to: to.email.to_owned(),
        subject,
        text_body: format!("Hi {first},\n\n{body}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Review payout number",
            link,
            footer,
        )),
    }
}

pub struct ApiKeyCreated<'a> {
    pub key_name: &'a str,
    /// Non-secret start of the key, e.g. `kv_live_AbCdEfGh`.
    pub key_prefix: &'a str,
    pub live: bool,
    /// "Project (Organisation)".
    pub project: &'a str,
    /// Who created it and from where, e.g. "Ann Owner from Chrome on Android
    /// (IP address 102.85.1.7)".
    pub by: &'a str,
    /// Kampala time.
    pub when: &'a str,
}

/// To everyone who can manage API keys: a key was created.
pub fn api_key_created(to: &Recipient<'_>, k: &ApiKeyCreated<'_>, link: &str) -> EmailMessage {
    let first = first_name(to.name);
    let mode = if k.live { "live" } else { "sandbox" };
    let body = format!(
        "A new {mode} API key, \"{}\" ({}…), was created for {} by {} on {}.{}",
        k.key_name,
        k.key_prefix,
        k.project,
        k.by,
        k.when,
        if k.live {
            " Live keys can take real payments and send payouts."
        } else {
            ""
        }
    );
    let footer = "If nobody on your team created this key, revoke it from the API keys page straight away and change your password.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: format!("New {mode} API key for {}", k.project),
        text_body: format!("Hi {first},\n\n{body}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Review API keys",
            link,
            footer,
        )),
    }
}

/// A data export is ready to download.
pub fn export_ready(
    to: &Recipient<'_>,
    organization: Option<&str>,
    until: &str,
    link: &str,
) -> EmailMessage {
    let first = first_name(to.name);
    let (subject, what) = match organization {
        Some(name) => (
            format!("{name}'s data export is ready"),
            format!("The data export you asked for {name} is ready"),
        ),
        None => (
            "Your Kivanta data export is ready".to_owned(),
            "The export of your personal Kivanta data is ready".to_owned(),
        ),
    };
    let body = format!(
        "{what}. Download it from Kivanta (you'll need to be signed in) until {until}; after that it's deleted."
    );
    let footer = "If you didn't ask for this, change your password and contact Kivanta support.";
    EmailMessage {
        to: to.email.to_owned(),
        subject,
        text_body: format!("Hi {first},\n\n{body}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Download your export",
            link,
            footer,
        )),
    }
}

/// To the old address: the account was closed.
pub fn account_closed(to: &Recipient<'_>, support: &str) -> EmailMessage {
    let first = first_name(to.name);
    let body = "Your Kivanta account has been closed. You've been signed out everywhere, and your name, email address and phone number have been removed. Records of payments you took part in are kept, as the law requires, without your details. You can sign up again with this email at any time.";
    let footer = "If you didn't close your account, contact Kivanta support straight away.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: "Your Kivanta account is closed".into(),
        text_body: format!("Hi {first},\n\n{body}\n\n{support}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(body),
            "Contact support",
            support,
            footer,
        )),
    }
}

pub struct PayoutFinished<'a> {
    pub payee: &'a str,
    pub paid: bool,
    pub test: bool,
    pub number: &'a str,
    pub account_name: &'a str,
    pub amount: &'a str,
    pub fee: &'a str,
    pub sent: &'a str,
    pub reference: Option<&'a str>,
    /// "MTN" or "Airtel".
    pub network: &'a str,
}

pub fn payout_finished(to: &Recipient<'_>, c: &PayoutFinished<'_>, link: &str) -> EmailMessage {
    let first = first_name(to.name);
    let test = if c.test { " (test)" } else { "" };
    let (subject, body) = if c.paid {
        (
            format!("{} paid out to {}{test}", c.sent, c.number),
            format!(
                "{} has been sent to {} (registered to {}) for {}. {} was taken from the balance, including {}'s fee of {}.{}",
                c.sent,
                c.number,
                c.account_name,
                c.payee,
                c.amount,
                c.network,
                c.fee,
                c.reference
                    .map(|r| format!(" {} transaction: {r}.", c.network))
                    .unwrap_or_default()
            ),
        )
    } else {
        (
            format!("Payout to {} did not go through{test}", c.number),
            format!(
                "{} did not complete the payout of {} to {} (registered to {}) for {}. The {} is back in the available balance; check the payout number, then ask for a payout again.",
                c.network, c.sent, c.number, c.account_name, c.payee, c.amount
            ),
        )
    };
    let footer = "You get this email because you own this Kivanta account.";
    EmailMessage {
        to: to.email.to_owned(),
        subject,
        text_body: format!("Hi {first},\n\n{body}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "View balance",
            link,
            footer,
        )),
    }
}

/// A readable device from a browser's user agent, e.g. "Chrome on Android".
pub fn device_label(user_agent: Option<&str>) -> String {
    let Some(ua) = user_agent else {
        return "an unknown device".into();
    };
    let browser = if ua.contains("Edg/") {
        Some("Edge")
    } else if ua.contains("OPR/") {
        Some("Opera")
    } else if ua.contains("Chrome/") {
        Some("Chrome")
    } else if ua.contains("Firefox/") {
        Some("Firefox")
    } else if ua.contains("Safari/") {
        Some("Safari")
    } else {
        None
    };
    let os = if ua.contains("Android") {
        Some("Android")
    } else if ua.contains("iPhone") || ua.contains("iPad") {
        Some("iOS")
    } else if ua.contains("Windows") {
        Some("Windows")
    } else if ua.contains("Mac OS X") {
        Some("macOS")
    } else if ua.contains("Linux") {
        Some("Linux")
    } else {
        None
    };
    match (browser, os) {
        (Some(b), Some(o)) => format!("{b} on {o}"),
        (Some(x), None) | (None, Some(x)) => x.to_owned(),
        (None, None) => "an unknown device".into(),
    }
}

pub struct SecurityAlert<'a> {
    /// `new_sign_in`, `password_changed`, `password_reset` or `mfa_disabled`.
    pub kind: &'a str,
    /// Kampala time, e.g. "23 Dec 2026, 22:41 EAT".
    pub when: &'a str,
    pub device: &'a str,
    pub ip_address: Option<&'a str>,
}

/// "New sign-in" and "password changed" emails. `account` is the Account
/// page (sessions, password); `reset` starts a password reset.
pub fn security_alert(
    to: &Recipient<'_>,
    a: &SecurityAlert<'_>,
    account: &str,
    reset: &str,
) -> EmailMessage {
    let first = first_name(to.name);
    let place = match a.ip_address {
        Some(ip) => format!("{} (IP address {ip})", a.device),
        None => a.device.to_owned(),
    };
    let (subject, body, action, link, wasnt_me) = match a.kind {
        "mfa_disabled" => (
            "Two-factor sign-in was turned off".to_owned(),
            format!(
                "Two-factor sign-in was turned off for your Kivanta account from {place} on {}. Signing in now needs only your password.",
                a.when
            ),
            "Turn it back on",
            account,
            format!(
                "If you didn't do this, someone may know your password: reset it straight away ({reset}), turn two-factor sign-in back on from your Account page, and contact Kivanta support."
            ),
        ),
        "new_sign_in" => (
            "New sign-in to your Kivanta account".to_owned(),
            format!(
                "Your Kivanta account was signed in to from {place} on {}.",
                a.when
            ),
            "Review your sessions",
            account,
            format!(
                "If this was you, you don't need to do anything. If it wasn't, change your password now and sign that session out from your Account page: {account}"
            ),
        ),
        _ => (
            "Your Kivanta password was changed".to_owned(),
            format!(
                "The password for your Kivanta account was {} from {place} on {}. Your other sessions were signed out.",
                if a.kind == "password_reset" {
                    "reset with an email link"
                } else {
                    "changed"
                },
                a.when
            ),
            "Open your account",
            account,
            format!(
                "If you didn't do this, reset your password straight away ({reset}) and contact Kivanta support."
            ),
        ),
    };
    let footer = "We send this email for your account's security; you can't turn it off.";
    EmailMessage {
        to: to.email.to_owned(),
        subject,
        text_body: format!("Hi {first},\n\n{body}\n\n{wasnt_me}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &format!("{}<br><br>{}", escape(&body), escape(&wasnt_me)),
            action,
            link,
            footer,
        )),
    }
}

/// To the current address: confirm or cancel a change of sign-in email.
pub fn email_change_old(
    to: &Recipient<'_>,
    new_email: &str,
    confirm: &str,
    cancel: &str,
) -> EmailMessage {
    let first = first_name(to.name);
    let body = format!(
        "Someone signed in to your Kivanta account asked to change its sign-in email from this address to {new_email}. It changes only once this address and the new one both confirm, within 24 hours."
    );
    let footer = "If this wasn't you, cancel the change and then change your password.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: "Confirm changing your Kivanta sign-in email".into(),
        text_body: format!(
            "Hi {first},\n\n{body}\n\nConfirm the change:\n{confirm}\n\nThis wasn't me, cancel it:\n{cancel}\n\n{footer}\n"
        ),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &format!(
                "{}<br><br>Wasn't you? <a href=\"{}\">Cancel the change</a>.",
                escape(&body),
                escape(cancel)
            ),
            "Confirm the change",
            confirm,
            footer,
        )),
    }
}

/// To the new address: confirm it can receive Kivanta email.
pub fn email_change_new(to: &Recipient<'_>, old_email: &str, confirm: &str) -> EmailMessage {
    let first = first_name(to.name);
    let body = format!(
        "Confirm this address to make it the sign-in email for your Kivanta account (instead of {old_email}). Your current address must confirm too, within 24 hours."
    );
    let footer = "If you didn't ask for this, ignore this email; nothing changes.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: "Confirm your new Kivanta sign-in email".into(),
        text_body: format!("Hi {first},\n\n{body}\n\n{confirm}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Confirm this address",
            confirm,
            footer,
        )),
    }
}

pub struct RefundApproval<'a> {
    /// The business, or "Project (Organisation)".
    pub payee: &'a str,
    pub amount: &'a str,
    pub payer: &'a str,
    pub description: &'a str,
    /// `None` when asked with an API key.
    pub requested_by: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub test: bool,
}

pub fn refund_approval_needed(
    to: &Recipient<'_>,
    c: &RefundApproval<'_>,
    link: &str,
) -> EmailMessage {
    let first = first_name(to.name);
    let test = if c.test { " (test)" } else { "" };
    let who = match c.requested_by {
        Some(name) => format!("{name} asked"),
        None => "An API key asked".to_owned(),
    };
    let reason = c
        .reason
        .map(|r| format!(" Reason given: {r}."))
        .unwrap_or_default();
    let body = format!(
        "{who} to refund {} to {} for \"{}\" ({}).{reason} Large refunds need a second owner or admin, so the money is set aside and nothing is sent until you approve or reject it on Transactions.",
        c.amount, c.payer, c.description, c.payee
    );
    let footer = "You get this email because you can approve refunds for this Kivanta account.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: format!("Refund of {} waiting for your approval{test}", c.amount),
        text_body: format!("Hi {first},\n\n{body}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Review refund",
            link,
            footer,
        )),
    }
}

pub struct MfaRequired<'a> {
    pub organization: &'a str,
    pub required_by: &'a str,
}

pub fn mfa_required(to: &Recipient<'_>, m: &MfaRequired<'_>, link: &str) -> EmailMessage {
    let first = first_name(to.name);
    let body = format!(
        "{} now requires two-factor sign-in for everyone in {}. The next time you open its dashboard you'll be asked to set it up with an authenticator app (about two minutes). Until then you can't use {}; API keys keep working.",
        m.required_by, m.organization, m.organization
    );
    let footer = "You get this email because you are a member of this Kivanta account.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: format!("{} now requires two-factor sign-in", m.organization),
        text_body: format!("Hi {first},\n\n{body}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Set up two-factor",
            link,
            footer,
        )),
    }
}

pub struct WorkAssigned<'a> {
    pub title: &'a str,
    pub assigned_by: &'a str,
}

pub fn work_assigned(to: &Recipient<'_>, w: &WorkAssigned<'_>, link: &str) -> EmailMessage {
    let first = first_name(to.name);
    let body = format!(
        "{} assigned this to you in Control: {}. It is on your list under My work until it is finished.",
        w.assigned_by, w.title
    );
    let footer = "You get this email because you are Kivanta staff.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: format!("Assigned to you: {}", w.title),
        text_body: format!("Hi {first},\n\n{body}\n\n{link}\n\n{footer}\n"),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(&body),
            "Open in Control",
            link,
            footer,
        )),
    }
}

pub struct StaffAlert<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    pub test: bool,
}

pub fn staff_alert(to: &Recipient<'_>, a: &StaffAlert<'_>, link: &str) -> EmailMessage {
    let first = first_name(to.name);
    let test = if a.test { " (test)" } else { "" };
    let footer = "You get this email because you are a Kivanta super admin.";
    EmailMessage {
        to: to.email.to_owned(),
        subject: format!("Action needed: {}{test}", a.title),
        text_body: format!("Hi {first},\n\n{}\n\n{link}\n\n{footer}\n", a.detail),
        html_body: Some(layout(
            &format!("Hi {},", escape(first)),
            &escape(a.detail),
            "Open Control",
            link,
            footer,
        )),
    }
}

/// Short SMS version of a staff alert (one or two segments).
pub fn staff_alert_sms(title: &str, link: &str) -> String {
    format!("Kivanta: {title}. Open Control: {link}")
}

fn first_name(full: &str) -> &str {
    full.split_whitespace().next().unwrap_or("there")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn layout(greeting: &str, intro: &str, button: &str, link: &str, footnote: &str) -> String {
    let link = escape(link);
    format!(
        r#"<!doctype html><html><body style="margin:0;background:#F4F6F5;font-family:'Plus Jakarta Sans',Arial,sans-serif;color:#1B1F1E">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0"><tr><td align="center" style="padding:32px 16px">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:480px;background:#FFFFFF;border:1px solid #E3E7E5;border-radius:10px">
<tr><td style="padding:28px">
<p style="margin:0 0 20px;font-size:16px;font-weight:600">Kivanta</p>
<p style="margin:0 0 8px;font-size:16px;line-height:26px">{greeting}</p>
<p style="margin:0 0 24px;font-size:16px;line-height:26px">{intro}</p>
<p style="margin:0 0 24px"><a href="{link}" style="display:inline-block;background:#0F5F57;color:#FFFFFF;text-decoration:none;font-weight:500;font-size:14px;padding:10px 18px;border-radius:6px">{button}</a></p>
<p style="margin:0 0 8px;font-size:12px;line-height:16px;color:#5B6461">If the button doesn't work, paste this link into your browser:</p>
<p style="margin:0 0 24px;font-size:12px;line-height:16px;word-break:break-all"><a href="{link}" style="color:#0F5F57">{link}</a></p>
<p style="margin:0;font-size:12px;line-height:16px;color:#5B6461">{footnote}</p>
</td></tr></table></td></tr></table></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_email_contains_link_and_escapes_names() {
        let msg = email_verification(
            &Recipient {
                email: "a@example.com",
                name: "<b>Ann</b> Okello",
            },
            "https://app.example/auth/verify-email?token=abc",
        );
        assert_eq!(msg.subject, "Confirm your email for Kivanta");
        assert!(
            msg.text_body
                .contains("https://app.example/auth/verify-email?token=abc")
        );
        let html = msg.html_body.expect("html");
        assert!(html.contains("&lt;b&gt;Ann&lt;/b&gt;"));
        assert!(!html.contains("<b>Ann"));
    }

    #[test]
    fn invitation_email_escapes_organization_and_inviter() {
        let details = InvitationDetails {
            inviter: "Grace",
            organization: "Mama <Nalongo>",
            role: "Finance",
            expires_on: "24 Dec 2026",
        };
        let msg = invitation(
            "a@example.com",
            &details,
            "https://x/invitations/accept?token=t",
        );
        assert_eq!(
            msg.subject,
            "Grace invited you to join Mama <Nalongo> on Kivanta"
        );
        assert!(msg.text_body.contains("as Finance"));
        assert!(msg.text_body.contains("24 Dec 2026"));
        assert!(
            msg.html_body
                .expect("html")
                .contains("Mama &lt;Nalongo&gt;")
        );
    }

    #[test]
    fn rejection_email_includes_escaped_reason() {
        let outcome = VerificationOutcome {
            organization: "Shop",
            approved: false,
            reason: Some("TIN <expired>"),
        };
        let msg = verification_decided(
            &Recipient {
                email: "a@example.com",
                name: "Ann",
            },
            &outcome,
            "https://x/v",
        );
        assert_eq!(msg.subject, "We couldn't verify Shop yet");
        assert!(msg.text_body.contains("TIN <expired>"));
        assert!(msg.html_body.expect("html").contains("TIN &lt;expired&gt;"));
    }

    #[test]
    fn security_alerts_name_the_device_and_what_to_do() {
        let to = Recipient {
            email: "ann@example.com",
            name: "Ann Owner",
        };
        let ua =
            "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 Chrome/131.0 Mobile Safari/537.36";
        assert_eq!(device_label(Some(ua)), "Chrome on Android");
        assert_eq!(device_label(None), "an unknown device");
        let alert = SecurityAlert {
            kind: "new_sign_in",
            when: "23 Dec 2026, 22:41 EAT",
            device: "Chrome on Android",
            ip_address: Some("102.85.1.7"),
        };
        let msg = security_alert(&to, &alert, "https://x/account", "https://x/reset");
        assert_eq!(msg.subject, "New sign-in to your Kivanta account");
        assert!(
            msg.text_body
                .contains("Chrome on Android (IP address 102.85.1.7)")
        );
        assert!(msg.text_body.contains("23 Dec 2026, 22:41 EAT"));
        let reset = SecurityAlert {
            kind: "password_reset",
            ..alert
        };
        let msg = security_alert(&to, &reset, "https://x/account", "https://x/reset");
        assert_eq!(msg.subject, "Your Kivanta password was changed");
        assert!(msg.text_body.contains("reset with an email link"));
        assert!(msg.text_body.contains("https://x/reset"));
        let off = SecurityAlert {
            kind: "mfa_disabled",
            ..alert
        };
        let msg = security_alert(&to, &off, "https://x/account", "https://x/reset");
        assert_eq!(msg.subject, "Two-factor sign-in was turned off");
        assert!(
            msg.text_body
                .contains("Chrome on Android (IP address 102.85.1.7)")
        );
        assert!(msg.text_body.contains("https://x/reset"));
    }

    #[test]
    fn payout_number_emails_say_what_happened_and_who() {
        let to = Recipient {
            email: "ann@example.com",
            name: "Ann Owner",
        };
        let mut c = PayoutNumberChange {
            event: "requested",
            payee: "Acme",
            number: "256*******456",
            account_name: "ACME LTD",
            takes_effect: Some("26 Dec 2026, 10:00 EAT"),
            by: Some("Bob Admin from Chrome on Android (IP address 102.85.1.7)"),
        };
        let msg = payout_number_changed(&to, &c, "https://x/balance");
        assert_eq!(msg.subject, "Payout number for Acme is changing");
        assert!(
            msg.text_body
                .contains("by Bob Admin from Chrome on Android")
        );
        assert!(msg.text_body.contains("26 Dec 2026, 10:00 EAT"));
        c.event = "cancelled";
        let msg = payout_number_changed(&to, &c, "https://x/balance");
        assert_eq!(msg.subject, "Payout number change cancelled for Acme");
        assert!(msg.text_body.contains("cancelled by Bob Admin"));
        c.event = "activated";
        c.by = None;
        let msg = payout_number_changed(&to, &c, "https://x/balance");
        assert_eq!(msg.subject, "New payout number in effect for Acme");
        assert!(msg.text_body.contains("now go to 256*******456"));
    }

    #[test]
    fn api_key_emails_name_the_key_and_who_made_it() {
        let to = Recipient {
            email: "ann@example.com",
            name: "Ann Owner",
        };
        let k = ApiKeyCreated {
            key_name: "Checkout server",
            key_prefix: "kv_live_AbCdEfGh",
            live: true,
            project: "Shop app (Acme)",
            by: "Bob Dev from Chrome on Linux (IP address 102.85.1.7)",
            when: "24 Dec 2026, 10:00 EAT",
        };
        let msg = api_key_created(&to, &k, "https://x/keys");
        assert_eq!(msg.subject, "New live API key for Shop app (Acme)");
        assert!(msg.text_body.contains("kv_live_AbCdEfGh"));
        assert!(msg.text_body.contains("by Bob Dev from Chrome on Linux"));
        assert!(msg.text_body.contains("real payments"));
        assert!(msg.text_body.contains("https://x/keys"));
    }

    #[test]
    fn export_and_closure_emails() {
        let to = Recipient {
            email: "ann@example.com",
            name: "Ann Owner",
        };
        let msg = export_ready(&to, Some("Acme"), "31 Dec 2026", "https://x/settings");
        assert_eq!(msg.subject, "Acme's data export is ready");
        assert!(msg.text_body.contains("until 31 Dec 2026"));
        let msg = export_ready(&to, None, "31 Dec 2026", "https://x/account");
        assert_eq!(msg.subject, "Your Kivanta data export is ready");
        let msg = account_closed(&to, "https://x/contact");
        assert_eq!(msg.to, "ann@example.com");
        assert!(msg.text_body.contains("sign up again"));
    }

    #[test]
    fn email_change_emails_go_to_each_address() {
        let to = Recipient {
            email: "old@example.com",
            name: "Ann Owner",
        };
        let old = email_change_old(
            &to,
            "new@example.com",
            "https://x/c?token=a",
            "https://x/c?token=a&action=cancel",
        );
        assert_eq!(old.to, "old@example.com");
        assert!(old.text_body.contains("new@example.com"));
        assert!(old.text_body.contains("action=cancel"));
        assert!(
            old.html_body
                .expect("html")
                .contains("token=a&amp;action=cancel")
        );
        let new = email_change_new(
            &Recipient {
                email: "new@example.com",
                name: "Ann Owner",
            },
            "old@example.com",
            "https://x/c?token=b",
        );
        assert_eq!(new.to, "new@example.com");
        assert!(new.text_body.contains("https://x/c?token=b"));
    }

    #[test]
    fn refund_approval_names_requester_and_escapes() {
        let msg = refund_approval_needed(
            &Recipient {
                email: "admin@example.com",
                name: "Ann Admin",
            },
            &RefundApproval {
                payee: "Shop",
                amount: "UGX 600,000",
                payer: "256*******456",
                description: "Order <1>",
                requested_by: Some("Olga Owner"),
                reason: None,
                test: true,
            },
            "https://app.example/dashboard/business/transactions",
        );
        assert_eq!(
            msg.subject,
            "Refund of UGX 600,000 waiting for your approval (test)"
        );
        assert!(
            msg.text_body
                .contains("Olga Owner asked to refund UGX 600,000")
        );
        assert!(msg.html_body.expect("html").contains("Order &lt;1&gt;"));
    }

    #[test]
    fn mfa_required_names_the_organisation() {
        let msg = mfa_required(
            &Recipient {
                email: "cashier@example.com",
                name: "Joy Cashier",
            },
            &MfaRequired {
                organization: "Mama <Nalongo>",
                required_by: "Olga Owner",
            },
            "https://app.example/dashboard/business",
        );
        assert_eq!(
            msg.subject,
            "Mama <Nalongo> now requires two-factor sign-in"
        );
        assert!(msg.text_body.starts_with("Hi Joy,"));
        assert!(msg.text_body.contains("Olga Owner now requires"));
        assert!(
            msg.html_body
                .expect("html")
                .contains("Mama &lt;Nalongo&gt;")
        );
    }

    #[test]
    fn work_assigned_names_who_and_escapes() {
        let msg = work_assigned(
            &Recipient {
                email: "sam@kivanta.test",
                name: "Sam Support",
            },
            &WorkAssigned {
                title: "CASE-000004: Paid <twice>",
                assigned_by: "Grace Admin",
            },
            "https://app.example/admin/cases/1",
        );
        assert_eq!(msg.subject, "Assigned to you: CASE-000004: Paid <twice>");
        assert!(msg.text_body.contains("Grace Admin assigned this to you"));
        assert!(msg.text_body.contains("https://app.example/admin/cases/1"));
        assert!(msg.html_body.expect("html").contains("Paid &lt;twice&gt;"));
    }

    #[test]
    fn staff_alert_names_test_mode_and_escapes_detail() {
        let msg = staff_alert(
            &Recipient {
                email: "boss@kivanta.test",
                name: "Grace Admin",
            },
            &StaffAlert {
                title: "A payout needs review",
                detail: "Payout <x> could not be confirmed",
                test: true,
            },
            "https://app.example/admin/payouts",
        );
        assert_eq!(msg.subject, "Action needed: A payout needs review (test)");
        assert!(msg.text_body.contains("https://app.example/admin/payouts"));
        let html = msg.html_body.expect("html");
        assert!(html.contains("Payout &lt;x&gt;"));
        assert!(!html.contains("<x>"));
    }

    #[test]
    fn staff_alert_sms_fits_two_segments() {
        let sms = staff_alert_sms(
            "Reconciliation for 2026-12-18 failed: payouts paused",
            "https://app.kivanta.example/admin/reconciliation",
        );
        assert!(sms.starts_with("Kivanta: Reconciliation for 2026-12-18 failed"));
        assert!(kivanta_notifications::sms_segments(&sms) <= 2, "{sms}");
    }

    #[test]
    fn reset_email_states_expiry() {
        let msg = password_reset(
            &Recipient {
                email: "a@example.com",
                name: "Ann",
            },
            "https://x/reset",
        );
        assert!(msg.text_body.contains("1 hour"));
        assert!(msg.text_body.starts_with("Hi Ann,"));
    }
}
