//! Minimal validation helpers. Every API input is validated on the server; any
//! client-side validation is a UX convenience only.

use crate::{Error, FieldError, Result};

/// Collects field errors and turns them into a single [`Error::Validation`].
#[derive(Debug, Default)]
pub struct Validator {
    errors: Vec<FieldError>,
}

impl Validator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `message` for `field` when `ok` is false.
    pub fn check(&mut self, ok: bool, field: &str, message: &str) -> &mut Self {
        if !ok {
            self.errors.push(FieldError::new(field, message));
        }
        self
    }

    /// Checks the trimmed character length is within `min..=max`.
    pub fn length(&mut self, field: &str, value: &str, min: usize, max: usize) -> &mut Self {
        let len = value.trim().chars().count();
        if len < min {
            let msg = if min <= 1 {
                "is required".to_owned()
            } else {
                format!("must be at least {min} characters")
            };
            self.errors.push(FieldError::new(field, msg));
        } else if len > max {
            self.errors.push(FieldError::new(
                field,
                format!("must be at most {max} characters"),
            ));
        }
        self
    }

    pub fn finish(&mut self) -> Result<()> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(Error::Validation(std::mem::take(&mut self.errors)))
        }
    }
}

/// Trims and lower-cases an email address.
pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Pragmatic email syntax check. Deliverability is proven by verification, not regex.
pub fn is_valid_email(email: &str) -> bool {
    if email.len() > 254 || email.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = email.rsplit_once('@') else {
        return false;
    };
    !local.is_empty()
        && local.len() <= 64
        && !local.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..")
}

/// Converts arbitrary text into a URL-safe slug (`a-z0-9` separated by `-`).
pub fn slugify(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut pending_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(ch.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    slug.truncate(48);
    slug.trim_end_matches('-').to_owned()
}

/// ISO 3166-1 alpha-2 country code (upper-case letters only).
pub fn is_country_code(code: &str) -> bool {
    code.len() == 2 && code.chars().all(|c| c.is_ascii_uppercase())
}

/// `%term%` for a case-insensitive `ILIKE` search, with `%`, `_` and `\\` in
/// the term escaped so they match literally.
pub fn like_pattern(term: &str) -> String {
    let escaped = term
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

#[cfg(test)]
mod tests {

    #[test]
    fn like_patterns_escape_wildcards() {
        assert_eq!(super::like_pattern("shop"), "%shop%");
        assert_eq!(super::like_pattern("50%_off"), "%50\\%\\_off%");
    }

    use super::*;

    #[test]
    fn email_validation() {
        assert!(is_valid_email("dev@kivanta.example"));
        assert!(!is_valid_email("no-at-sign.example"));
        assert!(!is_valid_email("a@b"));
        assert!(!is_valid_email("a b@c.com"));
        assert!(!is_valid_email("a@.com"));
        assert_eq!(normalize_email("  Dev@Example.COM "), "dev@example.com");
    }

    #[test]
    fn slugify_produces_valid_slugs() {
        assert_eq!(slugify("Mezora Pay!"), "mezora-pay");
        assert_eq!(slugify("  --AkiliBiz  Ltd-- "), "akilibiz-ltd");
        assert_eq!(slugify("***"), "");
    }

    #[test]
    fn validator_collects_errors() {
        let mut v = Validator::new();
        v.length("name", " ", 1, 10)
            .length("bio", "abc", 5, 10)
            .check(false, "x", "bad");
        match v.finish() {
            Err(Error::Validation(errors)) => assert_eq!(errors.len(), 3),
            other => panic!("unexpected {other:?}"),
        }
    }
}
