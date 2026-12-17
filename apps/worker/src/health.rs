use std::net::SocketAddr;

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use kivanta_database::PgPool;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

pub async fn serve(
    addr: SocketAddr,
    pool: PgPool,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let app = Router::new()
        .route(
            "/health",
            get(|| async { Json(json!({ "status": "ok", "service": "kivanta-worker" })) }),
        )
        .route("/ready", get(ready))
        .with_state(pool);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "worker health server listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown.cancelled_owned())
        .await?;
    Ok(())
}

async fn ready(State(pool): State<PgPool>) -> (StatusCode, Json<Value>) {
    match kivanta_database::ping(&pool).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "status": "ready" }))),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "status": "not_ready" })),
        ),
    }
}
