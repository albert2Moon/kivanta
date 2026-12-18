//! Records requests made with API keys (metadata only) for Request logs.

use std::time::Instant;

use axum::{
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};
use kivanta_projects::request_logs::{self, NewRequestLog};

use crate::{extract::ApiKeySlot, state::AppState};

pub async fn log_api_requests(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    let slot = ApiKeySlot::default();
    req.extensions_mut().insert(slot.clone());
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| {
            let p = p.as_str();
            if p.starts_with("/v1") {
                p.to_owned()
            } else {
                format!("/v1{p}")
            }
        })
        .unwrap_or_default();
    let method = req.method().as_str().to_owned();
    let request_id = req
        .headers()
        .get(crate::app::REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let started = Instant::now();
    let response = next.run(req).await;
    if let Some(principal) = slot.0.get().cloned() {
        let status = response.status().as_u16();
        let duration_ms = started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
        let pool = state.db.clone();
        // Never delays or fails the caller's request.
        tokio::spawn(async move {
            let log = NewRequestLog {
                principal: &principal,
                method: &method,
                route: &route,
                status,
                duration_ms,
                request_id: request_id.as_deref(),
            };
            if let Err(err) = request_logs::record(&pool, log).await {
                tracing::warn!(error = ?err, "could not record request log");
            }
        });
    }
    response
}
