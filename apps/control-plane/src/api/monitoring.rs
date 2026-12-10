//! Fleet monitoring and threshold alert endpoints (Phase 5).

use axum::extract::State;
use axum::Json;
use red_union_monitoring::{list_fleet_snapshots, record_master_snapshot, NodeMetricSnapshot};
use serde::Serialize;

use crate::api::error::ApiError;
use crate::app::AppState;

#[derive(Debug, Serialize)]
pub struct MonitoringResponse {
    pub snapshots: Vec<NodeMetricSnapshot>,
}

/// `GET /api/v1/monitoring` — Returns latest node resource snapshots and active alerts.
pub async fn get_monitoring(
    State(state): State<AppState>,
) -> Result<Json<MonitoringResponse>, ApiError> {
    if let Err(err) = record_master_snapshot(&state.db).await {
        tracing::warn!(error = %err, "failed to record master-local monitoring snapshot");
    }
    let snapshots = list_fleet_snapshots(&state.db)
        .await
        .map_err(|e| ApiError::Internal(format!("monitoring query failed: {e}")))?;
    Ok(Json(MonitoringResponse { snapshots }))
}
