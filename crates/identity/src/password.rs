use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use kivanta_core::{Error, Result};

pub const MIN_PASSWORD_CHARS: usize = 12;
pub const MAX_PASSWORD_CHARS: usize = 128;

/// Hashes a password with Argon2id (default OWASP-aligned parameters).
pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|e| Error::internal(anyhow_msg(e)))
}

/// Verifies a password against a PHC-format hash. Malformed hashes return false.
pub fn verify_password(password: &str, phc_hash: &str) -> bool {
    PasswordHash::new(phc_hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

/// A valid hash of a random value, used to equalise timing for unknown accounts.
pub(crate) fn dummy_hash() -> &'static str {
    use std::sync::OnceLock;
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| hash_password("kivanta-timing-equaliser").unwrap_or_default())
}

/// Basic strength policy. Length matters most; we avoid composition rules that
/// push users towards predictable patterns.
pub fn password_policy_violation(password: &str) -> Option<String> {
    let len = password.chars().count();
    if len < MIN_PASSWORD_CHARS {
        return Some(format!("must be at least {MIN_PASSWORD_CHARS} characters"));
    }
    if len > MAX_PASSWORD_CHARS {
        return Some(format!("must be at most {MAX_PASSWORD_CHARS} characters"));
    }
    if password.trim().is_empty() {
        return Some("must not be blank".into());
    }
    None
}

fn anyhow_msg(e: argon2::password_hash::Error) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies() {
        let hash = hash_password("correct horse battery").expect("hash");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("correct horse battery", &hash));
        assert!(!verify_password("wrong password!!", &hash));
        assert!(!verify_password("x", "not-a-hash"));
    }

    #[test]
    fn enforces_policy() {
        assert!(password_policy_violation("short").is_some());
        assert!(password_policy_violation("            ").is_some());
        assert!(password_policy_violation("a sufficiently long passphrase").is_none());
    }
}
