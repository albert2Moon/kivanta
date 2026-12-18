//! MTN Mobile Money (MoMo Open API, Collection and Disbursement products).
//!
//! Each product has its own subscription key, API user and API key, so one
//! [`MtnMomoAdapter`] serves one product: [`MtnMomoAdapter::new`] for
//! Collection, [`MtnMomoAdapter::disbursement`] for Disbursement (payouts).
//!
//! Disbursement:
//! - `transfer` calls `POST /disbursement/v1_0/transfer` with Kivanta's payout
//!   id as `X-Reference-Id` and `externalId`; `409` means MTN already has it.
//! - `transfer_status` calls `GET /disbursement/v1_0/transfer/{reference}`.
//! - `balance` calls `GET /disbursement/v1_0/account/balance`.
//!
//! Collection:
//!
//! - `request_collection` calls `POST /collection/v1_0/requesttopay`. Kivanta's
//!   reference (a UUID) is sent as both `X-Reference-Id` and `externalId`, so a
//!   retried request is idempotent: MTN answers `409` for a reference it has seen.
//! - `collection_status` calls `GET /collection/v1_0/requesttopay/{reference}`;
//!   it is the only source of a final outcome.
//! - MTN callbacks are **not signed**. `verify_callback` only extracts the
//!   reference and always returns [`ProviderOutcome::Unknown`], so the engine
//!   must confirm with a status query before changing a payment.
//!
//! In the sandbox (`X-Target-Environment: sandbox`) MTN accepts only `EUR`, so
//! the amount is sent with currency `EUR`; no real money moves there.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::{
    AccountBalance, AccountHolder, CollectionAccepted, CollectionRequest, MobileMoneyProvider,
    Msisdn, PayoutProvider, ProviderError, ProviderId, ProviderOutcome, TransferAccepted,
    TransferRequest, VerifiedCallback,
};

pub const SANDBOX_BASE_URL: &str = "https://sandbox.momodeveloper.mtn.com";
/// MTN's production gateway for the MoMo Open API.
pub const LIVE_BASE_URL: &str = "https://proxy.momoapi.mtn.com";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Credentials and settings. Secrets are never printed by `Debug`.
#[derive(Clone)]
pub struct MtnMomoConfig {
    pub base_url: String,
    /// `Ocp-Apim-Subscription-Key` of the Collection product.
    pub subscription_key: String,
    pub api_user: String,
    pub api_key: String,
    /// `sandbox` or the live market name, e.g. `mtnuganda`.
    pub target_environment: String,
    /// Where MTN posts callbacks (`X-Callback-Url`). Optional: status queries suffice.
    pub callback_url: Option<String>,
}

impl std::fmt::Debug for MtnMomoConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MtnMomoConfig")
            .field("base_url", &self.base_url)
            .field("api_user", &self.api_user)
            .field("target_environment", &self.target_environment)
            .field("callback_url", &self.callback_url)
            .finish_non_exhaustive()
    }
}

impl MtnMomoConfig {
    /// Reads `MTN_MOMO_*` variables. Returns `None` when the adapter is not configured.
    pub fn from_env() -> Option<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Some(Self {
            base_url: var("MTN_MOMO_BASE_URL").unwrap_or_else(|| SANDBOX_BASE_URL.to_owned()),
            subscription_key: var("MTN_MOMO_SUBSCRIPTION_KEY")?,
            api_user: var("MTN_MOMO_API_USER")?,
            api_key: var("MTN_MOMO_API_KEY")?,
            target_environment: var("MTN_MOMO_TARGET_ENVIRONMENT")
                .unwrap_or_else(|| "sandbox".to_owned()),
            callback_url: var("MTN_MOMO_CALLBACK_URL"),
        })
    }

    /// Reads the Disbursement product's `MTN_MOMO_DISBURSEMENT_*` keys; the base
    /// URL and target environment are shared with Collection.
    pub fn disbursement_from_env() -> Option<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Some(Self {
            base_url: var("MTN_MOMO_BASE_URL").unwrap_or_else(|| SANDBOX_BASE_URL.to_owned()),
            subscription_key: var("MTN_MOMO_DISBURSEMENT_SUBSCRIPTION_KEY")?,
            api_user: var("MTN_MOMO_DISBURSEMENT_API_USER")?,
            api_key: var("MTN_MOMO_DISBURSEMENT_API_KEY")?,
            target_environment: var("MTN_MOMO_TARGET_ENVIRONMENT")
                .unwrap_or_else(|| "sandbox".to_owned()),
            callback_url: None,
        })
    }

    fn is_sandbox(&self) -> bool {
        self.target_environment == "sandbox"
    }
}

/// Which MoMo product an adapter's credentials belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MtnProduct {
    Collection,
    Disbursement,
}

impl MtnProduct {
    fn path(self) -> &'static str {
        match self {
            Self::Collection => "collection",
            Self::Disbursement => "disbursement",
        }
    }
}

#[derive(Debug)]
pub struct MtnMomoAdapter {
    config: MtnMomoConfig,
    product: MtnProduct,
    http: Client,
    token: Mutex<Option<(String, Instant)>>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusResponse {
    status: String,
    financial_transaction_id: Option<String>,
    reason: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BalanceResponse {
    available_balance: String,
    currency: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CallbackBody {
    external_id: String,
}

#[derive(Deserialize)]
struct ActiveResponse {
    result: bool,
}

#[derive(Deserialize)]
struct BasicUserInfo {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    given_name: Option<String>,
    #[serde(default)]
    family_name: Option<String>,
}

#[derive(Deserialize, Default)]
struct ErrorBody {
    code: Option<String>,
    message: Option<String>,
}

fn transport(e: reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        ProviderError::Timeout
    } else {
        // Never include the URL or headers: they may carry credentials.
        ProviderError::Transport(e.without_url().to_string())
    }
}

/// Formats minor units as MTN's decimal string, e.g. UGX 5000 -> "5000".
fn amount_string(amount_minor: i64, exponent: u32) -> String {
    if exponent == 0 {
        return amount_minor.to_string();
    }
    let scale = 10_i64.pow(exponent);
    format!(
        "{}.{:0width$}",
        amount_minor / scale,
        amount_minor % scale,
        width = exponent as usize
    )
}

fn outcome(body: StatusResponse, reference: &str) -> ProviderOutcome {
    match body.status.as_str() {
        "SUCCESSFUL" => ProviderOutcome::Successful {
            provider_reference: body
                .financial_transaction_id
                .unwrap_or_else(|| reference.to_owned()),
        },
        "FAILED" | "REJECTED" | "TIMEOUT" => ProviderOutcome::Failed {
            reason: match body.reason {
                Some(serde_json::Value::String(s)) => s,
                Some(serde_json::Value::Object(o)) => o
                    .get("code")
                    .and_then(|c| c.as_str())
                    .unwrap_or("failed")
                    .to_owned(),
                _ => body.status.to_lowercase(),
            },
        },
        "PENDING" | "CREATED" | "ONGOING" => ProviderOutcome::Pending,
        _ => ProviderOutcome::Unknown,
    }
}

impl MtnMomoAdapter {
    /// An adapter for the Collection product.
    pub fn new(config: MtnMomoConfig) -> Self {
        Self::for_product(config, MtnProduct::Collection)
    }

    /// An adapter for the Disbursement product (payouts).
    pub fn disbursement(config: MtnMomoConfig) -> Self {
        Self::for_product(config, MtnProduct::Disbursement)
    }

    fn for_product(config: MtnMomoConfig, product: MtnProduct) -> Self {
        let http = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            config,
            product,
            http,
            token: Mutex::new(None),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.config.base_url.trim_end_matches('/'))
    }

    /// Returns a cached bearer token, fetching a new one a minute before expiry.
    async fn access_token(&self, force: bool) -> Result<String, ProviderError> {
        let mut cached = self.token.lock().await;
        if !force
            && let Some((token, valid_until)) = cached.as_ref()
            && Instant::now() < *valid_until
        {
            return Ok(token.clone());
        }
        let basic = STANDARD.encode(format!("{}:{}", self.config.api_user, self.config.api_key));
        let res = self
            .http
            .post(self.url(&format!("/{}/token/", self.product.path())))
            .header("Authorization", format!("Basic {basic}"))
            .header("Ocp-Apim-Subscription-Key", &self.config.subscription_key)
            .header("Content-Length", "0")
            .send()
            .await
            .map_err(transport)?;
        if !res.status().is_success() {
            return Err(ProviderError::Rejected {
                code: format!("token_{}", res.status().as_u16()),
                message: "MTN refused the API user credentials".into(),
            });
        }
        let body: TokenResponse = res.json().await.map_err(transport)?;
        let lifetime = Duration::from_secs(body.expires_in.saturating_sub(60).max(1));
        *cached = Some((body.access_token.clone(), Instant::now() + lifetime));
        Ok(body.access_token)
    }

    /// Asks MTN for a fresh access token: proves the subscription key, API user
    /// and API key work together. Moves no money.
    pub async fn check_credentials(&self) -> Result<(), ProviderError> {
        self.access_token(true).await.map(|_| ())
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

    fn not_this_product(&self, wanted: MtnProduct) -> Option<ProviderError> {
        (self.product != wanted).then(|| ProviderError::Rejected {
            code: "wrong_product".into(),
            message: format!(
                "these are MTN {} credentials, not {}",
                self.product.path(),
                wanted.path()
            ),
        })
    }

    async fn rejected(res: reqwest::Response) -> ProviderError {
        let status = res.status();
        if status.is_server_error() {
            return ProviderError::Transport(format!("MTN returned {}", status.as_u16()));
        }
        let body: ErrorBody = res.json().await.unwrap_or_default();
        ProviderError::Rejected {
            code: body
                .code
                .unwrap_or_else(|| format!("http_{}", status.as_u16())),
            message: body.message.unwrap_or_default(),
        }
    }
}

#[async_trait]
impl MobileMoneyProvider for MtnMomoAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::MtnMomoUg
    }

    async fn request_collection(
        &self,
        request: &CollectionRequest,
    ) -> Result<CollectionAccepted, ProviderError> {
        if let Some(e) = self.not_this_product(MtnProduct::Collection) {
            return Err(e);
        }
        if Uuid::parse_str(&request.reference).is_err() {
            return Err(ProviderError::Rejected {
                code: "invalid_reference".into(),
                message: "MTN references must be UUIDs".into(),
            });
        }
        let currency = if self.config.is_sandbox() {
            "EUR"
        } else {
            request.amount.currency.code()
        };
        let body = json!({
            "amount": amount_string(request.amount.amount_minor, request.amount.currency.minor_unit_exponent()),
            "currency": currency,
            "externalId": request.reference,
            "payer": { "partyIdType": "MSISDN", "partyId": request.payer.as_str() },
            "payerMessage": request.description.chars().take(160).collect::<String>(),
            "payeeNote": request.description.chars().take(160).collect::<String>(),
        });
        let res = self
            .send(|token| {
                let mut req = self
                    .http
                    .post(self.url("/collection/v1_0/requesttopay"))
                    .bearer_auth(token)
                    .header("X-Reference-Id", &request.reference)
                    .header("X-Target-Environment", &self.config.target_environment)
                    .header("Ocp-Apim-Subscription-Key", &self.config.subscription_key)
                    .json(&body);
                if let Some(cb) = &self.config.callback_url {
                    req = req.header("X-Callback-Url", cb);
                }
                req
            })
            .await?;
        match res.status() {
            // 409: MTN already has this reference, so the earlier request was accepted.
            StatusCode::ACCEPTED | StatusCode::CONFLICT => Ok(CollectionAccepted {
                provider_reference: request.reference.clone(),
            }),
            _ => Err(Self::rejected(res).await),
        }
    }

    async fn collection_status(&self, reference: &str) -> Result<ProviderOutcome, ProviderError> {
        if let Some(e) = self.not_this_product(MtnProduct::Collection) {
            return Err(e);
        }
        let res = self
            .send(|token| {
                self.http
                    .get(self.url(&format!("/collection/v1_0/requesttopay/{reference}")))
                    .bearer_auth(token)
                    .header("X-Target-Environment", &self.config.target_environment)
                    .header("Ocp-Apim-Subscription-Key", &self.config.subscription_key)
            })
            .await?;
        match res.status() {
            StatusCode::OK => {}
            // Not visible yet (or never received): only reconciliation can decide.
            StatusCode::NOT_FOUND => return Ok(ProviderOutcome::Unknown),
            _ => return Err(Self::rejected(res).await),
        }
        let body: StatusResponse = res.json().await.map_err(transport)?;
        Ok(outcome(body, reference))
    }

    async fn account_holder(
        &self,
        msisdn: &Msisdn,
    ) -> Result<Option<AccountHolder>, ProviderError> {
        let number = msisdn.as_str();
        let get = |path: String| {
            move |token: &str| {
                self.http
                    .get(self.url(&path))
                    .bearer_auth(token)
                    .header("X-Target-Environment", &self.config.target_environment)
                    .header("Ocp-Apim-Subscription-Key", &self.config.subscription_key)
            }
        };
        let res = self
            .send(get(format!(
                "/{}/v1_0/accountholder/msisdn/{number}/active",
                self.product.path()
            )))
            .await?;
        match res.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Ok(None),
            _ => return Err(Self::rejected(res).await),
        }
        let active: ActiveResponse = res.json().await.map_err(transport)?;
        if !active.result {
            return Ok(None);
        }
        let res = self
            .send(get(format!(
                "/{}/v1_0/accountholder/msisdn/{number}/basicuserinfo",
                self.product.path()
            )))
            .await?;
        match res.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Ok(None),
            _ => return Err(Self::rejected(res).await),
        }
        let info: BasicUserInfo = res.json().await.map_err(transport)?;
        let name = info
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| {
                format!(
                    "{} {}",
                    info.given_name.unwrap_or_default(),
                    info.family_name.unwrap_or_default()
                )
            })
            .trim()
            .to_owned();
        Ok(Some(AccountHolder {
            name: if name.is_empty() {
                "Name not provided by MTN".into()
            } else {
                name
            },
        }))
    }

    async fn collection_balance(&self) -> Result<AccountBalance, ProviderError> {
        if let Some(e) = self.not_this_product(MtnProduct::Collection) {
            return Err(e);
        }
        self.account_balance().await
    }

    fn verify_callback(
        &self,
        _headers: &http::HeaderMap,
        body: &[u8],
    ) -> Result<VerifiedCallback, ProviderError> {
        let parsed: CallbackBody =
            serde_json::from_slice(body).map_err(|_| ProviderError::InvalidCallback)?;
        if Uuid::parse_str(&parsed.external_id).is_err() {
            return Err(ProviderError::InvalidCallback);
        }
        // Unsigned: the reported status is ignored and must be confirmed by a status query.
        Ok(VerifiedCallback {
            reference: parsed.external_id,
            outcome: ProviderOutcome::Unknown,
        })
    }
}

#[async_trait]
impl PayoutProvider for MtnMomoAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::MtnMomoUg
    }

    async fn transfer(&self, request: &TransferRequest) -> Result<TransferAccepted, ProviderError> {
        if let Some(e) = self.not_this_product(MtnProduct::Disbursement) {
            return Err(e);
        }
        if Uuid::parse_str(&request.reference).is_err() {
            return Err(ProviderError::Rejected {
                code: "invalid_reference".into(),
                message: "MTN references must be UUIDs".into(),
            });
        }
        let currency = if self.config.is_sandbox() {
            "EUR"
        } else {
            request.amount.currency.code()
        };
        let note: String = request.note.chars().take(160).collect();
        let body = json!({
            "amount": amount_string(request.amount.amount_minor, request.amount.currency.minor_unit_exponent()),
            "currency": currency,
            "externalId": request.reference,
            "payee": { "partyIdType": "MSISDN", "partyId": request.payee.as_str() },
            "payerMessage": note,
            "payeeNote": note,
        });
        let res = self
            .send(|token| {
                self.http
                    .post(self.url("/disbursement/v1_0/transfer"))
                    .bearer_auth(token)
                    .header("X-Reference-Id", &request.reference)
                    .header("X-Target-Environment", &self.config.target_environment)
                    .header("Ocp-Apim-Subscription-Key", &self.config.subscription_key)
                    .json(&body)
            })
            .await?;
        match res.status() {
            // 409: MTN already has this reference; the transfer was not sent twice.
            StatusCode::ACCEPTED | StatusCode::CONFLICT => Ok(TransferAccepted {
                provider_reference: request.reference.clone(),
            }),
            _ => Err(Self::rejected(res).await),
        }
    }

    async fn transfer_status(&self, reference: &str) -> Result<ProviderOutcome, ProviderError> {
        if let Some(e) = self.not_this_product(MtnProduct::Disbursement) {
            return Err(e);
        }
        let res = self
            .send(|token| {
                self.http
                    .get(self.url(&format!("/disbursement/v1_0/transfer/{reference}")))
                    .bearer_auth(token)
                    .header("X-Target-Environment", &self.config.target_environment)
                    .header("Ocp-Apim-Subscription-Key", &self.config.subscription_key)
            })
            .await?;
        match res.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Ok(ProviderOutcome::Unknown),
            _ => return Err(Self::rejected(res).await),
        }
        let body: StatusResponse = res.json().await.map_err(transport)?;
        Ok(outcome(body, reference))
    }

    async fn balance(&self) -> Result<AccountBalance, ProviderError> {
        if let Some(e) = self.not_this_product(MtnProduct::Disbursement) {
            return Err(e);
        }
        self.account_balance().await
    }
}

impl MtnMomoAdapter {
    /// The balance of this product's account (`/{product}/v1_0/account/balance`).
    pub async fn account_balance(&self) -> Result<AccountBalance, ProviderError> {
        let path = format!("/{}/v1_0/account/balance", self.product.path());
        let res = self
            .send(|token| {
                self.http
                    .get(self.url(&path))
                    .bearer_auth(token)
                    .header("X-Target-Environment", &self.config.target_environment)
                    .header("Ocp-Apim-Subscription-Key", &self.config.subscription_key)
            })
            .await?;
        if res.status() != StatusCode::OK {
            return Err(Self::rejected(res).await);
        }
        let body: BalanceResponse = res.json().await.map_err(transport)?;
        Ok(AccountBalance {
            available: body.available_balance,
            currency: body.currency,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_amounts() {
        assert_eq!(amount_string(5000, 0), "5000");
        assert_eq!(amount_string(1050, 2), "10.50");
        assert_eq!(amount_string(7, 2), "0.07");
    }

    #[test]
    fn debug_hides_secrets() {
        let config = MtnMomoConfig {
            base_url: SANDBOX_BASE_URL.into(),
            subscription_key: "sub-secret".into(),
            api_user: "user".into(),
            api_key: "key-secret".into(),
            target_environment: "sandbox".into(),
            callback_url: None,
        };
        let shown = format!("{config:?}");
        assert!(!shown.contains("sub-secret") && !shown.contains("key-secret"));
    }
}
