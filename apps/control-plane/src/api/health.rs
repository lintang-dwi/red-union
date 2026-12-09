//! Health and readiness endpoints.

use axum::extract::State;
use axum::Json;
use serde::Serialize;

use crate::api::error::ApiError;
use crate::app::AppState;

/// Health response returned by `GET /api/v1/health`.
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub version: &'static str,
    pub database: &'static str,
}

/// Verifies Control Plane liveness and SQLite connectivity.
pub async fn health_check(State(state): State<AppState>) -> Result<Json<HealthResponse>, ApiError> {
    sqlx::query("SELECT 1;")
        .execute(&state.db)
        .await
        .map_err(red_union_database::DatabaseError::from)?;

    Ok(Json(HealthResponse {
        status: "ok",
        service: "red-union-control-plane",
        version: env!("CARGO_PKG_VERSION"),
        database: "ok",
    }))
}
