//! Money in integer minor units. Floating point is never used for amounts.

use serde::{Deserialize, Serialize};

/// ISO 4217 currencies supported (or planned) by the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum Currency {
    /// Ugandan shilling. ISO 4217 defines 0 minor units.
    Ugx,
    Kes,
    Tzs,
    Rwf,
    Usd,
}

impl Currency {
    /// Number of decimal places in the minor unit (ISO 4217 exponent).
    pub const fn minor_unit_exponent(self) -> u32 {
        match self {
            Currency::Ugx | Currency::Rwf => 0,
            Currency::Kes | Currency::Tzs | Currency::Usd => 2,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Currency::Ugx => "UGX",
            Currency::Kes => "KES",
            Currency::Tzs => "TZS",
            Currency::Rwf => "RWF",
            Currency::Usd => "USD",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    #[error("currency mismatch: {0:?} vs {1:?}")]
    CurrencyMismatch(Currency, Currency),
    #[error("arithmetic overflow")]
    Overflow,
}

/// An amount in the currency's minor unit (e.g. UGX 5,000 is `amount_minor = 5000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Money {
    pub amount_minor: i64,
    pub currency: Currency,
}

impl Money {
    pub const fn new(amount_minor: i64, currency: Currency) -> Self {
        Self {
            amount_minor,
            currency,
        }
    }

    pub const fn zero(currency: Currency) -> Self {
        Self::new(0, currency)
    }

    pub fn checked_add(self, other: Money) -> Result<Money, MoneyError> {
        self.same_currency(other)?;
        self.amount_minor
            .checked_add(other.amount_minor)
            .map(|amount| Money::new(amount, self.currency))
            .ok_or(MoneyError::Overflow)
    }

    pub fn checked_sub(self, other: Money) -> Result<Money, MoneyError> {
        self.same_currency(other)?;
        self.amount_minor
            .checked_sub(other.amount_minor)
            .map(|amount| Money::new(amount, self.currency))
            .ok_or(MoneyError::Overflow)
    }

    pub const fn is_positive(self) -> bool {
        self.amount_minor > 0
    }

    fn same_currency(self, other: Money) -> Result<(), MoneyError> {
        if self.currency == other.currency {
            Ok(())
        } else {
            Err(MoneyError::CurrencyMismatch(self.currency, other.currency))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_same_currency() {
        let a = Money::new(5_000, Currency::Ugx);
        let b = Money::new(2_500, Currency::Ugx);
        assert_eq!(a.checked_add(b), Ok(Money::new(7_500, Currency::Ugx)));
        assert_eq!(a.checked_sub(b), Ok(Money::new(2_500, Currency::Ugx)));
    }

    #[test]
    fn rejects_mixed_currencies_and_overflow() {
        let ugx = Money::new(1, Currency::Ugx);
        let kes = Money::new(1, Currency::Kes);
        assert!(matches!(
            ugx.checked_add(kes),
            Err(MoneyError::CurrencyMismatch(..))
        ));
        let max = Money::new(i64::MAX, Currency::Ugx);
        assert_eq!(max.checked_add(ugx), Err(MoneyError::Overflow));
    }

    #[test]
    fn serialises_currency_as_iso_code() {
        let json = serde_json::to_string(&Money::new(100, Currency::Ugx)).unwrap_or_default();
        assert_eq!(json, r#"{"amount_minor":100,"currency":"UGX"}"#);
        assert_eq!(Currency::Ugx.minor_unit_exponent(), 0);
    }
}
