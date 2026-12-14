//! Node inventory and capability management endpoints.

use axum::extract::{Path, State};
use axum::Json;
use red_union_auth::Permission;
use red_union_core::{NodeCapabilities, NodeRole, NodeSummary};
use serde::Serialize;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::app::AppState;

/// Resolved target node record used across node-scoped APIs.
#[derive(Debug, Clone)]
pub struct NodeTarget {
    pub id: Uuid,
    pub hostname: String,
    pub role: NodeRole,
    pub status: String,
}

impl NodeTarget {
    #[must_use]
    pub fn execution_target(&self) -> &'static str {
        match self.role {
            NodeRole::Master => "master_local",
            NodeRole::Agent => "remote_agent",
        }
    }

    #[must_use]
    pub fn role_str(&self) -> &'static str {
        match self.role {
            NodeRole::Master => "master",
            NodeRole::Agent => "agent",
        }
    }
}

/// Resolves an explicit `node_id` or defaults to the Master local node.
pub async fn resolve_target_node(
    pool: &SqlitePool,
    node_id: Option<Uuid>,
) -> Result<NodeTarget, ApiError> {
    let row = match node_id {
        Some(id) => {
            sqlx::query("SELECT id, hostname, role, status FROM nodes WHERE id = ?1 LIMIT 1")
                .bind(id.to_string())
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| ApiError::NotFound(format!("Target node '{id}' not found.")))?
        }
        None => sqlx::query(
            "SELECT id, hostname, role, status FROM nodes WHERE role = 'master' LIMIT 1",
        )
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::NotFound("Master node not registered.".to_string()))?,
    };

    let id_str: String = row.try_get("id")?;
    let id = Uuid::parse_str(&id_str)
        .map_err(|_| ApiError::Internal("corrupt node id in database".into()))?;
    let role = match row.try_get::<String, _>("role")?.as_str() {
        "master" => NodeRole::Master,
        "agent" => NodeRole::Agent,
        _ => return Err(ApiError::Internal("corrupt node role in database".into())),
    };

    Ok(NodeTarget {
        id,
        hostname: row.try_get("hostname")?,
        role,
        status: row.try_get("status")?,
    })
}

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
    AuthUser(principal): AuthUser,
) -> Result<Json<NodesListResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let nodes = red_union_database::list_nodes(&state.db).await?;
    Ok(Json(NodesListResponse { nodes }))
}

/// Returns declared service capabilities for a specific node.
pub async fn get_node_capabilities(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(node_id): Path<Uuid>,
) -> Result<Json<NodeCapabilitiesResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let _target = resolve_target_node(&state.db, Some(node_id)).await?;
    let capabilities = red_union_database::get_node_capabilities(&state.db, node_id).await?;
    Ok(Json(NodeCapabilitiesResponse {
        node_id,
        capabilities,
    }))
}

/// Updates declared service capabilities for a specific node.
pub async fn update_node_capabilities(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(node_id): Path<Uuid>,
    Json(payload): Json<NodeCapabilities>,
) -> Result<Json<NodeCapabilitiesResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let _target = resolve_target_node(&state.db, Some(node_id)).await?;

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
