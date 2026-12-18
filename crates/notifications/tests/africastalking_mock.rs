//! Africa's Talking adapter against a local fake of the messaging API.

use axum::{Form, Json, Router, http::HeaderMap, routing::post};
use kivanta_notifications::{
    NotificationError, SmsMessage, SmsSender,
    africastalking::{AfricasTalkingConfig, AfricasTalkingSms},
};
use serde_json::{Value, json};
use std::collections::HashMap;

async fn messaging(headers: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Json<Value> {
    assert_eq!(
        headers.get("apikey").and_then(|v| v.to_str().ok()),
        Some("test-key")
    );
    assert_eq!(form.get("username").map(String::as_str), Some("sandbox"));
    let to = form.get("to").cloned().unwrap_or_default();
    let (code, status) = match to.as_str() {
        "+256772123456" => (101, "Success"),
        "+256772000000" => (403, "InvalidPhoneNumber"),
        _ => (500, "InternalServerError"),
    };
    Json(
        json!({ "SMSMessageData": { "Message": "Sent to 1/1", "Recipients": [
            { "statusCode": code, "number": to, "status": status, "cost": "UGX 20", "messageId": "ATXid_42" }
        ]}}),
    )
}

#[tokio::test]
async fn sends_and_classifies_refusals() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().route("/version1/messaging", post(messaging)),
        )
        .await
        .expect("serve");
    });
    let sms = AfricasTalkingSms::new(AfricasTalkingConfig {
        username: "sandbox".into(),
        api_key: "test-key".into(),
        sender_id: None,
        base_url: format!("http://{addr}"),
    });
    let send = |to: &str| SmsMessage {
        to: to.into(),
        body: "hello".into(),
    };
    let receipt = sms.send_sms(&send("256772123456")).await.expect("sent");
    assert_eq!(receipt.provider_message_id.as_deref(), Some("ATXid_42"));
    assert!(receipt.delivered_to_provider);
    assert!(matches!(
        sms.send_sms(&send("256772000000")).await,
        Err(NotificationError::InvalidRecipient)
    ));
    assert!(matches!(
        sms.send_sms(&send("256772999999")).await,
        Err(NotificationError::Temporary(_))
    ));
}

#[test]
fn config_never_prints_the_key() {
    let config = AfricasTalkingConfig {
        username: "sandbox".into(),
        api_key: "secret-value".into(),
        sender_id: None,
        base_url: "x".into(),
    };
    assert!(!format!("{config:?}").contains("secret-value"));
}
