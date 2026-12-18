//! Provider credentials managed from Control.
//!
//! Super admins enter MTN MoMo, Airtel Money and Africa's Talking credentials per
//! environment.
//! Non-secret settings are stored as JSON; keys only sealed with the
//! `SECRETS_ENCRYPTION_KEY` (see [`kivanta_core::sealed`]). A stored set takes
//! precedence over the same provider's variables in the environment file, which
//! stay as the fallback. API hosts are fixed per environment and never entered,
//! so credentials can only ever be sent to the real provider.
//!
//! The API and the worker hold a [`ProviderRegistry`] and call
//! [`ProviderRegistry::refresh`] regularly: a change made in Control takes effect
//! everywhere within seconds, without a restart.

use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, sealed::SecretsKey, text_enum};
use kivanta_notifications::{
    SmsSender,
    africastalking::{self, AfricasTalkingConfig, AfricasTalkingSms},
};
use kivanta_projects::Environment;
use kivanta_providers::{
    PayoutProvider, ProviderId,
    adapters::{
        airtel::{self, AirtelMoneyAdapter, AirtelMoneyConfig},
        mtn::{self, MtnMomoAdapter, MtnMomoConfig},
    },
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::engine::Providers;

text_enum! {
    /// Providers whose credentials can be managed from Control.
    pub enum CredentialProvider {
        MtnMomoUg => "mtn_momo_ug",
        /// MTN's Disbursement product, used for payouts. Separate keys from Collection.
        MtnMomoDisbursementUg => "mtn_momo_disbursement_ug",
        AfricasTalking => "africastalking",
        /// Airtel Money: one client id and secret for collections and transfers.
        AirtelMoneyUg => "airtel_money_ug",
    }
}

#[derive(Serialize, Deserialize)]
struct AirtelSettings {
    /// Must match the "message signing" switch in the Airtel app's settings.
    message_signing: bool,
}

#[derive(Serialize, Deserialize)]
struct AirtelSecrets {
    client_id: String,
    client_secret: String,
    disbursement_pin: Option<String>,
}

impl std::fmt::Debug for AirtelSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AirtelSecrets([REDACTED])")
    }
}

#[derive(Serialize, Deserialize)]
struct MtnSettings {
    api_user: String,
    target_environment: String,
    callback_url: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct MtnSecrets {
    subscription_key: String,
    api_key: String,
}

#[derive(Serialize, Deserialize)]
struct AtSettings {
    username: String,
    sender_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct AtSecrets {
    api_key: String,
}

/// Fields for one provider; the others must be left out. Secret fields
/// (`subscription_key`, `api_key`) may be left out on an update to keep the
/// stored value; they are never returned.
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct SaveCredentialsInput {
    /// MTN: API user id (a UUID from MTN).
    pub api_user: Option<String>,
    /// MTN: `sandbox` for the sandbox; the market name for live, e.g. `mtnuganda`.
    pub target_environment: Option<String>,
    /// MTN: optional https URL MTN calls after a payment.
    pub callback_url: Option<String>,
    /// MTN: Collection product subscription key (secret).
    pub subscription_key: Option<String>,
    /// MTN API key or Africa's Talking API key (secret).
    pub api_key: Option<String>,
    /// Africa's Talking: `sandbox` for the sandbox, the app username for live.
    pub username: Option<String>,
    /// Africa's Talking: registered sender ID or short code; account default when empty.
    pub sender_id: Option<String>,
    /// Airtel: client id from the app's Keys page (stored as a secret).
    pub client_id: Option<String>,
    /// Airtel: client secret (secret).
    pub client_secret: Option<String>,
    /// Airtel: 4-digit disbursement wallet PIN, needed only for transfers (secret).
    pub disbursement_pin: Option<String>,
    /// Airtel: sign collection requests; `false` when left out.
    pub message_signing: Option<bool>,
}

impl std::fmt::Debug for MtnSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MtnSecrets([REDACTED])")
    }
}

impl std::fmt::Debug for AtSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AtSecrets([REDACTED])")
    }
}

/// The result of asking the provider whether the credentials work.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ConnectionCheck {
    pub ok: bool,
    pub message: String,
}

fn aad(provider: CredentialProvider, environment: Environment) -> Vec<u8> {
    format!(
        "provider_credentials:{}:{}",
        provider.as_str(),
        environment.as_str()
    )
    .into_bytes()
}

fn seal_json(
    key: &SecretsKey,
    provider: CredentialProvider,
    environment: Environment,
    value: &impl Serialize,
) -> Result<Vec<u8>> {
    let plain = serde_json::to_string(value).map_err(Error::internal)?;
    key.seal(&aad(provider, environment), &plain)
        .map_err(Error::internal)
}

fn open_json<T: DeserializeOwned>(
    key: &SecretsKey,
    provider: CredentialProvider,
    environment: Environment,
    sealed: &[u8],
) -> Result<T> {
    let plain = key
        .open(&aad(provider, environment), sealed)
        .map_err(Error::internal)?;
    serde_json::from_str(&plain).map_err(Error::internal)
}

fn mtn_config(environment: Environment, s: MtnSettings, k: MtnSecrets) -> MtnMomoConfig {
    MtnMomoConfig {
        base_url: match environment {
            Environment::Sandbox => mtn::SANDBOX_BASE_URL,
            Environment::Live => mtn::LIVE_BASE_URL,
        }
        .to_owned(),
        subscription_key: k.subscription_key,
        api_user: s.api_user,
        api_key: k.api_key,
        target_environment: s.target_environment,
        callback_url: s.callback_url,
    }
}

fn airtel_config(
    environment: Environment,
    s: AirtelSettings,
    k: AirtelSecrets,
) -> AirtelMoneyConfig {
    AirtelMoneyConfig {
        base_url: match environment {
            Environment::Sandbox => airtel::SANDBOX_BASE_URL,
            Environment::Live => airtel::LIVE_BASE_URL,
        }
        .to_owned(),
        client_id: k.client_id,
        client_secret: k.client_secret,
        disbursement_pin: k.disbursement_pin,
        message_signing: s.message_signing,
    }
}

fn at_config(s: AtSettings, k: AtSecrets) -> AfricasTalkingConfig {
    AfricasTalkingConfig {
        base_url: if s.username == "sandbox" {
            africastalking::SANDBOX_BASE_URL
        } else {
            africastalking::LIVE_BASE_URL
        }
        .to_owned(),
        username: s.username,
        api_key: k.api_key,
        sender_id: s.sender_id,
    }
}

// ---- Effective configuration ------------------------------------------------------

/// The credentials in use, per provider and environment.
#[derive(Debug, Default)]
pub struct ProviderConfigs {
    pub mtn_sandbox: Option<MtnMomoConfig>,
    pub mtn_live: Option<MtnMomoConfig>,
    pub payouts_sandbox: Option<MtnMomoConfig>,
    pub payouts_live: Option<MtnMomoConfig>,
    pub sms_sandbox: Option<AfricasTalkingConfig>,
    pub sms_live: Option<AfricasTalkingConfig>,
    /// Airtel Money collections, from the environment file only for now.
    pub airtel_sandbox: Option<AirtelMoneyConfig>,
    pub airtel_live: Option<AirtelMoneyConfig>,
}

impl ProviderConfigs {
    /// Credentials from the environment file only.
    pub fn from_env() -> Self {
        let mut out = Self::default();
        if let Some(c) = MtnMomoConfig::from_env() {
            if c.target_environment == "sandbox" {
                out.mtn_sandbox = Some(c);
            } else {
                out.mtn_live = Some(c);
            }
        }
        if let Some(c) = MtnMomoConfig::disbursement_from_env() {
            if c.target_environment == "sandbox" {
                out.payouts_sandbox = Some(c);
            } else {
                out.payouts_live = Some(c);
            }
        }
        if let Some(c) = AirtelMoneyConfig::from_env() {
            if c.is_sandbox() {
                out.airtel_sandbox = Some(c);
            } else {
                out.airtel_live = Some(c);
            }
        }
        if let Some(c) = AfricasTalkingConfig::from_env() {
            if c.is_sandbox() {
                out.sms_sandbox = Some(c);
            } else {
                out.sms_live = Some(c);
            }
        }
        out
    }

    pub fn mtn(&self, environment: Environment) -> Option<&MtnMomoConfig> {
        match environment {
            Environment::Sandbox => self.mtn_sandbox.as_ref(),
            Environment::Live => self.mtn_live.as_ref(),
        }
    }

    pub fn payouts(&self, environment: Environment) -> Option<&MtnMomoConfig> {
        match environment {
            Environment::Sandbox => self.payouts_sandbox.as_ref(),
            Environment::Live => self.payouts_live.as_ref(),
        }
    }

    pub fn sms(&self, environment: Environment) -> Option<&AfricasTalkingConfig> {
        match environment {
            Environment::Sandbox => self.sms_sandbox.as_ref(),
            Environment::Live => self.sms_live.as_ref(),
        }
    }
}

type StoredRow = (CredentialProvider, Environment, Value, Vec<u8>);

/// Environment-file credentials, overridden by every set stored from Control.
/// A stored set that cannot be decrypted leaves its slot empty (and is logged):
/// it never falls back to a different account from the environment file.
pub async fn load(pool: &PgPool, key: &SecretsKey) -> Result<ProviderConfigs> {
    let mut configs = ProviderConfigs::from_env();
    let rows: Vec<StoredRow> = sqlx::query_as(
        "SELECT provider, environment, settings, secrets_sealed FROM provider_credentials",
    )
    .fetch_all(pool)
    .await?;
    for (provider, environment, settings, sealed) in rows {
        match provider {
            CredentialProvider::MtnMomoUg | CredentialProvider::MtnMomoDisbursementUg => {
                let config = serde_json::from_value::<MtnSettings>(settings)
                    .map_err(Error::internal)
                    .and_then(|s| {
                        open_json::<MtnSecrets>(key, provider, environment, &sealed)
                            .map(|k| mtn_config(environment, s, k))
                    });
                if let Err(err) = &config {
                    tracing::error!(error = ?err, %environment, "stored MTN credentials could not be read; check SECRETS_ENCRYPTION_KEY");
                }
                let slot = match (provider, environment) {
                    (CredentialProvider::MtnMomoUg, Environment::Sandbox) => {
                        &mut configs.mtn_sandbox
                    }
                    (CredentialProvider::MtnMomoUg, Environment::Live) => &mut configs.mtn_live,
                    (_, Environment::Sandbox) => &mut configs.payouts_sandbox,
                    (_, Environment::Live) => &mut configs.payouts_live,
                };
                *slot = config.ok();
            }
            CredentialProvider::AirtelMoneyUg => {
                let config = serde_json::from_value::<AirtelSettings>(settings)
                    .map_err(Error::internal)
                    .and_then(|s| {
                        open_json::<AirtelSecrets>(key, provider, environment, &sealed)
                            .map(|k| airtel_config(environment, s, k))
                    });
                if let Err(err) = &config {
                    tracing::error!(error = ?err, %environment, "stored Airtel credentials could not be read; check SECRETS_ENCRYPTION_KEY");
                }
                let slot = match environment {
                    Environment::Sandbox => &mut configs.airtel_sandbox,
                    Environment::Live => &mut configs.airtel_live,
                };
                *slot = config.ok();
            }
            CredentialProvider::AfricasTalking => {
                let config = serde_json::from_value::<AtSettings>(settings)
                    .map_err(Error::internal)
                    .and_then(|s| {
                        open_json::<AtSecrets>(key, provider, environment, &sealed)
                            .map(|k| at_config(s, k))
                    });
                if let Err(err) = &config {
                    tracing::error!(error = ?err, %environment, "stored Africa's Talking credentials could not be read; check SECRETS_ENCRYPTION_KEY");
                }
                let slot = match environment {
                    Environment::Sandbox => &mut configs.sms_sandbox,
                    Environment::Live => &mut configs.sms_live,
                };
                *slot = config.ok();
            }
        }
    }
    Ok(configs)
}

/// Changes whenever a stored set is saved or removed.
async fn fingerprint(pool: &PgPool) -> Result<String> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(string_agg(provider || ':' || environment || ':' || version, ','
                ORDER BY provider, environment), '')
           FROM provider_credentials",
    )
    .fetch_one(pool)
    .await?)
}

// ---- Registry ---------------------------------------------------------------------

/// Adapters built from the current credentials.
#[derive(Default)]
pub struct Snapshot {
    pub payments: Arc<Providers>,
    pub sms_sandbox: Option<Arc<dyn SmsSender>>,
    pub sms_live: Option<Arc<dyn SmsSender>>,
    pub payouts_sandbox: Option<Arc<dyn PayoutProvider>>,
    pub payouts_live: Option<Arc<dyn PayoutProvider>>,
    pub airtel_payouts_sandbox: Option<Arc<dyn PayoutProvider>>,
    pub airtel_payouts_live: Option<Arc<dyn PayoutProvider>>,
}

impl Snapshot {
    /// MTN's payout (Disbursement) adapter for an environment, if configured.
    pub fn payouts(&self, environment: Environment) -> Option<Arc<dyn PayoutProvider>> {
        match environment {
            Environment::Sandbox => self.payouts_sandbox.clone(),
            Environment::Live => self.payouts_live.clone(),
        }
    }

    /// The payout adapter for an environment and network, if configured.
    pub fn payouts_for(
        &self,
        environment: Environment,
        provider: ProviderId,
    ) -> Option<Arc<dyn PayoutProvider>> {
        match (provider, environment) {
            (ProviderId::MtnMomoUg, e) => self.payouts(e),
            (ProviderId::AirtelMoneyUg, Environment::Sandbox) => {
                self.airtel_payouts_sandbox.clone()
            }
            (ProviderId::AirtelMoneyUg, Environment::Live) => self.airtel_payouts_live.clone(),
        }
    }
}

impl Snapshot {
    fn build(configs: ProviderConfigs) -> Self {
        let mut payments = Providers::default();
        if let Some(c) = configs.mtn_sandbox {
            payments.register(Environment::Sandbox, Arc::new(MtnMomoAdapter::new(c)));
        }
        if let Some(c) = configs.mtn_live {
            payments.register(Environment::Live, Arc::new(MtnMomoAdapter::new(c)));
        }
        // One Airtel adapter serves collections and transfers.
        let airtel_sandbox = configs
            .airtel_sandbox
            .map(|c| Arc::new(AirtelMoneyAdapter::new(c)));
        let airtel_live = configs
            .airtel_live
            .map(|c| Arc::new(AirtelMoneyAdapter::new(c)));
        if let Some(a) = &airtel_sandbox {
            payments.register(Environment::Sandbox, a.clone());
        }
        if let Some(a) = &airtel_live {
            payments.register(Environment::Live, a.clone());
        }
        let payout =
            |c: MtnMomoConfig| Arc::new(MtnMomoAdapter::disbursement(c)) as Arc<dyn PayoutProvider>;
        let sms =
            |c: AfricasTalkingConfig| Arc::new(AfricasTalkingSms::new(c)) as Arc<dyn SmsSender>;
        Self {
            payments: Arc::new(payments),
            sms_sandbox: configs.sms_sandbox.map(sms),
            sms_live: configs.sms_live.map(sms),
            payouts_sandbox: configs.payouts_sandbox.map(payout),
            payouts_live: configs.payouts_live.map(payout),
            airtel_payouts_sandbox: airtel_sandbox.map(|a| a as Arc<dyn PayoutProvider>),
            airtel_payouts_live: airtel_live.map(|a| a as Arc<dyn PayoutProvider>),
        }
    }
}

struct Current {
    fingerprint: Option<String>,
    snapshot: Arc<Snapshot>,
}

/// The adapters in use, rebuilt when credentials change.
pub struct ProviderRegistry {
    /// `None` for a fixed registry (tests): [`ProviderRegistry::refresh`] does nothing.
    key: Option<SecretsKey>,
    current: RwLock<Current>,
}

impl ProviderRegistry {
    /// Starts empty; call [`ProviderRegistry::refresh`] before use.
    pub fn new(key: SecretsKey) -> Self {
        Self {
            key: Some(key),
            current: RwLock::new(Current {
                fingerprint: None,
                snapshot: Arc::new(Snapshot::default()),
            }),
        }
    }

    /// Always these adapters, whatever is stored (tests).
    pub fn fixed(payments: Providers) -> Self {
        Self::fixed_with(Snapshot {
            payments: Arc::new(payments),
            ..Snapshot::default()
        })
    }

    pub fn fixed_with(snapshot: Snapshot) -> Self {
        Self {
            key: None,
            current: RwLock::new(Current {
                fingerprint: None,
                snapshot: Arc::new(snapshot),
            }),
        }
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        let current = self.current.read().unwrap_or_else(|e| e.into_inner());
        current.snapshot.clone()
    }

    /// The payment adapters in use.
    pub fn payments(&self) -> Arc<Providers> {
        self.snapshot().payments.clone()
    }

    /// Rebuilds the adapters if stored credentials changed since the last call.
    /// Returns whether it rebuilt them.
    pub async fn refresh(&self, pool: &PgPool) -> Result<bool> {
        let Some(key) = &self.key else {
            return Ok(false);
        };
        let latest = fingerprint(pool).await?;
        {
            let current = self.current.read().unwrap_or_else(|e| e.into_inner());
            if current.fingerprint.as_deref() == Some(latest.as_str()) {
                return Ok(false);
            }
        }
        let snapshot = Arc::new(Snapshot::build(load(pool, key).await?));
        let mut current = self.current.write().unwrap_or_else(|e| e.into_inner());
        *current = Current {
            fingerprint: Some(latest),
            snapshot,
        };
        Ok(true)
    }
}

// ---- Control: save, remove, test --------------------------------------------------

fn clean(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

fn text_field(field: &'static str, value: Option<String>, max: usize) -> Result<Option<String>> {
    match clean(value) {
        Some(v) if v.chars().count() > max => Err(Error::validation(
            field,
            format!("must be at most {max} characters"),
        )),
        Some(v) if v.chars().any(char::is_control) => Err(Error::validation(
            field,
            "must not contain control characters",
        )),
        other => Ok(other),
    }
}

fn not_for(provider: &str, fields: &[(&'static str, &Option<String>)]) -> Result<()> {
    match fields.iter().find(|(_, v)| clean((*v).clone()).is_some()) {
        Some((field, _)) => Err(Error::validation(
            *field,
            format!("is not used by {provider}"),
        )),
        None => Ok(()),
    }
}

/// Stores the settings and sealed secrets for one provider and environment.
/// Returns which fields changed (names only).
#[allow(clippy::too_many_arguments)]
pub async fn save(
    pool: &PgPool,
    key: &SecretsKey,
    staff_id: Uuid,
    provider: CredentialProvider,
    environment: Environment,
    input: SaveCredentialsInput,
    ctx: &RequestContext,
) -> Result<Vec<&'static str>> {
    let mut tx = pool.begin().await?;
    let existing: Option<(Value, Vec<u8>)> = sqlx::query_as(
        "SELECT settings, secrets_sealed FROM provider_credentials
          WHERE provider = $1 AND environment = $2 FOR UPDATE",
    )
    .bind(provider)
    .bind(environment)
    .fetch_optional(&mut *tx)
    .await?;
    let mut changed = Vec::new();
    let (settings, sealed) = match provider {
        CredentialProvider::MtnMomoUg | CredentialProvider::MtnMomoDisbursementUg => {
            not_for(
                "MTN MoMo",
                &[
                    ("username", &input.username),
                    ("sender_id", &input.sender_id),
                    ("client_id", &input.client_id),
                    ("client_secret", &input.client_secret),
                    ("disbursement_pin", &input.disbursement_pin),
                ],
            )?;
            let api_user = text_field("api_user", input.api_user, 100)?
                .ok_or_else(|| Error::validation("api_user", "is required"))?;
            let target = text_field("target_environment", input.target_environment, 40)?
                .ok_or_else(|| Error::validation("target_environment", "is required"))?;
            let target_ok = match environment {
                Environment::Sandbox => target == "sandbox",
                Environment::Live => {
                    target != "sandbox" && target.chars().all(|c| c.is_ascii_lowercase())
                }
            };
            if !target_ok {
                return Err(Error::validation(
                    "target_environment",
                    match environment {
                        Environment::Sandbox => "must be sandbox for the test environment",
                        Environment::Live => {
                            "must be MTN's market name in lowercase letters, e.g. mtnuganda"
                        }
                    },
                ));
            }
            let callback_url = text_field("callback_url", input.callback_url, 500)?;
            if let Some(url) = &callback_url
                && !url.starts_with("https://")
            {
                return Err(Error::validation("callback_url", "must be an https URL"));
            }
            let old = existing
                .as_ref()
                .map(|(s, k)| {
                    Ok::<_, Error>((
                        serde_json::from_value::<MtnSettings>(s.clone())
                            .map_err(Error::internal)?,
                        open_json::<MtnSecrets>(key, provider, environment, k)?,
                    ))
                })
                .transpose()?;
            let subscription_key = text_field("subscription_key", input.subscription_key, 200)?;
            let api_key = text_field("api_key", input.api_key, 200)?;
            let secrets = MtnSecrets {
                subscription_key: match (subscription_key, &old) {
                    (Some(v), _) => v,
                    (None, Some((_, k))) => k.subscription_key.clone(),
                    (None, None) => {
                        return Err(Error::validation("subscription_key", "is required"));
                    }
                },
                api_key: match (api_key, &old) {
                    (Some(v), _) => v,
                    (None, Some((_, k))) => k.api_key.clone(),
                    (None, None) => return Err(Error::validation("api_key", "is required")),
                },
            };
            let settings = MtnSettings {
                api_user,
                target_environment: target,
                callback_url,
            };
            match &old {
                Some((s, k)) => {
                    for (name, differs) in [
                        ("api_user", s.api_user != settings.api_user),
                        (
                            "target_environment",
                            s.target_environment != settings.target_environment,
                        ),
                        ("callback_url", s.callback_url != settings.callback_url),
                        (
                            "subscription_key",
                            k.subscription_key != secrets.subscription_key,
                        ),
                        ("api_key", k.api_key != secrets.api_key),
                    ] {
                        if differs {
                            changed.push(name);
                        }
                    }
                }
                None => changed.extend([
                    "api_user",
                    "target_environment",
                    "subscription_key",
                    "api_key",
                ]),
            }
            (
                serde_json::to_value(&settings).map_err(Error::internal)?,
                seal_json(key, provider, environment, &secrets)?,
            )
        }
        CredentialProvider::AirtelMoneyUg => {
            not_for(
                "Airtel Money",
                &[
                    ("api_user", &input.api_user),
                    ("target_environment", &input.target_environment),
                    ("callback_url", &input.callback_url),
                    ("subscription_key", &input.subscription_key),
                    ("api_key", &input.api_key),
                    ("username", &input.username),
                    ("sender_id", &input.sender_id),
                ],
            )?;
            let pin = text_field("disbursement_pin", input.disbursement_pin, 4)?;
            if let Some(p) = &pin
                && (p.len() != 4 || !p.chars().all(|c| c.is_ascii_digit()))
            {
                return Err(Error::validation("disbursement_pin", "must be 4 digits"));
            }
            let old = existing
                .as_ref()
                .map(|(s, k)| {
                    Ok::<_, Error>((
                        serde_json::from_value::<AirtelSettings>(s.clone())
                            .map_err(Error::internal)?,
                        open_json::<AirtelSecrets>(key, provider, environment, k)?,
                    ))
                })
                .transpose()?;
            let keep =
                |field: &'static str, new: Option<String>, old: Option<String>| match (new, old) {
                    (Some(v), _) | (None, Some(v)) => Ok(v),
                    (None, None) => Err(Error::validation(field, "is required")),
                };
            let secrets = AirtelSecrets {
                client_id: keep(
                    "client_id",
                    text_field("client_id", input.client_id, 200)?,
                    old.as_ref().map(|(_, k)| k.client_id.clone()),
                )?,
                client_secret: keep(
                    "client_secret",
                    text_field("client_secret", input.client_secret, 200)?,
                    old.as_ref().map(|(_, k)| k.client_secret.clone()),
                )?,
                disbursement_pin: pin
                    .or_else(|| old.as_ref().and_then(|(_, k)| k.disbursement_pin.clone())),
            };
            let settings = AirtelSettings {
                message_signing: input.message_signing.unwrap_or(false),
            };
            match &old {
                Some((s, k)) => {
                    for (name, differs) in [
                        (
                            "message_signing",
                            s.message_signing != settings.message_signing,
                        ),
                        ("client_id", k.client_id != secrets.client_id),
                        ("client_secret", k.client_secret != secrets.client_secret),
                        (
                            "disbursement_pin",
                            k.disbursement_pin != secrets.disbursement_pin,
                        ),
                    ] {
                        if differs {
                            changed.push(name);
                        }
                    }
                }
                None => {
                    changed.extend(["client_id", "client_secret", "message_signing"]);
                    if secrets.disbursement_pin.is_some() {
                        changed.push("disbursement_pin");
                    }
                }
            }
            (
                serde_json::to_value(&settings).map_err(Error::internal)?,
                seal_json(key, provider, environment, &secrets)?,
            )
        }
        CredentialProvider::AfricasTalking => {
            not_for(
                "Africa's Talking",
                &[
                    ("api_user", &input.api_user),
                    ("target_environment", &input.target_environment),
                    ("callback_url", &input.callback_url),
                    ("subscription_key", &input.subscription_key),
                    ("client_id", &input.client_id),
                    ("client_secret", &input.client_secret),
                    ("disbursement_pin", &input.disbursement_pin),
                ],
            )?;
            let username = text_field("username", input.username, 100)?
                .ok_or_else(|| Error::validation("username", "is required"))?;
            let username_ok = match environment {
                Environment::Sandbox => username == "sandbox",
                Environment::Live => username != "sandbox",
            };
            if !username_ok {
                return Err(Error::validation(
                    "username",
                    match environment {
                        Environment::Sandbox => "must be sandbox for the test environment",
                        Environment::Live => "use your live app's username, not sandbox",
                    },
                ));
            }
            let sender_id = text_field("sender_id", input.sender_id, 11)?;
            if let Some(s) = &sender_id
                && !s.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ')
            {
                return Err(Error::validation(
                    "sender_id",
                    "may only contain letters, digits and spaces",
                ));
            }
            let old = existing
                .as_ref()
                .map(|(s, k)| {
                    Ok::<_, Error>((
                        serde_json::from_value::<AtSettings>(s.clone()).map_err(Error::internal)?,
                        open_json::<AtSecrets>(key, provider, environment, k)?,
                    ))
                })
                .transpose()?;
            let secrets = AtSecrets {
                api_key: match (text_field("api_key", input.api_key, 200)?, &old) {
                    (Some(v), _) => v,
                    (None, Some((_, k))) => k.api_key.clone(),
                    (None, None) => return Err(Error::validation("api_key", "is required")),
                },
            };
            let settings = AtSettings {
                username,
                sender_id,
            };
            match &old {
                Some((s, k)) => {
                    for (name, differs) in [
                        ("username", s.username != settings.username),
                        ("sender_id", s.sender_id != settings.sender_id),
                        ("api_key", k.api_key != secrets.api_key),
                    ] {
                        if differs {
                            changed.push(name);
                        }
                    }
                }
                None => changed.extend(["username", "api_key"]),
            }
            (
                serde_json::to_value(&settings).map_err(Error::internal)?,
                seal_json(key, provider, environment, &secrets)?,
            )
        }
    };
    if existing.is_some() && changed.is_empty() {
        return Ok(changed);
    }
    sqlx::query(
        "INSERT INTO provider_credentials (provider, environment, settings, secrets_sealed, updated_by)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (provider, environment) DO UPDATE
            SET settings = EXCLUDED.settings, secrets_sealed = EXCLUDED.secrets_sealed,
                updated_by = EXCLUDED.updated_by, version = provider_credentials.version + 1",
    )
    .bind(provider)
    .bind(environment)
    .bind(&settings)
    .bind(&sealed)
    .bind(staff_id)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::PROVIDER_CREDENTIALS_SAVED)
            .context(ctx)
            .metadata(json!({
                "provider": provider,
                "environment": environment,
                // Field names only, never values.
                "changed": changed,
            })),
    )
    .await?;
    tx.commit().await?;
    Ok(changed)
}

/// Deletes the stored set; the environment file's credentials (if any) apply again.
pub async fn remove(
    pool: &PgPool,
    staff_id: Uuid,
    provider: CredentialProvider,
    environment: Environment,
    ctx: &RequestContext,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let deleted =
        sqlx::query("DELETE FROM provider_credentials WHERE provider = $1 AND environment = $2")
            .bind(provider)
            .bind(environment)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if deleted == 0 {
        return Err(Error::NotFound("stored credentials"));
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::PROVIDER_CREDENTIALS_REMOVED)
            .context(ctx)
            .metadata(json!({ "provider": provider, "environment": environment })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Asks the provider whether the credentials in use work. Moves no money and
/// sends no message.
pub async fn check(
    pool: &PgPool,
    key: &SecretsKey,
    provider: CredentialProvider,
    environment: Environment,
) -> Result<ConnectionCheck> {
    let configs = load(pool, key).await?;
    let not_configured = || {
        Error::PreconditionFailed("no credentials are set for this provider and environment".into())
    };
    let result = match provider {
        CredentialProvider::MtnMomoUg => {
            let config = configs
                .mtn(environment)
                .cloned()
                .ok_or_else(not_configured)?;
            MtnMomoAdapter::new(config)
                .check_credentials()
                .await
                .map(|()| "MTN issued an access token.".to_owned())
                .map_err(|e| e.to_string())
        }
        CredentialProvider::MtnMomoDisbursementUg => {
            let config = configs
                .payouts(environment)
                .cloned()
                .ok_or_else(not_configured)?;
            MtnMomoAdapter::disbursement(config)
                .balance()
                .await
                .map(|b| {
                    format!(
                        "MTN issued an access token. Payout account balance: {} {}.",
                        b.available, b.currency
                    )
                })
                .map_err(|e| e.to_string())
        }
        CredentialProvider::AirtelMoneyUg => {
            let config = match environment {
                Environment::Sandbox => configs.airtel_sandbox.clone(),
                Environment::Live => configs.airtel_live.clone(),
            }
            .ok_or_else(not_configured)?;
            AirtelMoneyAdapter::new(config)
                .check_credentials()
                .await
                .map(|()| "Airtel issued an access token.".to_owned())
                .map_err(|e| e.to_string())
        }
        CredentialProvider::AfricasTalking => {
            let config = configs
                .sms(environment)
                .cloned()
                .ok_or_else(not_configured)?;
            AfricasTalkingSms::new(config)
                .check_credentials()
                .await
                .map(|()| "Africa's Talking accepted the username and API key.".to_owned())
                .map_err(|e| e.to_string())
        }
    };
    Ok(match result {
        Ok(message) => ConnectionCheck { ok: true, message },
        Err(message) => ConnectionCheck { ok: false, message },
    })
}

/// A stored set as shown in Control: settings, never secrets.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StoredSummary {
    pub provider: CredentialProvider,
    pub environment: Environment,
    pub settings: Value,
    pub updated_at: DateTime<Utc>,
    pub updated_by: String,
}

pub async fn stored(pool: &PgPool) -> Result<Vec<StoredSummary>> {
    Ok(sqlx::query_as(
        "SELECT c.provider, c.environment, c.settings, c.updated_at, u.email AS updated_by
           FROM provider_credentials c JOIN users u ON u.id = c.updated_by",
    )
    .fetch_all(pool)
    .await?)
}
