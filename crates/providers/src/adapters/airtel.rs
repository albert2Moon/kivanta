//! Airtel Money Uganda (Airtel Africa Open API: Collection v2, Disbursement v2,
//! KYC and Account). Reference: `docs/providers/airtel.md`.
//!
//! One client id and secret cover every product, so one [`AirtelMoneyAdapter`]
//! serves collections and transfers.
//!
//! Collection:
//! - `request_collection` calls `POST /merchant/v2/payments/` with Kivanta's
//!   reference as `transaction.id`. The payer gets a USSD prompt.
//! - `collection_status` calls `GET /standard/v1/payments/{id}`; it is the only
//!   source of a final outcome (`TS` success; `TF` or `TE` failed; `TIP` or `TA`
//!   still pending).
//! - Callbacks are treated like MTN's: `verify_callback` only extracts the
//!   reference and returns [`ProviderOutcome::Unknown`], so the engine confirms
//!   with a status query before changing a payment.
//!
//! Disbursement:
//! - `transfer` calls `POST /standard/v2/disbursements/` (type `B2C`) with the
//!   wallet PIN encrypted by Airtel's RSA key. Airtel refuses a repeated
//!   `transaction.id`, so a resend never pays twice.
//! - `transfer_status` calls `GET /standard/v2/disbursements/{id}`.
//!
//! Numbers are sent without the country code (`752604392`).

use std::time::{Duration, Instant};

use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use rand::RngCore;
use reqwest::{Client, StatusCode};
use rsa::{Pkcs1v15Encrypt, RsaPublicKey, pkcs8::DecodePublicKey};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::{
    AccountBalance, AccountHolder, CollectionAccepted, CollectionRequest, MobileMoneyProvider,
    Msisdn, PayoutProvider, ProviderError, ProviderId, ProviderOutcome, TransferAccepted,
    TransferRequest, VerifiedCallback,
};

pub const SANDBOX_BASE_URL: &str = "https://openapiuat.airtel.ug";
pub const LIVE_BASE_URL: &str = "https://openapi.airtel.ug";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Airtel's RSA key is re-read at least this often (it carries a `valid_upto`).
const KEY_LIFETIME: Duration = Duration::from_secs(60 * 60);
/// Disbursements to a person's wallet.
const TRANSFER_TYPE: &str = "B2C";

/// Credentials and settings. Secrets are never printed by `Debug`.
#[derive(Clone)]
pub struct AirtelMoneyConfig {
    pub base_url: String,
    pub client_id: String,
    pub client_secret: String,
    /// The disbursement wallet's 4-digit PIN; transfers are refused without it.
    pub disbursement_pin: Option<String>,
    /// Sign collection requests (`x-signature`, `x-key`). Must match the
    /// "message signing" switch in the Airtel app's security settings.
    pub message_signing: bool,
}

impl std::fmt::Debug for AirtelMoneyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AirtelMoneyConfig")
            .field("base_url", &self.base_url)
            .field("message_signing", &self.message_signing)
            .finish_non_exhaustive()
    }
}

impl AirtelMoneyConfig {
    /// Reads `AIRTEL_*` variables. Returns `None` when Airtel is not configured.
    pub fn from_env() -> Option<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Some(Self {
            base_url: var("AIRTEL_BASE_URL").unwrap_or_else(|| SANDBOX_BASE_URL.to_owned()),
            client_id: var("AIRTEL_CLIENT_ID")?,
            client_secret: var("AIRTEL_CLIENT_SECRET")?,
            disbursement_pin: var("AIRTEL_DISBURSEMENT_PIN"),
            message_signing: var("AIRTEL_MESSAGE_SIGNING").is_some_and(|v| v == "true"),
        })
    }

    pub fn is_sandbox(&self) -> bool {
        self.base_url.contains("openapiuat") || !self.base_url.starts_with("https://openapi.")
    }
}

#[derive(Debug)]
pub struct AirtelMoneyAdapter {
    config: AirtelMoneyConfig,
    http: Client,
    token: Mutex<Option<(String, Instant)>>,
    key: Mutex<Option<(RsaPublicKey, Instant)>>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    /// A string in Airtel's responses ("180"); a number is accepted too.
    expires_in: Value,
}

#[derive(Deserialize, Default)]
struct Status {
    #[serde(default)]
    response_code: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Deserialize, Default)]
struct Transaction {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    airtel_money_id: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Deserialize, Default)]
struct TxData {
    #[serde(default)]
    transaction: Transaction,
}

#[derive(Deserialize, Default)]
struct Envelope<T> {
    #[serde(default = "Option::default")]
    data: Option<T>,
    #[serde(default)]
    status: Status,
}

#[derive(Deserialize)]
struct KeyData {
    key: String,
}

#[derive(Deserialize, Default)]
struct UserData {
    #[serde(default)]
    first_name: Option<String>,
    #[serde(default)]
    last_name: Option<String>,
    #[serde(default)]
    is_barred: bool,
}

#[derive(Deserialize)]
struct BalanceData {
    balance: String,
    currency: String,
}

#[derive(Deserialize)]
struct CallbackBody {
    transaction: CallbackTransaction,
}

#[derive(Deserialize)]
struct CallbackTransaction {
    id: String,
}

fn transport(e: reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        ProviderError::Timeout
    } else {
        // Never include the URL or headers: they may carry credentials.
        ProviderError::Transport(e.without_url().to_string())
    }
}

/// `256752604392` -> `752604392`.
fn national(msisdn: &Msisdn) -> &str {
    msisdn
        .as_str()
        .strip_prefix("256")
        .unwrap_or(msisdn.as_str())
}

/// Collection codes that mean Airtel refused the payment request outright.
const COLLECTION_REFUSED: &[&str] = &[
    "DP00800001002",
    "DP00800001003",
    "DP00800001004",
    "DP00800001007",
    "DP00800001008",
    "DP00800001009",
    "DP00800001010",
    "DP00800001026",
];

/// Disbursement codes that mean nothing was sent.
const TRANSFER_REFUSED: &[&str] = &[
    "DP00900001003",
    "DP00900001004",
    "DP00900001005",
    "DP00900001007",
    "DP00900001009",
    "DP00900001010",
    "DP00900001012",
    "DP00900001013",
    "DP00900001016",
];

fn outcome(tx: Transaction, reference: &str) -> ProviderOutcome {
    match tx.status.as_deref() {
        Some("TS") => ProviderOutcome::Successful {
            provider_reference: tx.airtel_money_id.unwrap_or_else(|| reference.to_owned()),
        },
        Some(code @ ("TF" | "TE")) => ProviderOutcome::Failed {
            reason: tx
                .message
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| if code == "TE" { "expired" } else { "failed" }.to_owned()),
        },
        Some("TIP" | "TA") => ProviderOutcome::Pending,
        _ => ProviderOutcome::Unknown,
    }
}

/// `AES-256-CBC` with PKCS#7 padding (Airtel's "PKCS5Padding"), base64.
fn aes_encrypt(key: &[u8; 32], iv: &[u8; 16], plain: &[u8]) -> String {
    let cipher = cbc::Encryptor::<aes::Aes256>::new(key.into(), iv.into());
    STANDARD.encode(cipher.encrypt_padded_vec_mut::<Pkcs7>(plain))
}

fn rsa_encrypt(key: &RsaPublicKey, plain: &[u8]) -> Result<String, ProviderError> {
    key.encrypt(&mut rand::thread_rng(), Pkcs1v15Encrypt, plain)
        .map(|c| STANDARD.encode(c))
        .map_err(|_| ProviderError::Transport("could not encrypt with Airtel's key".into()))
}

/// Airtel's message signing: `(x-signature, x-key)` for `body`.
pub fn sign(key: &RsaPublicKey, body: &[u8]) -> Result<(String, String), ProviderError> {
    let mut aes_key = [0u8; 32];
    let mut iv = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut aes_key);
    rand::thread_rng().fill_bytes(&mut iv);
    let signature = aes_encrypt(&aes_key, &iv, body);
    let pair = format!("{}:{}", STANDARD.encode(aes_key), STANDARD.encode(iv));
    Ok((signature, rsa_encrypt(key, pair.as_bytes())?))
}

/// Reads Airtel's base64 X.509 public key.
pub fn parse_public_key(base64_der: &str) -> Result<RsaPublicKey, ProviderError> {
    let der = STANDARD
        .decode(base64_der.trim())
        .map_err(|_| ProviderError::Transport("Airtel's encryption key is not base64".into()))?;
    RsaPublicKey::from_public_key_der(&der)
        .map_err(|_| ProviderError::Transport("Airtel's encryption key could not be read".into()))
}

impl AirtelMoneyAdapter {
    pub fn new(config: AirtelMoneyConfig) -> Self {
        let http = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("kivanta/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            config,
            http,
            token: Mutex::new(None),
            key: Mutex::new(None),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.config.base_url.trim_end_matches('/'))
    }

    /// Returns a cached bearer token, fetching a new one shortly before expiry.
    async fn access_token(&self, force: bool) -> Result<String, ProviderError> {
        let mut cached = self.token.lock().await;
        if !force
            && let Some((token, valid_until)) = cached.as_ref()
            && Instant::now() < *valid_until
        {
            return Ok(token.clone());
        }
        let res = self
            .http
            .post(self.url("/auth/oauth2/token"))
            .header("Accept", "*/*")
            .json(&json!({
                "client_id": self.config.client_id,
                "client_secret": self.config.client_secret,
                "grant_type": "client_credentials",
            }))
            .send()
            .await
            .map_err(transport)?;
        if !res.status().is_success() {
            return Err(ProviderError::Rejected {
                code: format!("token_{}", res.status().as_u16()),
                message: "Airtel refused the client id and secret".into(),
            });
        }
        let body: TokenResponse = res.json().await.map_err(transport)?;
        let seconds = match &body.expires_in {
            Value::String(s) => s.trim().parse::<u64>().unwrap_or(180),
            Value::Number(n) => n.as_u64().unwrap_or(180),
            _ => 180,
        };
        // Refresh a little early; Airtel's tokens are short-lived (180 s).
        let lifetime = Duration::from_secs(seconds.saturating_sub(20).max(1));
        *cached = Some((body.access_token.clone(), Instant::now() + lifetime));
        Ok(body.access_token)
    }

    /// Asks Airtel for a fresh token: proves the client id and secret work.
    /// Moves no money.
    pub async fn check_credentials(&self) -> Result<(), ProviderError> {
        self.access_token(true).await.map(|_| ())
    }

    fn with_headers(&self, req: reqwest::RequestBuilder, token: &str) -> reqwest::RequestBuilder {
        req.bearer_auth(token)
            .header("Accept", "*/*")
            .header("X-Country", "UG")
            .header("X-Currency", "UGX")
    }

    /// Sends a request with a bearer token; on 401 refreshes the token once and retries.
    async fn send(
        &self,
        build: impl Fn(&str) -> reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, ProviderError> {
        let token = self.access_token(false).await?;
        let res = build(&token).send().await.map_err(transport)?;
        if res.status() != StatusCode::UNAUTHORIZED {
            return Ok(res);
        }
        let token = self.access_token(true).await?;
        build(&token).send().await.map_err(transport)
    }

    /// Airtel's RSA public key, cached for an hour.
    async fn public_key(&self) -> Result<RsaPublicKey, ProviderError> {
        let mut cached = self.key.lock().await;
        if let Some((key, until)) = cached.as_ref()
            && Instant::now() < *until
        {
            return Ok(key.clone());
        }
        let res = self
            .send(|t| self.with_headers(self.http.get(self.url("/v1/rsa/encryption-keys")), t))
            .await?;
        if !res.status().is_success() {
            return Err(Self::rejected(res).await);
        }
        let body: Envelope<KeyData> = res.json().await.map_err(transport)?;
        let data = body
            .data
            .ok_or_else(|| ProviderError::Transport("Airtel returned no encryption key".into()))?;
        let key = parse_public_key(&data.key)?;
        *cached = Some((key.clone(), Instant::now() + KEY_LIFETIME));
        Ok(key)
    }

    async fn rejected(res: reqwest::Response) -> ProviderError {
        let status = res.status();
        if status.is_server_error() {
            return ProviderError::Transport(format!("Airtel returned {}", status.as_u16()));
        }
        let body: Envelope<Value> = res.json().await.unwrap_or_default();
        ProviderError::Rejected {
            code: body
                .status
                .response_code
                .unwrap_or_else(|| format!("http_{}", status.as_u16())),
            message: body.status.message.unwrap_or_default(),
        }
    }

    async fn post_json(
        &self,
        path: &str,
        body: &Value,
        signed: bool,
    ) -> Result<reqwest::Response, ProviderError> {
        let bytes =
            serde_json::to_vec(body).map_err(|e| ProviderError::Transport(e.to_string()))?;
        let signature = if signed {
            Some(sign(&self.public_key().await?, &bytes)?)
        } else {
            None
        };
        self.send(|t| {
            let mut req = self
                .with_headers(self.http.post(self.url(path)), t)
                .header("Content-Type", "application/json")
                .body(bytes.clone());
            if let Some((sig, key)) = &signature {
                req = req.header("x-signature", sig).header("x-key", key);
            }
            req
        })
        .await
    }
}

#[async_trait]
impl MobileMoneyProvider for AirtelMoneyAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::AirtelMoneyUg
    }

    async fn request_collection(
        &self,
        request: &CollectionRequest,
    ) -> Result<CollectionAccepted, ProviderError> {
        let body = json!({
            "reference": request.description.chars().take(64).collect::<String>(),
            "subscriber": { "country": "UG", "currency": "UGX", "msisdn": national(&request.payer) },
            "transaction": {
                "amount": request.amount.amount_minor,
                "country": "UG",
                "currency": "UGX",
                "id": request.reference,
            },
        });
        let res = self
            .post_json("/merchant/v2/payments/", &body, self.config.message_signing)
            .await?;
        if res.status().is_server_error() {
            // Unknown whether Airtel has it: the status query decides.
            return Err(ProviderError::Transport(format!(
                "Airtel returned {}",
                res.status().as_u16()
            )));
        }
        if !res.status().is_success() {
            return Err(Self::rejected(res).await);
        }
        let body: Envelope<TxData> = res.json().await.map_err(transport)?;
        let code = body.status.response_code.unwrap_or_default();
        let failed = body
            .data
            .as_ref()
            .and_then(|d| d.transaction.status.as_deref())
            .is_some_and(|s| s == "TF");
        if COLLECTION_REFUSED.contains(&code.as_str()) || failed {
            return Err(ProviderError::Rejected {
                code,
                message: body.status.message.unwrap_or_default(),
            });
        }
        Ok(CollectionAccepted {
            provider_reference: request.reference.clone(),
        })
    }

    async fn collection_status(&self, reference: &str) -> Result<ProviderOutcome, ProviderError> {
        let res = self
            .send(|t| {
                self.with_headers(
                    self.http
                        .get(self.url(&format!("/standard/v1/payments/{reference}"))),
                    t,
                )
            })
            .await?;
        if res.status() == StatusCode::NOT_FOUND {
            return Ok(ProviderOutcome::Unknown);
        }
        if !res.status().is_success() {
            return Err(Self::rejected(res).await);
        }
        let body: Envelope<TxData> = res.json().await.map_err(transport)?;
        if body.status.response_code.as_deref() == Some("DP00800001025") {
            return Ok(ProviderOutcome::Unknown);
        }
        Ok(outcome(
            body.data.unwrap_or_default().transaction,
            reference,
        ))
    }

    fn verify_callback(
        &self,
        _headers: &http::HeaderMap,
        body: &[u8],
    ) -> Result<VerifiedCallback, ProviderError> {
        let parsed: CallbackBody =
            serde_json::from_slice(body).map_err(|_| ProviderError::InvalidCallback)?;
        Ok(VerifiedCallback {
            reference: parsed.transaction.id,
            // Never trusted: the engine asks Airtel for the status.
            outcome: ProviderOutcome::Unknown,
        })
    }

    async fn account_holder(
        &self,
        msisdn: &Msisdn,
    ) -> Result<Option<AccountHolder>, ProviderError> {
        let number = national(msisdn).to_owned();
        let res = self
            .send(|t| {
                self.with_headers(
                    self.http
                        .get(self.url(&format!("/standard/v1/users/{number}"))),
                    t,
                )
            })
            .await?;
        if res.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            return Err(Self::rejected(res).await);
        }
        let body: Envelope<UserData> = res.json().await.map_err(transport)?;
        match body.status.response_code.as_deref() {
            Some("DP02200000002") => return Ok(None),
            Some("DP02200000000") => {
                return Err(ProviderError::Rejected {
                    code: "DP02200000000".into(),
                    message: body.status.message.unwrap_or_default(),
                });
            }
            _ => {}
        }
        let Some(user) = body.data else {
            return Ok(None);
        };
        if user.is_barred {
            return Ok(None);
        }
        let name = [user.first_name, user.last_name]
            .into_iter()
            .flatten()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        Ok((!name.is_empty()).then_some(AccountHolder { name }))
    }
}

#[async_trait]
impl PayoutProvider for AirtelMoneyAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::AirtelMoneyUg
    }

    async fn transfer(&self, request: &TransferRequest) -> Result<TransferAccepted, ProviderError> {
        let pin =
            self.config
                .disbursement_pin
                .as_deref()
                .ok_or_else(|| ProviderError::Rejected {
                    code: "pin_missing".into(),
                    message: "the Airtel disbursement PIN is not set".into(),
                })?;
        let pin = rsa_encrypt(&self.public_key().await?, pin.as_bytes())?;
        let body = json!({
            "payee": { "currency": "UGX", "msisdn": national(&request.payee) },
            "reference": request.note.chars().take(64).collect::<String>(),
            "pin": pin,
            "transaction": {
                "amount": request.amount.amount_minor,
                "id": request.reference,
                "type": TRANSFER_TYPE,
            },
        });
        let res = self
            .post_json("/standard/v2/disbursements/", &body, false)
            .await?;
        if res.status().is_server_error() {
            return Err(ProviderError::Transport(format!(
                "Airtel returned {}",
                res.status().as_u16()
            )));
        }
        if !res.status().is_success() {
            let err = Self::rejected(res).await;
            // A duplicate id means Airtel already has this transfer.
            if let ProviderError::Rejected { code, .. } = &err
                && matches!(code.as_str(), "DP00900001017" | "DP00900001011")
            {
                return Ok(TransferAccepted {
                    provider_reference: request.reference.clone(),
                });
            }
            return Err(err);
        }
        let body: Envelope<TxData> = res.json().await.map_err(transport)?;
        let code = body.status.response_code.unwrap_or_default();
        let tx = body.data.unwrap_or_default().transaction;
        if TRANSFER_REFUSED.contains(&code.as_str()) || tx.status.as_deref() == Some("TF") {
            return Err(ProviderError::Rejected {
                code: if code.is_empty() { "TF".into() } else { code },
                message: tx.message.or(body.status.message).unwrap_or_default(),
            });
        }
        Ok(TransferAccepted {
            provider_reference: tx
                .airtel_money_id
                .unwrap_or_else(|| request.reference.clone()),
        })
    }

    async fn transfer_status(&self, reference: &str) -> Result<ProviderOutcome, ProviderError> {
        let res = self
            .send(|t| {
                self.with_headers(
                    self.http.get(self.url(&format!(
                        "/standard/v2/disbursements/{reference}?transactionType={TRANSFER_TYPE}"
                    ))),
                    t,
                )
            })
            .await?;
        if res.status() == StatusCode::NOT_FOUND {
            return Ok(ProviderOutcome::Unknown);
        }
        if !res.status().is_success() {
            return Err(Self::rejected(res).await);
        }
        let body: Envelope<TxData> = res.json().await.map_err(transport)?;
        if body.status.response_code.as_deref() == Some("DP00900001015") {
            return Ok(ProviderOutcome::Unknown);
        }
        Ok(outcome(
            body.data.unwrap_or_default().transaction,
            reference,
        ))
    }

    async fn balance(&self) -> Result<AccountBalance, ProviderError> {
        let res = self
            .send(|t| self.with_headers(self.http.get(self.url("/standard/v2/users/balance")), t))
            .await?;
        if !res.status().is_success() {
            return Err(Self::rejected(res).await);
        }
        let body: Envelope<BalanceData> = res.json().await.map_err(transport)?;
        let data = body
            .data
            .ok_or_else(|| ProviderError::Transport("Airtel returned no balance".into()))?;
        Ok(AccountBalance {
            // "37,600.00" -> "37600.00"
            available: data.balance.replace(',', ""),
            currency: data.currency,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::{RsaPrivateKey, pkcs8::EncodePublicKey};

    #[test]
    fn signing_round_trips_with_the_private_key() {
        use aes::cipher::BlockDecryptMut;
        let private = RsaPrivateKey::new(&mut rand::thread_rng(), 1024).expect("key");
        let public = RsaPublicKey::from(&private);
        let der = public.to_public_key_der().expect("der");
        let parsed = parse_public_key(&STANDARD.encode(der.as_bytes())).expect("parse");
        let body = br#"{"reference":"1234"}"#;
        let (signature, x_key) = sign(&parsed, body).expect("sign");
        // What Airtel does: decrypt key:iv, encrypt the body, compare.
        let pair = private
            .decrypt(Pkcs1v15Encrypt, &STANDARD.decode(x_key).expect("b64"))
            .expect("decrypt");
        let pair = String::from_utf8(pair).expect("utf8");
        let (k, iv) = pair.split_once(':').expect("pair");
        let k: [u8; 32] = STANDARD.decode(k).expect("k").try_into().expect("32");
        let iv: [u8; 16] = STANDARD.decode(iv).expect("iv").try_into().expect("16");
        assert_eq!(aes_encrypt(&k, &iv, body), signature);
        let plain = cbc::Decryptor::<aes::Aes256>::new((&k).into(), (&iv).into())
            .decrypt_padded_vec_mut::<Pkcs7>(&STANDARD.decode(&signature).expect("b64"))
            .expect("decrypt");
        assert_eq!(plain, body);
    }

    #[test]
    fn statuses_map_to_outcomes() {
        let tx = |s: &str| Transaction {
            status: Some(s.into()),
            airtel_money_id: Some("AM1".into()),
            message: None,
        };
        assert_eq!(
            outcome(tx("TS"), "r"),
            ProviderOutcome::Successful {
                provider_reference: "AM1".into()
            }
        );
        assert!(matches!(
            outcome(tx("TF"), "r"),
            ProviderOutcome::Failed { .. }
        ));
        assert!(matches!(
            outcome(tx("TE"), "r"),
            ProviderOutcome::Failed { .. }
        ));
        assert_eq!(outcome(tx("TIP"), "r"), ProviderOutcome::Pending);
        assert_eq!(outcome(tx("TA"), "r"), ProviderOutcome::Pending);
        assert_eq!(outcome(tx("??"), "r"), ProviderOutcome::Unknown);
    }

    #[test]
    fn numbers_go_without_the_country_code() {
        let m = Msisdn::parse_ug("0752604392").expect("valid");
        assert_eq!(national(&m), "752604392");
    }
}
