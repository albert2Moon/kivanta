//! Runs against the real MTN MoMo sandbox. Ignored by default; run with
//!
//!   cargo test -p kivanta-providers --test mtn_sandbox -- --ignored
//!
//! after `MTN_MOMO_*` is set in `.env` (see the `mtn_sandbox_setup` example).
//! Sandbox payer numbers come from MTN's documentation: 46733123450 always fails,
//! and most other numbers succeed.

use std::time::Duration;

use kivanta_core::money::{Currency, Money};
use kivanta_providers::{
    CollectionRequest, MobileMoneyProvider, Msisdn, ProviderOutcome,
    adapters::mtn::{MtnMomoAdapter, MtnMomoConfig},
};
use uuid::Uuid;

async fn final_outcome(adapter: &MtnMomoAdapter, reference: &str) -> ProviderOutcome {
    for _ in 0..15 {
        match adapter.collection_status(reference).await.expect("status") {
            ProviderOutcome::Pending | ProviderOutcome::Unknown => {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            done => return done,
        }
    }
    panic!("no final status from the sandbox in 30 seconds");
}

#[tokio::test]
#[ignore = "calls the real MTN sandbox"]
async fn sandbox_request_to_pay_round_trip() {
    dotenvy::dotenv().ok();
    let config = MtnMomoConfig::from_env().expect("MTN_MOMO_* not set in .env");
    assert_eq!(
        config.target_environment, "sandbox",
        "never run this against live"
    );
    let adapter = MtnMomoAdapter::new(config);

    let reference = Uuid::new_v4().to_string();
    let request = CollectionRequest {
        reference: reference.clone(),
        amount: Money::new(500, Currency::Ugx),
        payer: Msisdn::parse_ug("0772123456").expect("phone"),
        description: "Kivanta sandbox test".into(),
    };
    adapter
        .request_collection(&request)
        .await
        .expect("accepted");
    adapter
        .request_collection(&request)
        .await
        .expect("retry is idempotent");
    assert!(matches!(
        final_outcome(&adapter, &reference).await,
        ProviderOutcome::Successful { .. }
    ));
}

#[tokio::test]
#[ignore = "calls the real MTN sandbox"]
async fn sandbox_disbursement_transfer_round_trip() {
    use kivanta_providers::{PayoutProvider, TransferRequest};

    dotenvy::dotenv().ok();
    let config =
        MtnMomoConfig::disbursement_from_env().expect("MTN_MOMO_DISBURSEMENT_* not set in .env");
    assert_eq!(
        config.target_environment, "sandbox",
        "never run this against live"
    );
    let adapter = MtnMomoAdapter::disbursement(config);
    adapter.balance().await.expect("balance");

    let reference = Uuid::new_v4().to_string();
    let request = TransferRequest {
        reference: reference.clone(),
        amount: Money::new(10_000, Currency::Ugx),
        payee: Msisdn::parse_ug("0772123456").expect("phone"),
        note: "Kivanta sandbox payout".into(),
    };
    adapter.transfer(&request).await.expect("accepted");
    adapter
        .transfer(&request)
        .await
        .expect("retry is idempotent");
    let mut outcome = ProviderOutcome::Unknown;
    for _ in 0..15 {
        outcome = adapter.transfer_status(&reference).await.expect("status");
        if !matches!(outcome, ProviderOutcome::Pending | ProviderOutcome::Unknown) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    assert!(
        matches!(outcome, ProviderOutcome::Successful { .. }),
        "{outcome:?}"
    );
}
