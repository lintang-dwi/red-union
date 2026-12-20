//! Managed database metadata listing backed by Control Plane SQLite.

use axum::extract::{Query, State};
use axum::Json;
use red_union_auth::Permission;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::api::nodes::resolve_target_node;
use crate::app::AppState;

#[derive(Debug, Deserialize)]
pub struct ListDatabasesQuery {
    pub node_id: Option<Uuid>,
    pub engine: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ManagedDatabaseRecord {
    pub id: String,
    pub node_id: String,
    pub engine: String,
    pub database_name: String,
    pub username: String,
    pub host: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct ListDatabasesResponse {
    pub databases: Vec<ManagedDatabaseRecord>,
}

/// `GET /api/v1/databases` — Lists managed databases recorded in SQLite for a node/engine.
pub async fn list_databases(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<ListDatabasesQuery>,
) -> Result<Json<ListDatabasesResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    let engine = query.engine.as_deref().map(|e| e.trim().to_ascii_lowercase());

    let rows = match engine {
        Some(ref eng) if !eng.is_empty() => {
            sqlx::query(
                "SELECT id, node_id, engine, database_name, username, host, created_at
                 FROM managed_databases
                 WHERE node_id = ?1 AND engine = ?2
                 ORDER BY created_at DESC",
            )
            .bind(target.id.to_string())
            .bind(eng)
            .fetch_all(&state.db)
            .await?
        }
        _ => {
            sqlx::query(
                "SELECT id, node_id, engine, database_name, username, host, created_at
                 FROM managed_databases
                 WHERE node_id = ?1
                 ORDER BY created_at DESC",
            )
            .bind(target.id.to_string())
            .fetch_all(&state.db)
            .await?
        }
    };

    let mut databases = Vec::with_capacity(rows.len());
    for row in rows {
        databases.push(ManagedDatabaseRecord {
            id: row.try_get("id")?,
            node_id: row.try_get("node_id")?,
            engine: row.try_get("engine")?,
            database_name: row.try_get("database_name")?,
            username: row.try_get("username")?,
            host: row.try_get("host")?,
            created_at: row.try_get("created_at")?,
        });
    }

    Ok(Json(ListDatabasesResponse { databases }))
}
