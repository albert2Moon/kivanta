//! Against the real Africa's Talking sandbox. Ignored by default; run with
//! `cargo test -p kivanta-notifications --test africastalking_sandbox -- --ignored`
//! after putting `AFRICASTALKING_USERNAME=sandbox` and `AFRICASTALKING_API_KEY`
//! in `.env`. The message shows in the sandbox simulator, not on a real phone.

use kivanta_notifications::{
    SmsMessage, SmsSender,
    africastalking::{AfricasTalkingConfig, AfricasTalkingSms},
};

#[tokio::test]
#[ignore = "calls the Africa's Talking sandbox"]
async fn sends_through_the_sandbox() {
    let _ = dotenvy::dotenv();
    let config = AfricasTalkingConfig::from_env().expect("AFRICASTALKING_* in .env");
    assert!(config.is_sandbox(), "only run against the sandbox");
    let receipt = AfricasTalkingSms::new(config)
        .send_sms(&SmsMessage {
            to: "256772123456".into(),
            body: "Kivanta sandbox test".into(),
        })
        .await
        .expect("accepted by the sandbox");
    assert!(receipt.provider_message_id.is_some());
}
