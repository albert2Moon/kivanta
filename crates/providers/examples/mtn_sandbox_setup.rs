//! Creates an MTN MoMo **sandbox** API user and key and appends them to `.env`.
//!
//!   cargo run -p kivanta-providers --example mtn_sandbox_setup
//!
//! Needs `MTN_MOMO_SUBSCRIPTION_KEY` (Collection product, from
//! momodeveloper.mtn.com) in `.env`. The API key is written to `.env` only and is
//! never printed. Production credentials are issued by MTN, not created here.

use std::io::Write;

use kivanta_providers::adapters::mtn::SANDBOX_BASE_URL;
use serde_json::json;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    if std::env::var("MTN_MOMO_API_USER").is_ok_and(|v| !v.is_empty()) {
        println!("MTN_MOMO_API_USER is already set in .env; nothing to do.");
        return Ok(());
    }
    let key = std::env::var("MTN_MOMO_SUBSCRIPTION_KEY")
        .map_err(|_| "set MTN_MOMO_SUBSCRIPTION_KEY in .env first")?;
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
        "\n# MTN MoMo sandbox API user (created by mtn_sandbox_setup)\nMTN_MOMO_API_USER={user}\nMTN_MOMO_API_KEY={api_key}\nMTN_MOMO_TARGET_ENVIRONMENT=sandbox"
    )?;
    println!("Sandbox API user {user} created; credentials written to .env.");
    Ok(())
}
