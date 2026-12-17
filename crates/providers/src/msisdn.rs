use std::fmt;

/// A Ugandan mobile number in international format without `+` (`2567XXXXXXXX`).
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Msisdn(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MsisdnError {
    #[error("phone number must be a Ugandan mobile number")]
    Invalid,
}

impl Msisdn {
    /// Accepts `0772123456`, `772123456`, `256772123456` and `+256 772 123 456`.
    pub fn parse_ug(raw: &str) -> Result<Self, MsisdnError> {
        let digits: String = raw
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '(' | ')'))
            .collect();
        let digits = digits.strip_prefix('+').unwrap_or(&digits);
        if !digits.chars().all(|c| c.is_ascii_digit()) {
            return Err(MsisdnError::Invalid);
        }
        let national = if let Some(rest) = digits.strip_prefix("256") {
            rest
        } else if let Some(rest) = digits.strip_prefix('0') {
            rest
        } else {
            digits
        };
        if national.len() != 9 || !national.starts_with('7') {
            return Err(MsisdnError::Invalid);
        }
        Ok(Self(format!("256{national}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Three-digit national network prefix, e.g. `077`.
    pub fn national_prefix(&self) -> &str {
        &self.0[3..5]
    }
}

// Never print the full number in logs.
impl fmt::Debug for Msisdn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Msisdn(256*******{})", &self.0[self.0.len() - 3..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_formats() {
        for raw in [
            "0772123456",
            "772123456",
            "256772123456",
            "+256 772 123-456",
        ] {
            assert_eq!(
                Msisdn::parse_ug(raw).map(|m| m.0),
                Ok("256772123456".to_owned())
            );
        }
    }

    #[test]
    fn rejects_invalid() {
        for raw in ["", "0412123456", "07721234", "25677212345678", "07721234ab"] {
            assert_eq!(Msisdn::parse_ug(raw), Err(MsisdnError::Invalid), "{raw}");
        }
    }

    #[test]
    fn debug_is_masked() {
        let m = Msisdn::parse_ug("0772123456").expect("valid");
        assert!(!format!("{m:?}").contains("772123"));
        assert_eq!(m.national_prefix(), "77");
    }
}
