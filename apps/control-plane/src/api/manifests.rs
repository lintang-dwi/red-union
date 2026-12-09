//! Software Center manifest catalog and audit trail endpoints.

use axum::extract::{Query, State};
use axum::Json;
use red_union_audit::AuditEvent;
use red_union_auth::Permission;
use red_union_package_manager::{load_manifests_from_dir, PackageManifest};
use serde::{Deserialize, Serialize};

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::app::AppState;

#[derive(Debug, Serialize)]
pub struct ManifestsListResponse {
    pub manifests: Vec<PackageManifest>,
}

/// `GET /api/v1/manifests` — Lists validated declarative package manifests with trust tiers.
pub async fn list_manifests(
    State(state): State<AppState>,
) -> Result<Json<ManifestsListResponse>, ApiError> {
    let manifests = load_manifests_from_dir(&state.manifests_dir)?;
    Ok(Json(ManifestsListResponse { manifests }))
}

#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct AuditListResponse {
    pub events: Vec<AuditEvent>,
}

/// `GET /api/v1/audit` — Operator/Admin only, lists sanitized append-only audit events.
pub async fn list_audit_events(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<AuditQuery>,
) -> Result<Json<AuditListResponse>, ApiError> {
    principal.require(Permission::ReadAuditLog)?;
    let limit = query.limit.unwrap_or(50);
    let events = red_union_audit::list_events(&state.db, limit).await?;
    Ok(Json(AuditListResponse { events }))
}
