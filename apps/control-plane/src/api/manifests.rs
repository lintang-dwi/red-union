//! Software Center manifest catalog and audit trail endpoints.

use axum::extract::{Query, State};
use axum::Json;
use red_union_audit::AuditEvent;
use red_union_auth::Permission;
use red_union_core::NodeRole;
use red_union_operation_executor::{AllowedBinary, CommandSpec};
use red_union_package_manager::{load_manifests_from_dir, PackageManifest};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::api::nodes::resolve_target_node;
use crate::app::AppState;

#[derive(Debug, Serialize)]
pub struct ManifestsListResponse {
    pub manifests: Vec<PackageManifest>,
}

#[derive(Debug, Deserialize)]
pub struct InstalledSoftwareQuery {
    pub node_id: Option<Uuid>,
}

/// `GET /api/v1/manifests` — Lists validated declarative package manifests with trust tiers.
pub async fn list_manifests(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<ManifestsListResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let manifests = load_manifests_from_dir(&state.manifests_dir)?;
    Ok(Json(ManifestsListResponse { manifests }))
}

#[derive(Debug, Serialize)]
pub struct InstalledSoftwareResponse {
    pub node_id: Uuid,
    pub hostname: String,
    pub node_role: &'static str,
    pub execution_target: &'static str,
    pub host_discovery_supported: bool,
    pub installed_manifests: Vec<String>,
    pub system_installed_manifests: Vec<String>,
    pub installed_php_versions: Vec<String>,
}

/// `GET /api/v1/software/installed` — Detects packages installed on the target node.
pub async fn get_installed_software(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<InstalledSoftwareQuery>,
) -> Result<Json<InstalledSoftwareResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    if target.role == NodeRole::Agent && target.status == "offline" {
        return Err(ApiError::NodeUnavailable(format!(
            "Worker node '{}' is offline.",
            target.hostname
        )));
    }

    let manifests = load_manifests_from_dir(&state.manifests_dir)?;
    let (installed_pkgs, host_discovery_supported) = if target.role == NodeRole::Master {
        let query_spec = CommandSpec {
            binary: AllowedBinary::DpkgQuery,
            args: vec!["-W".into(), "-f=${Package}\t${Status}\n".into()],
            timeout: Duration::from_secs(30),
        };
        match state.runner.run(&query_spec).await {
            Ok(output) if output.exit_code == 0 => {
                let mut set = std::collections::HashSet::new();
                for line in output.stdout.lines() {
                    if let Some((pkg, status)) = line.split_once('\t') {
                        if status.contains("install ok installed") {
                            set.insert(pkg.trim().to_string());
                        }
                    }
                }
                (set, true)
            }
            _ => (std::collections::HashSet::new(), false),
        }
    } else {
        // Remote Worker host `dpkg-query` is not fetched from Master to avoid cross-node leakage.
        (std::collections::HashSet::new(), false)
    };

    let job_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT parameters_json FROM jobs WHERE node_id = ?1 AND operation = 'package.install' AND state = 'succeeded'",
    )
    .bind(target.id.to_string())
    .fetch_all(&state.db)
    .await?;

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
        let on_host = host_discovery_supported
            && !m.install.packages.is_empty()
            && m.install
                .packages
                .iter()
                .all(|p| installed_pkgs.contains(p));
        if panel_installed_ids.contains(&m.package.id) && (!host_discovery_supported || on_host) {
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
        node_id: target.id,
        hostname: target.hostname.clone(),
        node_role: target.role_str(),
        execution_target: target.execution_target(),
        host_discovery_supported,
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
