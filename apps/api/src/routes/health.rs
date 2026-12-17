use axum::{extract::State, http::StatusCode, response::IntoResponse};
use serde::Serialize;

use crate::{extract::Json, state::AppState};

#[derive(Serialize, utoipa::ToSchema)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub version: &'static str,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ReadinessResponse {
    pub status: &'static str,
    pub checks: ReadinessChecks,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ReadinessChecks {
    pub database: &'static str,
    pub migrations: &'static str,
}

/// Liveness: the process is running. Does not touch dependencies.
#[utoipa::path(get, operation_id = "health", path = "/health", tag = "system",
    responses((status = 200, body = HealthResponse)))]
pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "kivanta-api",
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// Readiness: the database is reachable and all migrations are applied.
#[utoipa::path(get, operation_id = "health_ready", path = "/ready", tag = "system",
    responses((status = 200, body = ReadinessResponse), (status = 503, body = ReadinessResponse)))]
pub async fn ready(State(state): State<AppState>) -> impl IntoResponse {
    let database_ok = kivanta_database::ping(&state.db).await.is_ok();
    let migrations_ok = database_ok
        && kivanta_database::migrations_current(&state.db)
            .await
            .unwrap_or(false);
    let ready = database_ok && migrations_ok;
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let label = |ok: bool| if ok { "ok" } else { "failing" };
    (
        status,
        Json(ReadinessResponse {
            status: if ready { "ready" } else { "not_ready" },
            checks: ReadinessChecks {
                database: label(database_ok),
                migrations: label(migrations_ok),
            },
        }),
    )
}
