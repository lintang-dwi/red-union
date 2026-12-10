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

#[derive(Debug, Serialize)]
pub struct InstalledSoftwareResponse {
    pub installed_manifests: Vec<String>,
    pub system_installed_manifests: Vec<String>,
    pub installed_php_versions: Vec<String>,
}

/// `GET /api/v1/software/installed` — Detects packages installed via panel jobs and host `dpkg-query`.
pub async fn get_installed_software(
    State(state): State<AppState>,
) -> Result<Json<InstalledSoftwareResponse>, ApiError> {
    let manifests = load_manifests_from_dir(&state.manifests_dir)?;
    let output = tokio::process::Command::new("dpkg-query")
        .args(["-W", "-f=${Package}\t${Status}\n"])
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("failed to query dpkg-query: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut installed_pkgs = std::collections::HashSet::new();
    for line in stdout.lines() {
        if let Some((pkg, status)) = line.split_once('\t') {
            if status.contains("install ok installed") {
                installed_pkgs.insert(pkg.trim().to_string());
            }
        }
    }

    let job_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT parameters_json FROM jobs WHERE operation = 'package.install' AND state = 'succeeded'",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|e| ApiError::Internal(format!("failed to query installed jobs: {e}")))?;

    let mut panel_installed_ids = std::collections::HashSet::new();
    for (params_json,) in job_rows {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&params_json) {
            if let Some(id) = val.get("manifest_id").and_then(|v| v.as_str()) {
                panel_installed_ids.insert(id.to_string());
            }
        }
    }

    let mut installed_manifests = Vec::new();
    let mut system_installed_manifests = Vec::new();

    for m in manifests {
        let on_host = !m.install.packages.is_empty()
            && m.install.packages.iter().all(|p| installed_pkgs.contains(p));
        if panel_installed_ids.contains(&m.package.id) && on_host {
            installed_manifests.push(m.package.id);
        } else if on_host {
            system_installed_manifests.push(m.package.id);
        }
    }

    let php_versions = ["7.4", "8.0", "8.1", "8.2", "8.3", "8.4"];
    let installed_php_versions = php_versions
        .into_iter()
        .filter(|ver| {
            installed_pkgs.contains(&format!("php{ver}-fpm"))
                || installed_pkgs.contains(&format!("php{ver}-cli"))
        })
        .map(str::to_string)
        .collect();

    Ok(Json(InstalledSoftwareResponse {
        installed_manifests,
        system_installed_manifests,
        installed_php_versions,
    }))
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
