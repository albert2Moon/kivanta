//! Payment reconciliation and webhook delivery loops.

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use kivanta_config::{AppEnv, WorkerConfig};
use kivanta_database::PgPool;
use kivanta_payments::{
    deliveries::{self, DueDelivery},
    engine,
    provider_credentials::ProviderRegistry,
};
use tokio_util::sync::CancellationToken;

const DELIVERY_TIMEOUT: Duration = Duration::from_secs(10);

/// Checks due payments with their provider until shutdown.
pub async fn reconcile(
    pool: PgPool,
    config: WorkerConfig,
    providers: Arc<ProviderRegistry>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    loop {
        let worked =
            match engine::reconcile_due(&pool, &providers.payments(), config.batch_size).await {
                Ok(n) => n,
                Err(err) => {
                    tracing::error!(error = ?err, "payment reconciliation batch failed");
                    0
                }
            };
        if worked == 0 {
            tokio::select! {
                () = shutdown.cancelled() => return Ok(()),
                () = tokio::time::sleep(config.poll_interval) => {}
            }
        } else if shutdown.is_cancelled() {
            return Ok(());
        }
    }
}

/// Sends due webhook deliveries until shutdown.
pub async fn deliver(
    pool: PgPool,
    config: WorkerConfig,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    // Private and internal addresses are only reachable from local development.
    let allow_private = matches!(config.env, AppEnv::Development | AppEnv::Test);
    let key = kivanta_webhooks::SecretsKey::new(config.secrets_key.expose());
    loop {
        let due = match deliveries::claim_due(&pool, config.batch_size).await {
            Ok(due) => due,
            Err(err) => {
                tracing::error!(error = ?err, "claiming webhook deliveries failed");
                Vec::new()
            }
        };
        let count = due.len();
        for delivery in due {
            let result = match delivery.signing_secrets(&key) {
                Ok(secrets) => send(&delivery, &secrets, allow_private).await,
                Err(_) => Err((
                    None,
                    "the signing secret could not be decrypted; check SECRETS_ENCRYPTION_KEY"
                        .to_owned(),
                )),
            };
            let recorded = match result {
                Ok(code) => deliveries::mark_delivered(&pool, delivery.id, code).await,
                Err((code, error)) => {
                    tracing::warn!(delivery_id = %delivery.id, attempt = delivery.attempts, error, "webhook delivery failed");
                    deliveries::mark_attempt_failed(&pool, &delivery, code, &error).await
                }
            };
            if let Err(err) = recorded {
                tracing::error!(error = ?err, "recording webhook delivery failed");
            }
        }
        if count == 0 {
            tokio::select! {
                () = shutdown.cancelled() => return Ok(()),
                () = tokio::time::sleep(config.poll_interval) => {}
            }
        } else if shutdown.is_cancelled() {
            return Ok(());
        }
    }
}

/// True for addresses on the public internet.
fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && b == 0)
                || (a == 198 && (18..=19).contains(&b))
                || a >= 224)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80)
        }
    }
}

/// POSTs one signed delivery. Returns the status code, or the code and an error.
async fn send(
    delivery: &DueDelivery,
    secrets: &[String],
    allow_private: bool,
) -> Result<u16, (Option<u16>, String)> {
    let url = reqwest::Url::parse(&delivery.url).map_err(|_| (None, "invalid URL".to_owned()))?;
    let host = url
        .host_str()
        .ok_or((None, "URL has no host".to_owned()))?
        .to_owned();
    let port = url.port_or_known_default().unwrap_or(443);
    // Resolve once, check the address, and connect to exactly that address so a
    // DNS change between the check and the request cannot redirect it (SSRF).
    let addr: SocketAddr = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| (None, "could not resolve host".to_owned()))?
        .next()
        .ok_or((None, "could not resolve host".to_owned()))?;
    if !allow_private && !is_public(addr.ip()) {
        return Err((None, "the URL resolves to a private address".to_owned()));
    }
    let client = reqwest::Client::builder()
        .timeout(DELIVERY_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .resolve(&host, addr)
        .build()
        .map_err(|e| (None, e.to_string()))?;

    let body = serde_json::to_vec(&delivery.payload).map_err(|e| (None, e.to_string()))?;
    let secrets: Vec<&[u8]> = secrets.iter().map(String::as_bytes).collect();
    let signature = kivanta_webhooks::sign_all(&secrets, chrono::Utc::now().timestamp(), &body);
    let response = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("User-Agent", "Kivanta-Webhooks/1")
        .header(kivanta_webhooks::SIGNATURE_HEADER, signature)
        .header("Kivanta-Event-Id", delivery.id.to_string())
        .body(body)
        .send()
        .await
        .map_err(|e| {
            let reason = if e.is_timeout() {
                "timed out"
            } else {
                "connection failed"
            };
            (None, reason.to_owned())
        })?;
    let code = response.status().as_u16();
    if response.status().is_success() {
        Ok(code)
    } else {
        Err((Some(code), format!("endpoint answered HTTP {code}")))
    }
}

#[cfg(test)]
mod tests {
    use super::{DueDelivery, is_public, send};
    use axum::{Router, body::Bytes, http::HeaderMap, routing::post};

    #[tokio::test]
    async fn deliveries_are_signed_and_private_targets_refused() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(HeaderMap, Bytes)>();
        let app = Router::new().route(
            "/hook",
            post(move |headers: HeaderMap, body: Bytes| {
                let tx = tx.clone();
                async move {
                    let _ = tx.send((headers, body));
                    "ok"
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move { axum::serve(listener, app).await });

        let delivery = DueDelivery {
            id: uuid::Uuid::now_v7(),
            endpoint_id: uuid::Uuid::now_v7(),
            url: format!("http://{addr}/hook"),
            legacy_secret: None,
            secret_sealed: None,
            previous_secret_sealed: None,
            payload: serde_json::json!({ "type": "payment.succeeded" }),
            attempts: 1,
        };
        let secrets = vec!["whsec_test".to_owned(), "whsec_old".to_owned()];
        assert!(
            send(&delivery, &secrets, false).await.is_err(),
            "loopback refused outside development"
        );
        assert_eq!(send(&delivery, &secrets, true).await, Ok(200));
        let (headers, body) = rx.recv().await.expect("received");
        let signature = headers["kivanta-signature"].to_str().expect("header");
        let now = chrono::Utc::now().timestamp();
        assert!(kivanta_webhooks::verify(b"whsec_test", signature, &body, now, 300).is_ok());
        assert!(kivanta_webhooks::verify(b"whsec_old", signature, &body, now, 300).is_ok());
        assert_eq!(
            headers["kivanta-event-id"].to_str().expect("id"),
            delivery.id.to_string()
        );
    }

    #[test]
    fn private_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public(ip.parse().expect("ip")), "{ip}");
        }
        for ip in ["8.8.8.8", "41.210.0.1", "2001:4860:4860::8888"] {
            assert!(is_public(ip.parse().expect("ip")), "{ip}");
        }
    }
}
