//! Two-factor sign-in with an authenticator app (TOTP, RFC 6238: SHA-1,
//! 6 digits, 30-second steps, one step of clock drift either way).
//!
//! - The secret is sealed with `SECRETS_ENCRYPTION_KEY` (bound to the user id),
//!   so a database dump alone can't produce codes.
//! - Each accepted step is remembered, so a code can't be replayed.
//! - Ten single-use recovery codes are shown once when two-factor is turned on;
//!   only their SHA-256 hashes are stored.
//! - Turning it on signs the user out everywhere else.
//!
//! Platform staff must have it on to use Control (`kivanta_access`).

use hmac::{Hmac, Mac};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, sealed::SecretsKey};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::{
    token,
    user_tokens::{self, TokenPurpose},
    users::{USER_COLUMNS, User},
};

const STEP_SECS: i64 = 30;
const DIGITS: u32 = 6;
const RECOVERY_CODES: usize = 10;
const ISSUER: &str = "Kivanta";

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// RFC 4648 base32 without padding (what authenticator apps expect).
pub fn base32(bytes: &[u8]) -> String {
    let mut out = String::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            out.push(BASE32[((buffer >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(BASE32[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn unbase32(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|c| *c != b'=') {
        let v = BASE32.iter().position(|x| *x == c.to_ascii_uppercase())? as u32;
        buffer = (buffer << 5) | v;
        bits += 5;
        if bits >= 8 {
            out.push(((buffer >> (bits - 8)) & 0xff) as u8);
            bits -= 8;
        }
    }
    Some(out)
}

/// The code for one 30-second step.
pub fn code_at(secret: &[u8], step: i64) -> String {
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(secret).expect("hmac accepts any key length");
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[19] & 0x0f) as usize;
    let value = u32::from_be_bytes([
        hash[offset] & 0x7f,
        hash[offset + 1],
        hash[offset + 2],
        hash[offset + 3],
    ]);
    format!(
        "{:0width$}",
        value % 10u32.pow(DIGITS),
        width = DIGITS as usize
    )
}

fn now_step() -> i64 {
    chrono::Utc::now().timestamp() / STEP_SECS
}

/// The step `code` matches (now, or one step either side), if any.
fn matching_step(secret: &[u8], code: &str, now: i64) -> Option<i64> {
    let code = code.trim().replace(' ', "");
    if code.len() != DIGITS as usize || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    (now - 1..=now + 1)
        .find(|step| bool::from(code_at(secret, *step).as_bytes().ct_eq(code.as_bytes())))
}

fn aad(user_id: Uuid) -> Vec<u8> {
    format!("user-totp:{user_id}").into_bytes()
}

fn seal(key: &SecretsKey, user_id: Uuid, secret: &[u8]) -> Result<Vec<u8>> {
    key.seal(&aad(user_id), &base32(secret))
        .map_err(Error::internal)
}

fn open(key: &SecretsKey, user_id: Uuid, sealed: &[u8]) -> Result<Vec<u8>> {
    let text = key.open(&aad(user_id), sealed).map_err(Error::internal)?;
    unbase32(&text).ok_or_else(|| Error::internal(anyhow_msg("stored totp secret is not base32")))
}

fn anyhow_msg(m: &'static str) -> std::io::Error {
    std::io::Error::other(m)
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MfaStatus {
    pub enabled: bool,
    pub enabled_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Unused recovery codes left.
    pub recovery_codes_left: i64,
}

pub async fn status(pool: &PgPool, user_id: Uuid) -> Result<MfaStatus> {
    let (enabled_at, left): (Option<chrono::DateTime<chrono::Utc>>, i64) = sqlx::query_as(
        "SELECT u.totp_enabled_at,
                (SELECT count(*) FROM user_recovery_codes c WHERE c.user_id = u.id AND c.used_at IS NULL)
           FROM users u WHERE u.id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(MfaStatus {
        enabled: enabled_at.is_some(),
        enabled_at,
        recovery_codes_left: left,
    })
}

/// What the authenticator app needs. Shown once while setting up.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MfaSetup {
    /// Base32 secret, for typing into the app by hand.
    pub secret: String,
    /// `otpauth://` link, shown as a QR code.
    pub otpauth_uri: String,
}

fn uri_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Starts setting up: a new secret waits until a code from it is confirmed.
pub async fn begin_setup(pool: &PgPool, key: &SecretsKey, user: &User) -> Result<MfaSetup> {
    let enabled: bool =
        sqlx::query_scalar("SELECT totp_enabled_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_one(pool)
            .await?;
    if enabled {
        return Err(Error::Conflict("two-factor sign-in is already on".into()));
    }
    let mut secret = [0u8; 20];
    OsRng.fill_bytes(&mut secret);
    sqlx::query("UPDATE users SET totp_pending_secret = $2 WHERE id = $1")
        .bind(user.id)
        .bind(seal(key, user.id, &secret)?)
        .execute(pool)
        .await?;
    let encoded = base32(&secret);
    let label = uri_escape(&format!("{ISSUER}:{}", user.email));
    Ok(MfaSetup {
        otpauth_uri: format!(
            "otpauth://totp/{label}?secret={encoded}&issuer={ISSUER}&algorithm=SHA1&digits={DIGITS}&period={STEP_SECS}"
        ),
        secret: encoded,
    })
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct MfaCodeInput {
    /// The 6-digit code from the authenticator app.
    pub code: String,
}

/// Recovery codes, shown once.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RecoveryCodes {
    pub recovery_codes: Vec<String>,
}

fn recovery_code() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 10];
    OsRng.fill_bytes(&mut bytes);
    let s: String = bytes
        .iter()
        .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
        .collect();
    format!("{}-{}", &s[..5], &s[5..])
}

fn normalize_recovery(code: &str) -> String {
    code.trim().to_lowercase().replace([' ', '-'], "")
}

/// Confirms the pending secret with a code from it and turns two-factor on.
/// Other sessions are signed out; `keep_session` stays.
pub async fn enable(
    pool: &PgPool,
    key: &SecretsKey,
    user_id: Uuid,
    keep_session: Uuid,
    input: &MfaCodeInput,
    ctx: &RequestContext,
) -> Result<RecoveryCodes> {
    let mut tx = pool.begin().await?;
    let pending: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT totp_pending_secret FROM users WHERE id = $1 AND totp_enabled_at IS NULL FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    let pending = pending
        .ok_or_else(|| Error::Conflict("start setting up two-factor sign-in first".into()))?;
    let secret = open(key, user_id, &pending)?;
    let step = matching_step(&secret, &input.code, now_step()).ok_or_else(|| {
        Error::validation(
            "code",
            "that code doesn't match; check the time on your phone and try again",
        )
    })?;
    sqlx::query(
        "UPDATE users SET totp_secret = totp_pending_secret, totp_pending_secret = NULL,
                totp_enabled_at = now(), totp_last_step = $2 WHERE id = $1",
    )
    .bind(user_id)
    .bind(step)
    .execute(&mut *tx)
    .await?;
    let codes = replace_recovery_codes(&mut tx, user_id).await?;
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL")
        .bind(user_id)
        .bind(keep_session)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_MFA_ENABLED)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(RecoveryCodes {
        recovery_codes: codes,
    })
}

async fn replace_recovery_codes(
    conn: &mut sqlx::PgConnection,
    user_id: Uuid,
) -> Result<Vec<String>> {
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    let codes: Vec<String> = (0..RECOVERY_CODES).map(|_| recovery_code()).collect();
    for code in &codes {
        sqlx::query("INSERT INTO user_recovery_codes (user_id, code_hash) VALUES ($1, $2)")
            .bind(user_id)
            .bind(token::hash(&normalize_recovery(code)))
            .execute(&mut *conn)
            .await?;
    }
    Ok(codes)
}

/// Checks an authenticator code (or a recovery code) for a user with
/// two-factor on. Codes are single use.
pub(crate) async fn check(
    conn: &mut sqlx::PgConnection,
    key: &SecretsKey,
    user_id: Uuid,
    code: &str,
    ctx: &RequestContext,
) -> Result<()> {
    let row: Option<(Option<Vec<u8>>, Option<i64>)> = sqlx::query_as(
        "SELECT totp_secret, totp_last_step FROM users WHERE id = $1 AND totp_enabled_at IS NOT NULL FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((Some(sealed), last)) = row else {
        return Err(Error::Unauthenticated);
    };
    let secret = open(key, user_id, &sealed)?;
    if let Some(step) = matching_step(&secret, code, now_step()) {
        if last.is_some_and(|l| step <= l) {
            return Err(wrong_code());
        }
        sqlx::query("UPDATE users SET totp_last_step = $2 WHERE id = $1")
            .bind(user_id)
            .bind(step)
            .execute(&mut *conn)
            .await?;
        return Ok(());
    }
    let used = sqlx::query(
        "UPDATE user_recovery_codes SET used_at = now()
          WHERE user_id = $1 AND code_hash = $2 AND used_at IS NULL",
    )
    .bind(user_id)
    .bind(token::hash(&normalize_recovery(code)))
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if used == 1 {
        kivanta_audit::record(
            &mut *conn,
            &AuditEvent::by_user(user_id, actions::USER_RECOVERY_CODE_USED)
                .target("user", user_id)
                .context(ctx),
        )
        .await?;
        return Ok(());
    }
    Err(wrong_code())
}

fn wrong_code() -> Error {
    Error::validation(
        "code",
        "that code isn't right; use the current code from your app or a recovery code",
    )
}

/// Password checked for a user with two-factor on: a 5-minute challenge to
/// trade for a session together with a code.
pub async fn start_login(pool: &PgPool, user_id: Uuid) -> Result<String> {
    let mut conn = pool.acquire().await?;
    user_tokens::issue(&mut conn, user_id, TokenPurpose::MfaLogin).await
}

pub async fn is_enabled(pool: &PgPool, user_id: Uuid) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT totp_enabled_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await?,
    )
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct MfaLoginInput {
    pub challenge: String,
    /// The 6-digit code, or a recovery code.
    pub code: String,
}

/// Completes a sign-in. A wrong code keeps the challenge usable until it
/// expires (attempts are rate limited by the caller); a right one uses it up.
pub async fn finish_login(
    pool: &PgPool,
    key: &SecretsKey,
    input: &MfaLoginInput,
    ctx: &RequestContext,
) -> Result<User> {
    let mut tx = pool.begin().await?;
    let user_id: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM user_tokens
          WHERE token_hash = $1 AND purpose = 'mfa_login' AND consumed_at IS NULL AND expires_at > now()",
    )
    .bind(token::hash(input.challenge.trim()))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| Error::PreconditionFailed("this sign-in has expired; enter your password again".into()))?;
    if let Err(err) = check(&mut tx, key, user_id, &input.code, ctx).await {
        drop(tx);
        kivanta_audit::record(
            pool,
            &AuditEvent::by_user(user_id, actions::USER_MFA_FAILED)
                .target("user", user_id)
                .context(ctx),
        )
        .await?;
        return Err(err);
    }
    user_tokens::consume(&mut tx, input.challenge.trim(), TokenPurpose::MfaLogin).await?;
    let user = sqlx::query_as::<_, User>(&format!(
        "UPDATE users SET last_login_at = now() WHERE id = $1 AND status = 'active' RETURNING {USER_COLUMNS}"
    ))
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::Unauthenticated)?;
    tx.commit().await?;
    Ok(user)
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct MfaDisableInput {
    #[schema(format = Password)]
    pub password: String,
    pub code: String,
}

/// Turns two-factor off (password and a current code). Staff lose Control
/// access until they turn it on again.
pub async fn disable(
    pool: &PgPool,
    key: &SecretsKey,
    user_id: Uuid,
    input: &MfaDisableInput,
    ctx: &RequestContext,
) -> Result<()> {
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    if !crate::password::verify_password(&input.password, &hash) {
        return Err(Error::validation("password", "that password isn't right"));
    }
    let required: Option<String> = sqlx::query_scalar(
        "SELECT o.name FROM organization_members m JOIN organizations o ON o.id = m.organization_id
          WHERE m.user_id = $1 AND m.status = 'active' AND o.deleted_at IS NULL
            AND o.mfa_required_at IS NOT NULL
          ORDER BY o.name LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    if let Some(name) = required {
        return Err(Error::PreconditionFailed(format!(
            "{name} requires two-factor sign-in, so it has to stay on"
        )));
    }
    let mut tx = pool.begin().await?;
    check(&mut tx, key, user_id, &input.code, ctx).await?;
    sqlx::query(
        "UPDATE users SET totp_secret = NULL, totp_pending_secret = NULL, totp_enabled_at = NULL,
                totp_last_step = NULL WHERE id = $1",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_MFA_DISABLED)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    crate::security_alerts::mfa_disabled(&mut tx, user_id, ctx).await?;
    tx.commit().await?;
    Ok(())
}

/// New recovery codes (a current code required); the old ones stop working.
pub async fn regenerate_recovery_codes(
    pool: &PgPool,
    key: &SecretsKey,
    user_id: Uuid,
    input: &MfaCodeInput,
    ctx: &RequestContext,
) -> Result<RecoveryCodes> {
    let mut tx = pool.begin().await?;
    check(&mut tx, key, user_id, &input.code, ctx).await?;
    let codes = replace_recovery_codes(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(RecoveryCodes {
        recovery_codes: codes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_vectors() {
        // RFC 6238 appendix B, SHA-1, secret "12345678901234567890" (8 digits there; last 6 here).
        let secret = b"12345678901234567890";
        assert_eq!(code_at(secret, 59 / 30), "287082");
        assert_eq!(code_at(secret, 1_111_111_109 / 30), "081804");
        assert_eq!(code_at(secret, 2_000_000_000 / 30), "279037");
    }

    #[test]
    fn base32_round_trips() {
        assert_eq!(
            base32(b"12345678901234567890"),
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"
        );
        assert_eq!(
            unbase32("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").as_deref(),
            Some(&b"12345678901234567890"[..])
        );
    }

    #[test]
    fn drift_of_one_step_is_allowed() {
        let secret = b"12345678901234567890";
        let now = 1000;
        assert_eq!(
            matching_step(secret, &code_at(secret, now - 1), now),
            Some(now - 1)
        );
        assert_eq!(
            matching_step(secret, &code_at(secret, now + 1), now),
            Some(now + 1)
        );
        assert_eq!(matching_step(secret, &code_at(secret, now - 2), now), None);
        assert_eq!(matching_step(secret, "12345", now), None);
    }
}
