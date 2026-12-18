//! Outbound webhook signatures.
//!
//! Every webhook Kivanta sends carries a header:
//!
//! ```text
//! Kivanta-Signature: t=<unix seconds>,v1=<hex HMAC-SHA256(secret, "<t>.<raw body>")>
//! ```
//!
//! Receivers recompute the HMAC over the *raw* body, compare in constant time and
//! reject timestamps outside a tolerance window (default 5 minutes) to stop replays.
//! Delivery (queueing, retries, endpoint management) will run in the worker via the
//! outbox; this crate holds the cryptographic contract.

pub mod sealed;

pub use sealed::{SealError, SecretsKey};

use hmac::{Hmac, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

pub const SIGNATURE_HEADER: &str = "Kivanta-Signature";
pub const SECRET_PREFIX: &str = "whsec_";
pub const DEFAULT_TOLERANCE_SECS: i64 = 300;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignatureError {
    #[error("signature header is malformed")]
    Malformed,
    #[error("timestamp outside tolerance")]
    TimestampOutOfTolerance,
    #[error("signature mismatch")]
    Mismatch,
}

/// Generates a new endpoint signing secret (`whsec_...`).
pub fn generate_secret() -> String {
    kivanta_identity::token::generate(SECRET_PREFIX)
}

fn compute(secret: &[u8], timestamp: i64, payload: &[u8]) -> Vec<u8> {
    // HMAC accepts keys of any length, so this cannot fail.
    let mut mac = match HmacSha256::new_from_slice(secret) {
        Ok(mac) => mac,
        Err(_) => return Vec::new(),
    };
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(payload);
    mac.finalize().into_bytes().to_vec()
}

/// Produces the `Kivanta-Signature` header value.
pub fn sign(secret: &[u8], timestamp: i64, payload: &[u8]) -> String {
    format!(
        "t={timestamp},v1={}",
        hex::encode(compute(secret, timestamp, payload))
    )
}

/// Produces the header value signed with every given secret, one `v1` each.
/// During a rotation the new and the previous secret both sign, so a receiver
/// holding either one accepts the delivery.
pub fn sign_all(secrets: &[&[u8]], timestamp: i64, payload: &[u8]) -> String {
    let mut header = format!("t={timestamp}");
    for secret in secrets {
        header.push_str(",v1=");
        header.push_str(&hex::encode(compute(secret, timestamp, payload)));
    }
    header
}

/// Verifies a header value against the raw payload at time `now`.
pub fn verify(
    secret: &[u8],
    header: &str,
    payload: &[u8],
    now: i64,
    tolerance_secs: i64,
) -> Result<(), SignatureError> {
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", v)) => timestamp = v.parse::<i64>().ok(),
            Some(("v1", v)) => {
                signatures.push(hex::decode(v).map_err(|_| SignatureError::Malformed)?)
            }
            _ => {}
        }
    }
    let timestamp = timestamp.ok_or(SignatureError::Malformed)?;
    if signatures.is_empty() {
        return Err(SignatureError::Malformed);
    }
    if (now - timestamp).abs() > tolerance_secs {
        return Err(SignatureError::TimestampOutOfTolerance);
    }
    let expected = compute(secret, timestamp, payload);
    // Multiple v1 entries are allowed during secret rotation.
    if signatures
        .iter()
        .any(|sig| bool::from(sig.ct_eq(&expected)))
    {
        Ok(())
    } else {
        Err(SignatureError::Mismatch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"whsec_test";
    const BODY: &[u8] = br#"{"type":"payment.succeeded"}"#;

    #[test]
    fn round_trip() {
        let header = sign(SECRET, 1_700_000_000, BODY);
        assert!(header.starts_with("t=1700000000,v1="));
        assert_eq!(
            verify(SECRET, &header, BODY, 1_700_000_010, DEFAULT_TOLERANCE_SECS),
            Ok(())
        );
    }

    #[test]
    fn rejects_tampering_replay_and_garbage() {
        let header = sign(SECRET, 1_700_000_000, BODY);
        assert_eq!(
            verify(SECRET, &header, b"{}", 1_700_000_000, 300),
            Err(SignatureError::Mismatch)
        );
        assert_eq!(
            verify(b"other", &header, BODY, 1_700_000_000, 300),
            Err(SignatureError::Mismatch)
        );
        assert_eq!(
            verify(SECRET, &header, BODY, 1_700_001_000, 300),
            Err(SignatureError::TimestampOutOfTolerance)
        );
        assert_eq!(
            verify(SECRET, "nonsense", BODY, 0, 300),
            Err(SignatureError::Malformed)
        );
        assert_eq!(
            verify(SECRET, "t=1,v1=zz", BODY, 1, 300),
            Err(SignatureError::Malformed)
        );
    }

    #[test]
    fn rotation_header_verifies_with_either_secret() {
        let header = sign_all(&[b"new", b"old"], 1_700_000_000, BODY);
        assert_eq!(header.matches("v1=").count(), 2);
        for secret in [&b"new"[..], b"old"] {
            assert_eq!(verify(secret, &header, BODY, 1_700_000_000, 300), Ok(()));
        }
        assert_eq!(
            verify(b"other", &header, BODY, 1_700_000_000, 300),
            Err(SignatureError::Mismatch)
        );
        assert_eq!(sign_all(&[SECRET], 5, BODY), sign(SECRET, 5, BODY));
    }

    #[test]
    fn matches_independent_openssl_vector() {
        // printf '1700000000.{"a":1}' | openssl dgst -sha256 -hmac 'whsec_test'
        assert_eq!(
            sign(SECRET, 1_700_000_000, br#"{"a":1}"#),
            "t=1700000000,v1=38877139021993b830af32feea6e18a8da83eb2f6e49ee50bd9e4cf4ca4d3789"
        );
        assert!(generate_secret().starts_with(SECRET_PREFIX));
    }
}
