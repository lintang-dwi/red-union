//! Node inventory endpoints.

use axum::extract::State;
use axum::Json;
use red_union_core::NodeSummary;
use serde::Serialize;

use crate::api::error::ApiError;
use crate::app::AppState;

/// Response envelope for `GET /api/v1/nodes`.
#[derive(Debug, Serialize)]
pub struct NodesListResponse {
    pub nodes: Vec<NodeSummary>,
}

/// Lists all registered nodes (Master local node + enrolled remote Agents).
pub async fn list_nodes(
    State(state): State<AppState>,
) -> Result<Json<NodesListResponse>, ApiError> {
    let nodes = red_union_database::list_nodes(&state.db).await?;
    Ok(Json(NodesListResponse { nodes }))
}
