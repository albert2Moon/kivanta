//! Airtel adapter against a local fake of the Airtel Open API.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use kivanta_core::money::{Currency, Money};
use kivanta_providers::{
    CollectionRequest, MobileMoneyProvider, Msisdn, PayoutProvider, ProviderError, ProviderOutcome,
    TransferRequest,
    adapters::airtel::{AirtelMoneyAdapter, AirtelMoneyConfig},
};
use rsa::{Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey, pkcs8::EncodePublicKey};
use serde_json::{Value, json};

#[derive(Clone)]
struct Fake {
    tokens: Arc<AtomicUsize>,
    private: Arc<RsaPrivateKey>,
    last: Arc<Mutex<Option<(HeaderMap, Value)>>>,
    pins: Arc<Mutex<Vec<String>>>,
}

fn ok(data: Value, code: &str) -> Json<Value> {
    Json(json!({ "data": data, "status": {
        "code": "200", "message": "SUCCESS", "result_code": "ESB000010",
        "response_code": code, "success": true } }))
}

fn authed(h: &HeaderMap) -> bool {
    h.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bearer tok-0")
        && h.get("x-country").and_then(|v| v.to_str().ok()) == Some("UG")
        && h.get("x-currency").and_then(|v| v.to_str().ok()) == Some("UGX")
}

async fn token(State(f): State<Fake>, Json(body): Json<Value>) -> (StatusCode, Json<Value>) {
    if body["client_id"] != "id" || body["client_secret"] != "secret" {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    let n = f.tokens.fetch_add(1, Ordering::SeqCst);
    (
        StatusCode::OK,
        Json(
            json!({ "access_token": format!("tok-{n}"), "expires_in": "180", "token_type": "bearer" }),
        ),
    )
}

async fn keys(State(f): State<Fake>, h: HeaderMap) -> (StatusCode, Json<Value>) {
    if !authed(&h) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    let der = RsaPublicKey::from(f.private.as_ref())
        .to_public_key_der()
        .expect("der");
    (
        StatusCode::OK,
        ok(
            json!({ "key_id": 1, "key": STANDARD.encode(der.as_bytes()), "valid_upto": "x" }),
            "DP02010001001",
        ),
    )
}

async fn pay(
    State(f): State<Fake>,
    h: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    // The first token is treated as expired, to exercise the refresh path.
    if !authed(&h) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    *f.last.lock().expect("lock") = Some((h, body.clone()));
    if body["subscriber"]["msisdn"] == "750000007" {
        return (
            StatusCode::OK,
            Json(
                json!({ "data": { "transaction": { "id": false, "status": "FAILED" } },
                "status": { "code": "200", "message": "Not enough balance",
                "response_code": "DP00800001007", "success": false } }),
            ),
        );
    }
    (
        StatusCode::OK,
        ok(
            json!({ "transaction": { "id": false, "status": "SUCCESS" } }),
            "DP00800001006",
        ),
    )
}

async fn enquiry(h: HeaderMap, Path(id): Path<String>) -> (StatusCode, Json<Value>) {
    if !authed(&h) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    let (status, code) = match id.as_str() {
        "paid" => ("TS", "DP00800001001"),
        "failed" => ("TF", "DP00800001005"),
        "waiting" => ("TIP", "DP00800001006"),
        _ => {
            return (
                StatusCode::OK,
                Json(
                    json!({ "status": { "code": "200", "message": "Transaction Not Found",
                    "response_code": "DP00800001025", "success": false } }),
                ),
            );
        }
    };
    (
        StatusCode::OK,
        ok(
            json!({ "transaction": { "id": id, "status": status, "airtel_money_id": "AM-1", "message": "m" } }),
            code,
        ),
    )
}

async fn disburse(
    State(f): State<Fake>,
    h: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    if !authed(&h) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    let pin = f
        .private
        .decrypt(
            Pkcs1v15Encrypt,
            &STANDARD
                .decode(body["pin"].as_str().expect("pin"))
                .expect("b64"),
        )
        .expect("decrypt");
    f.pins
        .lock()
        .expect("lock")
        .push(String::from_utf8(pin).expect("utf8"));
    assert_eq!(body["transaction"]["type"], "B2C");
    if body["transaction"]["id"] == "dup" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "status": { "code": "400", "message": "Duplicate",
                "response_code": "DP00900001017", "success": false } })),
        );
    }
    if body["payee"]["msisdn"] == "750000012" {
        return (
            StatusCode::OK,
            Json(
                json!({ "data": { "transaction": { "id": "x", "status": "TF" } },
                "status": { "code": "200", "message": "Invalid mobile number",
                "response_code": "DP00900001012", "success": false } }),
            ),
        );
    }
    (
        StatusCode::OK,
        ok(
            json!({ "transaction": { "airtel_money_id": "AM-T", "id": body["transaction"]["id"], "status": "TIP" } }),
            "DP00900001006",
        ),
    )
}

async fn disbursement_enquiry(h: HeaderMap, Path(id): Path<String>) -> (StatusCode, Json<Value>) {
    if !authed(&h) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    if id == "sent" {
        return (
            StatusCode::OK,
            ok(
                json!({ "transaction": { "id": id, "status": "TS", "message": "Successfully credited." } }),
                "DP00900001001",
            ),
        );
    }
    (
        StatusCode::OK,
        Json(json!({ "status": { "code": "200", "message": "Not found",
            "response_code": "DP00900001015", "success": false } })),
    )
}

async fn user(h: HeaderMap, Path(msisdn): Path<String>) -> (StatusCode, Json<Value>) {
    if !authed(&h) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    match msisdn.as_str() {
        "752604392" => (
            StatusCode::OK,
            ok(
                json!({ "first_name": "Jane", "last_name": "Nakato", "is_barred": false, "msisdn": msisdn }),
                "DP02200000001",
            ),
        ),
        "752000001" => (
            StatusCode::OK,
            ok(
                json!({ "first_name": "Barred", "last_name": "User", "is_barred": true }),
                "DP02200000001",
            ),
        ),
        _ => (
            StatusCode::OK,
            Json(
                json!({ "status": { "code": "200", "message": "User Not Found",
                "response_code": "DP02200000002", "success": false } }),
            ),
        ),
    }
}

async fn balance(h: HeaderMap) -> (StatusCode, Json<Value>) {
    if !authed(&h) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    (
        StatusCode::OK,
        ok(
            json!({ "balance": "37,600.00", "currency": "UGX", "account_status": "Active" }),
            "DP02100000001",
        ),
    )
}

async fn start(signing: bool) -> (AirtelMoneyAdapter, Fake) {
    let fake = Fake {
        tokens: Arc::default(),
        private: Arc::new(RsaPrivateKey::new(&mut rand::thread_rng(), 1024).expect("key")),
        last: Arc::default(),
        pins: Arc::default(),
    };
    let app = Router::new()
        .route("/auth/oauth2/token", post(token))
        .route("/v1/rsa/encryption-keys", get(keys))
        .route("/merchant/v2/payments/", post(pay))
        .route("/standard/v1/payments/{id}", get(enquiry))
        .route("/standard/v2/disbursements/", post(disburse))
        .route("/standard/v2/disbursements/{id}", get(disbursement_enquiry))
        .route("/standard/v1/users/{msisdn}", get(user))
        .route("/standard/v2/users/balance", get(balance))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    let adapter = AirtelMoneyAdapter::new(AirtelMoneyConfig {
        base_url: format!("http://{addr}"),
        client_id: "id".into(),
        client_secret: "secret".into(),
        disbursement_pin: Some("1234".into()),
        message_signing: signing,
    });
    (adapter, fake)
}

fn collect(reference: &str, number: &str) -> CollectionRequest {
    CollectionRequest {
        reference: reference.into(),
        amount: Money::new(5_000, Currency::Ugx),
        payer: Msisdn::parse_ug(number).expect("valid"),
        description: "Invoice INV-0001".into(),
    }
}

#[tokio::test]
async fn collections_request_and_enquire() {
    let (adapter, fake) = start(true).await;
    let accepted = adapter
        .request_collection(&collect("pay-1", "0752604392"))
        .await
        .expect("accepted");
    assert_eq!(accepted.provider_reference, "pay-1");
    assert_eq!(
        fake.tokens.load(Ordering::SeqCst),
        2,
        "expired token refreshed once"
    );
    let (headers, body) = fake.last.lock().expect("lock").clone().expect("request");
    assert_eq!(body["subscriber"]["msisdn"], "752604392", "no country code");
    assert_eq!(body["transaction"]["amount"], 5000);
    assert_eq!(body["transaction"]["id"], "pay-1");
    assert!(headers.contains_key("x-signature") && headers.contains_key("x-key"));

    let refused = adapter
        .request_collection(&collect("pay-2", "0750000007"))
        .await
        .expect_err("refused");
    assert!(matches!(refused, ProviderError::Rejected { code, .. } if code == "DP00800001007"));

    assert_eq!(
        adapter.collection_status("paid").await.expect("status"),
        ProviderOutcome::Successful {
            provider_reference: "AM-1".into()
        }
    );
    assert!(matches!(
        adapter.collection_status("failed").await.expect("status"),
        ProviderOutcome::Failed { .. }
    ));
    assert_eq!(
        adapter.collection_status("waiting").await.expect("status"),
        ProviderOutcome::Pending
    );
    assert_eq!(
        adapter.collection_status("nope").await.expect("status"),
        ProviderOutcome::Unknown
    );

    let cb = adapter
        .verify_callback(
            &http::HeaderMap::new(),
            br#"{"transaction":{"id":"pay-1","message":"Paid","status_code":"TS","airtel_money_id":"AM-1"}}"#,
        )
        .expect("callback");
    assert_eq!(cb.reference, "pay-1");
    assert_eq!(
        cb.outcome,
        ProviderOutcome::Unknown,
        "callbacks are confirmed by enquiry"
    );
}

#[tokio::test]
async fn unsigned_collections_send_no_signature() {
    let (adapter, fake) = start(false).await;
    adapter
        .request_collection(&collect("pay-3", "0752604392"))
        .await
        .expect("accepted");
    let (headers, _) = fake.last.lock().expect("lock").clone().expect("request");
    assert!(!headers.contains_key("x-signature"));
}

#[tokio::test]
async fn transfers_kyc_and_balance() {
    let (adapter, fake) = start(false).await;
    let send = |reference: &str, number: &str| TransferRequest {
        reference: reference.into(),
        amount: Money::new(10_000, Currency::Ugx),
        payee: Msisdn::parse_ug(number).expect("valid"),
        note: "Kivanta payout".into(),
    };
    let accepted = adapter
        .transfer(&send("t-1", "0752604392"))
        .await
        .expect("sent");
    assert_eq!(accepted.provider_reference, "AM-T");
    assert_eq!(
        fake.pins.lock().expect("lock").as_slice(),
        ["1234"],
        "PIN encrypted with Airtel's key"
    );
    adapter
        .transfer(&send("dup", "0752604392"))
        .await
        .expect("a duplicate id means Airtel already has it");
    let refused = adapter
        .transfer(&send("t-2", "0750000012"))
        .await
        .expect_err("refused");
    assert!(matches!(refused, ProviderError::Rejected { code, .. } if code == "DP00900001012"));
    assert_eq!(
        adapter.transfer_status("sent").await.expect("status"),
        ProviderOutcome::Successful {
            provider_reference: "sent".into()
        }
    );
    assert_eq!(
        adapter.transfer_status("other").await.expect("status"),
        ProviderOutcome::Unknown
    );

    let holder = adapter
        .account_holder(&Msisdn::parse_ug("0752604392").expect("valid"))
        .await
        .expect("kyc");
    assert_eq!(holder.expect("found").name, "Jane Nakato");
    let barred = adapter
        .account_holder(&Msisdn::parse_ug("0752000001").expect("valid"))
        .await
        .expect("kyc");
    assert!(barred.is_none());
    let missing = adapter
        .account_holder(&Msisdn::parse_ug("0752999999").expect("valid"))
        .await
        .expect("kyc");
    assert!(missing.is_none());

    let balance = adapter.balance().await.expect("balance");
    assert_eq!(balance.available, "37600.00");
    assert_eq!(balance.currency, "UGX");
}

#[tokio::test]
async fn transfers_need_the_pin() {
    let (adapter, _) = start(false).await;
    let adapter = AirtelMoneyAdapter::new(AirtelMoneyConfig {
        disbursement_pin: None,
        ..adapter_config(&adapter)
    });
    let err = adapter
        .transfer(&TransferRequest {
            reference: "t".into(),
            amount: Money::new(10_000, Currency::Ugx),
            payee: Msisdn::parse_ug("0752604392").expect("valid"),
            note: "n".into(),
        })
        .await
        .expect_err("no pin");
    assert!(matches!(err, ProviderError::Rejected { code, .. } if code == "pin_missing"));
}

fn adapter_config(_: &AirtelMoneyAdapter) -> AirtelMoneyConfig {
    AirtelMoneyConfig {
        base_url: "http://127.0.0.1:9".into(),
        client_id: "id".into(),
        client_secret: "secret".into(),
        disbursement_pin: Some("1234".into()),
        message_signing: false,
    }
}
