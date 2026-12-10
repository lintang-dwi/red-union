//! Node inventory and capability management endpoints.

use axum::extract::{Path, State};
use axum::Json;
use red_union_auth::Permission;
use red_union_core::{NodeCapabilities, NodeSummary};
use serde::Serialize;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::app::AppState;

/// Response envelope for `GET /api/v1/nodes`.
#[derive(Debug, Serialize)]
pub struct NodesListResponse {
    pub nodes: Vec<NodeSummary>,
}

/// Response envelope for `GET/PUT /api/v1/nodes/{node_id}/capabilities`.
#[derive(Debug, Serialize)]
pub struct NodeCapabilitiesResponse {
    pub node_id: Uuid,
    pub capabilities: NodeCapabilities,
}

/// Lists all registered nodes (Master local node + enrolled remote Agents).
pub async fn list_nodes(
    State(state): State<AppState>,
) -> Result<Json<NodesListResponse>, ApiError> {
    let nodes = red_union_database::list_nodes(&state.db).await?;
    Ok(Json(NodesListResponse { nodes }))
}

/// Returns declared service capabilities for a specific node.
pub async fn get_node_capabilities(
    State(state): State<AppState>,
    Path(node_id): Path<Uuid>,
) -> Result<Json<NodeCapabilitiesResponse>, ApiError> {
    let capabilities = red_union_database::get_node_capabilities(&state.db, node_id).await?;
    Ok(Json(NodeCapabilitiesResponse {
        node_id,
        capabilities,
    }))
}

/// Updates declared service capabilities for a specific node (requires `ManageNodes` permission).
pub async fn update_node_capabilities(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(node_id): Path<Uuid>,
    Json(payload): Json<NodeCapabilities>,
) -> Result<Json<NodeCapabilitiesResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;

    if payload.roles.is_empty() {
        return Err(ApiError::BadRequest(
            "node must have at least one service role".to_string(),
        ));
    }

    red_union_database::upsert_node_capabilities(&state.db, node_id, &payload).await?;

    let _ = red_union_audit::record_event(
        &state.db,
        &principal.username,
        Some(node_id),
        "node.capabilities.update",
        &serde_json::json!({ "roles": payload.roles }),
        "succeeded",
        None,
    )
    .await;

    Ok(Json(NodeCapabilitiesResponse {
        node_id,
        capabilities: payload,
    }))
}
