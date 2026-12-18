//! Secrets stored in the database (webhook signing secrets, provider
//! credentials) are encrypted with AES-256-GCM.
//!
//! The key comes from `SECRETS_ENCRYPTION_KEY` and never touches the database, so
//! a database dump or backup alone reveals no secret. Stored form:
//! `0x01 || 12-byte nonce || ciphertext+tag`. The caller binds what the secret
//! belongs to (an endpoint id, a provider and environment) as associated data,
//! so a sealed value cannot be copied onto another record.

use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, AeadCore, KeyInit, OsRng, Payload},
};

const VERSION: u8 = 1;
const NONCE_LEN: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SealError {
    #[error("sealed secret could not be decrypted")]
    Open,
    #[error("secret could not be encrypted")]
    Seal,
}

/// The key that seals stored secrets. `Debug` is redacted.
#[derive(Clone)]
pub struct SecretsKey(Aes256Gcm);

impl std::fmt::Debug for SecretsKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretsKey([REDACTED])")
    }
}

impl SecretsKey {
    pub fn new(key: &[u8; 32]) -> Self {
        Self(Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key)))
    }

    /// Encrypts `secret` for the record identified by `aad`.
    pub fn seal(&self, aad: &[u8], secret: &str) -> Result<Vec<u8>, SealError> {
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = self
            .0
            .encrypt(
                &nonce,
                Payload {
                    msg: secret.as_bytes(),
                    aad,
                },
            )
            .map_err(|_| SealError::Seal)?;
        let mut out = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        out.push(VERSION);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Decrypts a value produced by [`SecretsKey::seal`] for the same `aad`.
    pub fn open(&self, aad: &[u8], sealed: &[u8]) -> Result<String, SealError> {
        let (&version, rest) = sealed.split_first().ok_or(SealError::Open)?;
        if version != VERSION || rest.len() <= NONCE_LEN {
            return Err(SealError::Open);
        }
        let (nonce, ciphertext) = rest.split_at(NONCE_LEN);
        let plain = self
            .0
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map_err(|_| SealError::Open)?;
        String::from_utf8(plain).map_err(|_| SealError::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_and_opens_only_with_the_same_key_and_endpoint() {
        let key = SecretsKey::new(&[7; 32]);
        let sealed = key.seal(b"endpoint-a", "whsec_abc").expect("seal");
        assert!(!sealed.windows(9).any(|w| w == b"whsec_abc"));
        assert_eq!(key.open(b"endpoint-a", &sealed).as_deref(), Ok("whsec_abc"));
        assert_eq!(key.open(b"endpoint-b", &sealed), Err(SealError::Open));
        assert_eq!(
            SecretsKey::new(&[8; 32]).open(b"endpoint-a", &sealed),
            Err(SealError::Open)
        );
        let mut tampered = sealed.clone();
        if let Some(last) = tampered.last_mut() {
            *last ^= 1;
        }
        assert_eq!(key.open(b"endpoint-a", &tampered), Err(SealError::Open));
        assert_eq!(key.open(b"endpoint-a", &[]), Err(SealError::Open));
        // Fresh nonce every time.
        assert_ne!(sealed, key.seal(b"endpoint-a", "whsec_abc").expect("seal"));
    }
}
