//! Runs against the real Airtel Uganda staging API. Ignored by default; run with
//!
//!   cargo test -p kivanta-providers --test airtel_sandbox -- --ignored --nocapture
//!
//! after `AIRTEL_CLIENT_ID` and `AIRTEL_CLIENT_SECRET` are set in `.env`, and this
//! machine's IP is on the app's Server IP Allowed List. Set `AIRTEL_TEST_MSISDN`
//! (an Airtel number, e.g. 0752…) to also send a USSD payment prompt to it.
//! Nothing here prints keys.

use std::time::Duration;

use kivanta_core::money::{Currency, Money};
use kivanta_providers::{
    CollectionRequest, MobileMoneyProvider, Msisdn, PayoutProvider, ProviderOutcome,
    adapters::airtel::{AirtelMoneyAdapter, AirtelMoneyConfig},
};
use uuid::Uuid;

fn adapter() -> AirtelMoneyAdapter {
    dotenvy::dotenv().ok();
    let config = AirtelMoneyConfig::from_env()
        .expect("AIRTEL_CLIENT_ID / AIRTEL_CLIENT_SECRET not set in .env");
    assert!(config.is_sandbox(), "never run this against live");
    AirtelMoneyAdapter::new(config)
}

#[tokio::test]
#[ignore = "calls the real Airtel staging API"]
async fn sandbox_token_kyc_and_balance() {
    let adapter = adapter();
    adapter.check_credentials().await.expect("token");
    println!("token: ok");
    if let Ok(number) = std::env::var("AIRTEL_TEST_MSISDN") {
        let msisdn = Msisdn::parse_ug(&number).expect("AIRTEL_TEST_MSISDN is not a Ugandan number");
        let holder = adapter.account_holder(&msisdn).await.expect("kyc");
        println!(
            "kyc: {}",
            if holder.is_some() {
                "registered"
            } else {
                "not found"
            }
        );
    }
    match PayoutProvider::balance(&adapter).await {
        Ok(b) => println!("balance: {} {}", b.available, b.currency),
        Err(e) => println!("balance: {e}"),
    }
}

#[tokio::test]
#[ignore = "calls the real Airtel staging API"]
async fn sandbox_collection_round_trip() {
    let adapter = adapter();
    let Ok(number) = std::env::var("AIRTEL_TEST_MSISDN") else {
        println!("AIRTEL_TEST_MSISDN not set; skipped");
        return;
    };
    let reference = Uuid::new_v4().to_string();
    let accepted = adapter
        .request_collection(&CollectionRequest {
            reference: reference.clone(),
            amount: Money::new(500, Currency::Ugx),
            payer: Msisdn::parse_ug(&number).expect("valid"),
            description: "Kivanta sandbox test".into(),
        })
        .await
        .expect("request accepted");
    assert_eq!(accepted.provider_reference, reference);
    println!("collection: accepted");
    let mut last = ProviderOutcome::Unknown;
    for _ in 0..12 {
        tokio::time::sleep(Duration::from_secs(5)).await;
        last = adapter.collection_status(&reference).await.expect("status");
        if matches!(
            last,
            ProviderOutcome::Successful { .. } | ProviderOutcome::Failed { .. }
        ) {
            break;
        }
    }
    println!("collection status after up to a minute: {last:?}");
}
