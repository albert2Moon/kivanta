//! MTN adapter against a local fake of the MoMo Disbursement API.

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use kivanta_core::money::{Currency, Money};
use kivanta_providers::{
    AccountBalance, MobileMoneyProvider, Msisdn, PayoutProvider, ProviderError, ProviderOutcome,
    TransferRequest,
    adapters::mtn::{MtnMomoAdapter, MtnMomoConfig},
};
use serde_json::{Value, json};

type Seen = Arc<Mutex<Vec<(HeaderMap, Value)>>>;

async fn token(headers: HeaderMap) -> (StatusCode, Json<Value>) {
    // base64("payout-user:payout-key")
    if headers["authorization"] != "Basic cGF5b3V0LXVzZXI6cGF5b3V0LWtleQ==" {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    (
        StatusCode::OK,
        Json(json!({ "access_token": "tok", "token_type": "access_token", "expires_in": 3600 })),
    )
}

async fn transfer(
    State(seen): State<Seen>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    if body["payee"]["partyId"] == "256770000000" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "code": "PAYEE_NOT_FOUND", "message": "Payee does not exist" })),
        );
    }
    if body["amount"] == "999999999" {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "code": "NOT_ENOUGH_FUNDS" })),
        );
    }
    let mut seen = seen.lock().expect("lock");
    let duplicate = seen
        .iter()
        .any(|(h, _)| h["x-reference-id"] == headers["x-reference-id"]);
    seen.push((headers, body));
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
        Some('1') => json!({ "status": "SUCCESSFUL", "financialTransactionId": "555" }),
        Some('2') => {
            json!({ "status": "FAILED", "reason": { "code": "PAYEE_NOT_ALLOWED_TO_RECEIVE" } })
        }
        Some('3') => json!({ "status": "PENDING" }),
        _ => return (StatusCode::NOT_FOUND, Json(json!({}))),
    };
    (StatusCode::OK, Json(body))
}

async fn balance() -> Json<Value> {
    Json(json!({ "availableBalance": "125000", "currency": "UGX" }))
}

async fn adapter() -> (MtnMomoAdapter, Seen) {
    let seen = Seen::default();
    let app = Router::new()
        .route("/disbursement/token/", post(token))
        .route("/disbursement/v1_0/transfer", post(transfer))
        .route("/disbursement/v1_0/transfer/{reference}", get(status))
        .route("/disbursement/v1_0/account/balance", get(balance))
        .with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, app).await });
    let adapter = MtnMomoAdapter::disbursement(MtnMomoConfig {
        base_url: format!("http://{addr}"),
        subscription_key: "payout-sub".into(),
        api_user: "payout-user".into(),
        api_key: "payout-key".into(),
        target_environment: "sandbox".into(),
        callback_url: None,
    });
    (adapter, seen)
}

fn request(reference: &str, phone: &str, amount: i64) -> TransferRequest {
    TransferRequest {
        reference: reference.into(),
        amount: Money::new(amount, Currency::Ugx),
        payee: Msisdn::parse_ug(phone).expect("phone"),
        note: "Kivanta payout".into(),
    }
}

#[tokio::test]
async fn transfer_sends_the_documented_request_once() {
    let (adapter, seen) = adapter().await;
    let reference = "0193b5a0-0000-7000-8000-0000000000a1";
    let req = request(reference, "0772123456", 25000);
    let accepted = adapter.transfer(&req).await.expect("accepted");
    assert_eq!(accepted.provider_reference, reference);
    adapter
        .transfer(&req)
        .await
        .expect("a retry with the same reference is accepted (409)");

    let seen = seen.lock().expect("lock");
    let (headers, body) = &seen[0];
    assert_eq!(headers["x-reference-id"], reference);
    assert_eq!(headers["x-target-environment"], "sandbox");
    assert_eq!(headers["ocp-apim-subscription-key"], "payout-sub");
    assert_eq!(body["amount"], "25000");
    assert_eq!(body["currency"], "EUR", "the sandbox only accepts EUR");
    assert_eq!(body["externalId"], reference);
    assert_eq!(
        body["payee"],
        json!({ "partyIdType": "MSISDN", "partyId": "256772123456" })
    );
}

#[tokio::test]
async fn rejections_and_outages_are_reported() {
    let (adapter, _) = adapter().await;
    match adapter
        .transfer(&request(
            "0193b5a0-0000-7000-8000-0000000000a2",
            "0770000000",
            25000,
        ))
        .await
    {
        Err(ProviderError::Rejected { code, .. }) => assert_eq!(code, "PAYEE_NOT_FOUND"),
        other => panic!("expected a rejection, got {other:?}"),
    }
    // A 5xx is not a rejection: the transfer may or may not exist, so the
    // caller must ask for its status rather than treat it as failed.
    assert!(matches!(
        adapter
            .transfer(&request(
                "0193b5a0-0000-7000-8000-0000000000a3",
                "0772123456",
                999_999_999
            ))
            .await,
        Err(ProviderError::Transport(_))
    ));
    assert!(matches!(
        adapter
            .transfer(&request("not-a-uuid", "0772123456", 25000))
            .await,
        Err(ProviderError::Rejected { .. })
    ));
}

#[tokio::test]
async fn transfer_status_and_balance() {
    let (adapter, _) = adapter().await;
    assert_eq!(
        adapter.transfer_status("ref-1").await.expect("ok"),
        ProviderOutcome::Successful {
            provider_reference: "555".into()
        }
    );
    assert_eq!(
        adapter.transfer_status("ref-2").await.expect("ok"),
        ProviderOutcome::Failed {
            reason: "PAYEE_NOT_ALLOWED_TO_RECEIVE".into()
        }
    );
    assert_eq!(
        adapter.transfer_status("ref-3").await.expect("ok"),
        ProviderOutcome::Pending
    );
    assert_eq!(
        adapter.transfer_status("ref-4").await.expect("ok"),
        ProviderOutcome::Unknown
    );
    assert_eq!(
        adapter.balance().await.expect("balance"),
        AccountBalance {
            available: "125000".into(),
            currency: "UGX".into()
        }
    );
}

#[tokio::test]
async fn products_are_not_mixed_up() {
    let (payouts, _) = adapter().await;
    let collect = kivanta_providers::CollectionRequest {
        reference: "0193b5a0-0000-7000-8000-0000000000a4".into(),
        amount: Money::new(5000, Currency::Ugx),
        payer: Msisdn::parse_ug("0772123456").expect("phone"),
        description: "x".into(),
    };
    assert!(matches!(
        payouts.request_collection(&collect).await,
        Err(ProviderError::Rejected { code, .. }) if code == "wrong_product"
    ));
    let collection = MtnMomoAdapter::new(MtnMomoConfig {
        base_url: "http://127.0.0.1:9".into(),
        subscription_key: "s".into(),
        api_user: "u".into(),
        api_key: "k".into(),
        target_environment: "sandbox".into(),
        callback_url: None,
    });
    assert!(matches!(
        collection.balance().await,
        Err(ProviderError::Rejected { code, .. }) if code == "wrong_product"
    ));
}
