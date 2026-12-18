//! Creates an MTN MoMo **sandbox** API user and key and appends them to `.env`.
//!
//!   cargo run -p kivanta-providers --example mtn_sandbox_setup
//!   cargo run -p kivanta-providers --example mtn_sandbox_setup -- disbursement
//!
//! Needs the product's subscription key from momodeveloper.mtn.com in `.env`:
//! `MTN_MOMO_SUBSCRIPTION_KEY` (Collection) or
//! `MTN_MOMO_DISBURSEMENT_SUBSCRIPTION_KEY` (Disbursement). The API key is written to `.env` only and is
//! never printed. Production credentials are issued by MTN, not created here.

use std::io::Write;

use kivanta_providers::adapters::mtn::SANDBOX_BASE_URL;
use serde_json::json;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let prefix = match std::env::args().nth(1).as_deref() {
        None | Some("collection") => "MTN_MOMO",
        Some("disbursement") => "MTN_MOMO_DISBURSEMENT",
        Some(other) => return Err(format!("unknown product {other}").into()),
    };
    if std::env::var(format!("{prefix}_API_USER")).is_ok_and(|v| !v.is_empty()) {
        println!("{prefix}_API_USER is already set in .env; nothing to do.");
        return Ok(());
    }
    let key = std::env::var(format!("{prefix}_SUBSCRIPTION_KEY"))
        .map_err(|_| format!("set {prefix}_SUBSCRIPTION_KEY in .env first"))?;
    let http = reqwest::Client::new();
    let user = Uuid::new_v4().to_string();

    let res = http
        .post(format!("{SANDBOX_BASE_URL}/v1_0/apiuser"))
        .header("X-Reference-Id", &user)
        .header("Ocp-Apim-Subscription-Key", &key)
        .json(&json!({ "providerCallbackHost": "localhost" }))
        .send()
        .await?;
    if res.status().as_u16() != 201 {
        return Err(format!("creating the API user failed: HTTP {}", res.status()).into());
    }
    let res = http
        .post(format!("{SANDBOX_BASE_URL}/v1_0/apiuser/{user}/apikey"))
        .header("Ocp-Apim-Subscription-Key", &key)
        .header("Content-Length", "0")
        .send()
        .await?;
    if res.status().as_u16() != 201 {
        return Err(format!("creating the API key failed: HTTP {}", res.status()).into());
    }
    let api_key = res.json::<serde_json::Value>().await?["apiKey"]
        .as_str()
        .ok_or("no apiKey in MTN's response")?
        .to_owned();

    let mut env = std::fs::OpenOptions::new().append(true).open(".env")?;
    writeln!(
        env,
        "\n# MTN MoMo sandbox API user (created by mtn_sandbox_setup)\n{prefix}_API_USER={user}\n{prefix}_API_KEY={api_key}"
    )?;
    println!("Sandbox API user {user} created; credentials written to .env.");
    Ok(())
}
