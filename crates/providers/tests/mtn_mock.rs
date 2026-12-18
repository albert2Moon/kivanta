//! MTN adapter against a local fake of the MoMo Collection API.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use kivanta_core::money::{Currency, Money};
use kivanta_providers::{
    CollectionRequest, MobileMoneyProvider, Msisdn, ProviderError, ProviderOutcome,
    adapters::mtn::{MtnMomoAdapter, MtnMomoConfig},
};
use serde_json::{Value, json};

#[derive(Clone, Default)]
struct Fake {
    tokens: Arc<AtomicUsize>,
    last_body: Arc<std::sync::Mutex<Option<(HeaderMap, Value)>>>,
}

async fn token(State(f): State<Fake>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok());
    // base64("user:key")
    if auth != Some("Basic dXNlcjprZXk=") {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    let n = f.tokens.fetch_add(1, Ordering::SeqCst);
    (
        StatusCode::OK,
        Json(
            json!({ "access_token": format!("tok-{n}"), "token_type": "access_token", "expires_in": 3600 }),
        ),
    )
}

async fn request_to_pay(
    State(f): State<Fake>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    // The first token is treated as expired, to exercise the refresh path.
    if headers.get("authorization").and_then(|v| v.to_str().ok()) == Some("Bearer tok-0") {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    if body["payer"]["partyId"] == "256770000000" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "code": "PAYER_NOT_FOUND", "message": "Payee does not exist" })),
        );
    }
    let duplicate = headers.get("x-reference-id").and_then(|v| v.to_str().ok())
        == Some("0193b5a0-0000-7000-8000-000000000409");
    *f.last_body.lock().expect("lock") = Some((headers, body));
    if duplicate {
        (
            StatusCode::CONFLICT,
            Json(json!({ "code": "RESOURCE_ALREADY_EXIST" })),
        )
    } else {
        (StatusCode::ACCEPTED, Json(json!(null)))
    }
}

async fn status(Path(reference): Path<String>) -> (StatusCode, Json<Value>) {
    let body = match reference.chars().last() {
        Some('1') => json!({ "status": "SUCCESSFUL", "financialTransactionId": "987654" }),
        Some('2') => json!({ "status": "FAILED", "reason": "APPROVAL_REJECTED" }),
        Some('3') => json!({ "status": "PENDING" }),
        _ => return (StatusCode::NOT_FOUND, Json(json!({}))),
    };
    (StatusCode::OK, Json(body))
}

/// `...0` is not an MTN account; `...9` is inactive; others belong to Jane Nakato.
async fn active(Path(number): Path<String>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    assert_eq!(headers["x-target-environment"], "sandbox");
    assert!(
        headers["authorization"]
            .to_str()
            .expect("auth")
            .starts_with("Bearer ")
    );
    match number.chars().last() {
        Some('0') => (StatusCode::NOT_FOUND, Json(json!({ "code": "NOT_FOUND" }))),
        Some('9') => (StatusCode::OK, Json(json!({ "result": false }))),
        _ => (StatusCode::OK, Json(json!({ "result": true }))),
    }
}

async fn basic_info(Path(_number): Path<String>) -> (StatusCode, Json<Value>) {
    (
        StatusCode::OK,
        Json(json!({ "given_name": "Jane", "family_name": "Nakato", "locale": "en" })),
    )
}

async fn adapter() -> (MtnMomoAdapter, Fake) {
    let fake = Fake::default();
    let app = Router::new()
        .route("/collection/token/", post(token))
        .route("/collection/v1_0/requesttopay", post(request_to_pay))
        .route("/collection/v1_0/requesttopay/{reference}", get(status))
        .route(
            "/collection/v1_0/accountholder/msisdn/{number}/active",
            get(active),
        )
        .route(
            "/collection/v1_0/accountholder/msisdn/{number}/basicuserinfo",
            get(basic_info),
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, app).await });
    let adapter = MtnMomoAdapter::new(MtnMomoConfig {
        base_url: format!("http://{addr}"),
        subscription_key: "sub".into(),
        api_user: "user".into(),
        api_key: "key".into(),
        target_environment: "sandbox".into(),
        callback_url: Some("https://api.example.com/v1/provider-callbacks/mtn".into()),
    });
    (adapter, fake)
}

fn request(reference: &str, phone: &str) -> CollectionRequest {
    CollectionRequest {
        reference: reference.into(),
        amount: Money::new(5000, Currency::Ugx),
        payer: Msisdn::parse_ug(phone).expect("phone"),
        description: "School fees".into(),
    }
}

#[tokio::test]
async fn request_to_pay_sends_the_documented_request() {
    let (adapter, fake) = adapter().await;
    let reference = "0193b5a0-0000-7000-8000-000000000001";
    let accepted = adapter
        .request_collection(&request(reference, "0772123456"))
        .await
        .expect("accepted");
    assert_eq!(accepted.provider_reference, reference);
    assert_eq!(
        fake.tokens.load(Ordering::SeqCst),
        2,
        "refreshed once after a 401"
    );

    let (headers, body) = fake.last_body.lock().expect("lock").clone().expect("sent");
    assert_eq!(headers["x-reference-id"], reference);
    assert_eq!(headers["x-target-environment"], "sandbox");
    assert_eq!(headers["ocp-apim-subscription-key"], "sub");
    assert_eq!(
        headers["x-callback-url"],
        "https://api.example.com/v1/provider-callbacks/mtn"
    );
    assert_eq!(body["amount"], "5000");
    assert_eq!(body["currency"], "EUR", "the sandbox only accepts EUR");
    assert_eq!(body["externalId"], reference);
    assert_eq!(
        body["payer"],
        json!({ "partyIdType": "MSISDN", "partyId": "256772123456" })
    );
}

#[tokio::test]
async fn duplicates_are_accepted_and_rejections_reported() {
    let (adapter, _) = adapter().await;
    assert!(
        adapter
            .request_collection(&request(
                "0193b5a0-0000-7000-8000-000000000409",
                "0772123456"
            ))
            .await
            .is_ok(),
        "a 409 means MTN already has the request"
    );
    match adapter
        .request_collection(&request(
            "0193b5a0-0000-7000-8000-000000000002",
            "0770000000",
        ))
        .await
    {
        Err(ProviderError::Rejected { code, .. }) => assert_eq!(code, "PAYER_NOT_FOUND"),
        other => panic!("expected a rejection, got {other:?}"),
    }
    assert!(matches!(
        adapter
            .request_collection(&request("not-a-uuid", "0772123456"))
            .await,
        Err(ProviderError::Rejected { .. })
    ));
}

#[tokio::test]
async fn status_is_normalised() {
    let (adapter, _) = adapter().await;
    let status = |r: &'static str| adapter.collection_status(r);
    assert_eq!(
        status("ref-1").await.expect("ok"),
        ProviderOutcome::Successful {
            provider_reference: "987654".into()
        }
    );
    assert_eq!(
        status("ref-2").await.expect("ok"),
        ProviderOutcome::Failed {
            reason: "APPROVAL_REJECTED".into()
        }
    );
    assert_eq!(status("ref-3").await.expect("ok"), ProviderOutcome::Pending);
    assert_eq!(status("ref-4").await.expect("ok"), ProviderOutcome::Unknown);
}

#[test]
fn callbacks_never_decide_the_outcome() {
    let adapter = MtnMomoAdapter::new(MtnMomoConfig {
        base_url: "http://127.0.0.1:9".into(),
        subscription_key: "s".into(),
        api_user: "u".into(),
        api_key: "k".into(),
        target_environment: "sandbox".into(),
        callback_url: None,
    });
    let body = br#"{"externalId":"0193b5a0-0000-7000-8000-000000000001","status":"SUCCESSFUL","financialTransactionId":"1"}"#;
    let cb = adapter
        .verify_callback(&HeaderMap::new(), body)
        .expect("parsed");
    assert_eq!(
        cb.outcome,
        ProviderOutcome::Unknown,
        "unsigned callbacks only trigger a status query"
    );
    assert!(adapter.verify_callback(&HeaderMap::new(), b"{}").is_err());
    assert!(
        adapter
            .verify_callback(&HeaderMap::new(), br#"{"externalId":"x"}"#)
            .is_err()
    );
}

#[tokio::test]
async fn account_holder_confirms_active_numbers_and_names() {
    let (adapter, _) = adapter().await;
    let lookup = |phone: &str| Msisdn::parse_ug(phone).expect("phone");
    let holder = adapter
        .account_holder(&lookup("0772123456"))
        .await
        .expect("lookup")
        .expect("active");
    assert_eq!(holder.name, "Jane Nakato");
    assert_eq!(
        adapter
            .account_holder(&lookup("0772123459"))
            .await
            .expect("lookup"),
        None
    );
    assert_eq!(
        adapter
            .account_holder(&lookup("0772123450"))
            .await
            .expect("lookup"),
        None
    );
}
