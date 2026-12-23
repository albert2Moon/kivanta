//! Payment domain: the state machine below, collections ([`engine`]), webhook
//! endpoints ([`endpoints`]) and the webhook delivery queue ([`deliveries`]).
//!
//! Core rules encoded here:
//! - Amounts are integer minor units ([`kivanta_core::money::Money`]).
//! - A payment can only become `succeeded` with [`Evidence::ProviderVerified`]:
//!   a signature-verified provider callback or a provider status query.
//! - Terminal states are final, except that `expired` may move to `succeeded`
//!   when the provider later confirms (late confirmation found by reconciliation).
//! - Every collection request carries an [`IdempotencyKey`].
//! - Kivanta never holds funds: there are no wallets or stored balances of
//!   customer money. (SMS and email credits are Kivanta's own product.)

pub mod alerts;
pub mod billing;
pub mod business;
pub mod casework;
pub mod closure;
pub mod contact;
pub mod control;
pub mod credits;
pub mod deliveries;
pub mod endpoints;
pub mod engine;
pub mod exports;
pub mod invoice_reminders;
pub mod invoices;
pub mod links;
pub mod message_templates;
pub mod overdue;
pub mod payout_accounts;
pub mod payouts;
pub mod plan_admin;
pub mod plan_limits;
pub mod project_credits;
pub mod provider_credentials;
pub mod reconciliation;
pub mod refunds;
pub mod reports;
pub mod risk;
pub mod settlement;
pub mod usage;

use kivanta_core::text_enum;
use kivanta_providers::ProviderId;

pub use kivanta_core::money::{Currency, Money};

text_enum! {
    /// Normalised payment status shared by every provider.
    pub enum PaymentStatus {
        /// Accepted by Kivanta, not yet sent to a provider.
        Created => "created",
        /// Sent to the provider; awaiting customer approval / provider result.
        Pending => "pending",
        /// Provider confirmed success, verified by Kivanta.
        Succeeded => "succeeded",
        /// Provider reported failure or the request was rejected.
        Failed => "failed",
        /// Cancelled before reaching the provider.
        Cancelled => "cancelled",
        /// No final provider answer within the allowed window.
        Expired => "expired",
    }
}

impl PaymentStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::Expired
        )
    }
}

/// How a provider outcome was established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationMethod {
    /// Callback whose authenticity was cryptographically/otherwise verified.
    VerifiedCallback,
    /// Kivanta queried the provider's transaction status API directly.
    StatusQuery,
}

/// Justification for a status transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evidence {
    /// Outcome confirmed by the provider and verified by Kivanta.
    ProviderVerified {
        provider: ProviderId,
        provider_reference: String,
        method: VerificationMethod,
    },
    /// Internal decision (dispatching, cancellation, expiry timer, rejection).
    Internal { reason: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransitionError {
    #[error("transition {from} -> {to} is not allowed")]
    NotAllowed {
        from: PaymentStatus,
        to: PaymentStatus,
    },
    #[error("transition to {to} requires verified provider confirmation")]
    RequiresProviderVerification { to: PaymentStatus },
}

/// Validates a status transition. The single gate through which payment status changes.
pub fn check_transition(
    from: PaymentStatus,
    to: PaymentStatus,
    evidence: &Evidence,
) -> Result<(), TransitionError> {
    use PaymentStatus::*;
    let allowed = matches!(
        (from, to),
        (Created, Pending | Failed | Cancelled)
            | (Pending, Succeeded | Failed | Expired)
            | (Expired, Succeeded)
    );
    if !allowed {
        return Err(TransitionError::NotAllowed { from, to });
    }
    let provider_verified = matches!(evidence, Evidence::ProviderVerified { .. });
    // Success, provider-reported failure and late success all need provider evidence.
    let needs_provider = matches!((from, to), (_, Succeeded) | (Pending, Failed));
    if needs_provider && !provider_verified {
        return Err(TransitionError::RequiresProviderVerification { to });
    }
    Ok(())
}

/// Client-supplied idempotency key: 1–255 visible ASCII characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdempotencyKey(String);

impl IdempotencyKey {
    pub fn parse(raw: &str) -> Option<Self> {
        let ok = (1..=255).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_graphic());
        ok.then(|| Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PaymentStatus::*;

    fn verified() -> Evidence {
        Evidence::ProviderVerified {
            provider: ProviderId::MtnMomoUg,
            provider_reference: "ref-1".into(),
            method: VerificationMethod::StatusQuery,
        }
    }
    const INTERNAL: Evidence = Evidence::Internal { reason: "test" };

    #[test]
    fn success_requires_provider_verification() {
        assert_eq!(
            check_transition(Pending, Succeeded, &INTERNAL),
            Err(TransitionError::RequiresProviderVerification { to: Succeeded })
        );
        assert!(check_transition(Pending, Succeeded, &verified()).is_ok());
    }

    #[test]
    fn terminal_states_are_final_except_late_confirmation() {
        assert!(check_transition(Succeeded, Failed, &verified()).is_err());
        assert!(check_transition(Failed, Succeeded, &verified()).is_err());
        assert!(check_transition(Expired, Succeeded, &verified()).is_ok());
        assert!(check_transition(Expired, Succeeded, &INTERNAL).is_err());
        assert!(check_transition(Created, Succeeded, &verified()).is_err());
    }

    #[test]
    fn internal_transitions() {
        assert!(check_transition(Created, Pending, &INTERNAL).is_ok());
        assert!(check_transition(Created, Cancelled, &INTERNAL).is_ok());
        assert!(check_transition(Pending, Expired, &INTERNAL).is_ok());
        assert!(check_transition(Pending, Failed, &INTERNAL).is_err());
        assert!(Succeeded.is_terminal() && !Pending.is_terminal());
    }

    #[test]
    fn idempotency_keys() {
        assert!(IdempotencyKey::parse("order-123").is_some());
        assert!(IdempotencyKey::parse("").is_none());
        assert!(IdempotencyKey::parse("has space").is_none());
        assert!(IdempotencyKey::parse(&"a".repeat(256)).is_none());
    }
}
