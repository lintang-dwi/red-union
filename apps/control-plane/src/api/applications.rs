//! Unified Application Management (UAM) API endpoints.

use axum::extract::{Path, Query, State};
use axum::Json;
use red_union_package_manager::load_manifests_from_dir;
use serde::{Deserialize, Serialize};

use crate::api::error::ApiError;
use crate::app::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct ApplicationCapabilities {
    pub service_control: bool,
    pub reload: bool,
    pub startup_control: bool,
    pub version_switch: bool,
    pub configuration: bool,
    pub config_validation: bool,
    pub config_rollback: bool,
    pub error_logs: bool,
    pub access_logs: bool,
    pub optimization: bool,
    pub health_check: bool,
    pub alarm: bool,
    pub watchdog: bool,
    pub port_management: bool,
    pub user_management: bool,
    pub persistence: bool,
    pub public_access: bool,
}

#[derive(Debug, Serialize)]
pub struct ApplicationSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: String,
    pub capabilities: ApplicationCapabilities,
}

#[derive(Debug, Serialize)]
pub struct ApplicationsListResponse {
    pub applications: Vec<ApplicationSummary>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationStatusResponse {
    pub id: String,
    pub service_name: Option<String>,
    pub state: String,
    pub health: String,
    pub pid: Option<u32>,
    pub startup_enabled: Option<bool>,
    pub active_since: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationLogsResponse {
    pub id: String,
    pub path: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationConfigResponse {
    pub id: String,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveConfigRequest {
    pub content: String,
}

#[derive(Debug, Serialize)]
pub struct ConfigValidationResponse {
    pub id: String,
    pub valid: bool,
    pub output: String,
}

#[derive(Debug, Serialize)]
pub struct ConfigHistoryResponse {
    pub id: String,
    pub backups: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct RestoreConfigRequest {
    pub backup_name: String,
}

#[derive(Debug, Deserialize)]
pub struct LogsQuery {
    #[serde(rename = "type")]
    pub log_type: Option<String>,
    pub q: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationHealthResponse {
    pub id: String,
    pub overall: String,
    pub systemd_active: bool,
    pub process_running: bool,
    pub config_valid: Option<bool>,
    pub listening_ports: Vec<u16>,
}

/// Returns the capability definition for a given application ID.
#[must_use]
pub fn capabilities_for(app_id: &str) -> ApplicationCapabilities {
    match app_id {
        "nginx" | "apache2" => ApplicationCapabilities {
            service_control: true,
            reload: true,
            startup_control: true,
            version_switch: false,
            configuration: true,
            config_validation: true,
            config_rollback: false,
            error_logs: true,
            access_logs: true,
            optimization: true,
            health_check: true,
            alarm: true,
            watchdog: true,
            port_management: true,
            user_management: false,
            persistence: false,
            public_access: false,
        },
        "php-8.2" | "php-8.3" => ApplicationCapabilities {
            service_control: true,
            reload: true,
            startup_control: true,
            version_switch: true,
            configuration: true,
            config_validation: true,
            config_rollback: false,
            error_logs: true,
            access_logs: false,
            optimization: true,
            health_check: true,
            alarm: true,
            watchdog: true,
            port_management: false,
            user_management: false,
            persistence: false,
            public_access: false,
        },
        "mysql-server" | "mariadb-server" => ApplicationCapabilities {
            service_control: true,
            reload: false,
            startup_control: true,
            version_switch: false,
            configuration: true,
            config_validation: false,
            config_rollback: false,
            error_logs: true,
            access_logs: false,
            optimization: true,
            health_check: true,
            alarm: true,
            watchdog: true,
            port_management: true,
            user_management: true,
            persistence: false,
            public_access: false,
        },
        "postgresql" => ApplicationCapabilities {
            service_control: true,
            reload: true,
            startup_control: true,
            version_switch: false,
            configuration: true,
            config_validation: false,
            config_rollback: false,
            error_logs: true,
            access_logs: false,
            optimization: false,
            health_check: true,
            alarm: true,
            watchdog: true,
            port_management: true,
            user_management: false,
            persistence: false,
            public_access: false,
        },
        "redis-server" => ApplicationCapabilities {
            service_control: true,
            reload: false,
            startup_control: true,
            version_switch: false,
            configuration: true,
            config_validation: false,
            config_rollback: false,
            error_logs: true,
            access_logs: false,
            optimization: true,
            health_check: true,
            alarm: true,
            watchdog: true,
            port_management: true,
            user_management: false,
            persistence: true,
            public_access: false,
        },
        "memcached" => ApplicationCapabilities {
            service_control: true,
            reload: false,
            startup_control: true,
            version_switch: false,
            configuration: true,
            config_validation: false,
            config_rollback: false,
            error_logs: false,
            access_logs: false,
            optimization: false,
            health_check: true,
            alarm: true,
            watchdog: true,
            port_management: true,
            user_management: false,
            persistence: false,
            public_access: false,
        },
        _ => ApplicationCapabilities {
            service_control: false,
            reload: false,
            startup_control: false,
            version_switch: false,
            configuration: false,
            config_validation: false,
            config_rollback: false,
            error_logs: false,
            access_logs: false,
            optimization: false,
            health_check: true,
            alarm: false,
            watchdog: false,
            port_management: false,
            user_management: false,
            persistence: false,
            public_access: false,
        },
    }
}

fn systemd_unit_for(app_id: &str) -> Option<&'static str> {
    match app_id {
        "nginx" => Some("nginx.service"),
        "apache2" => Some("apache2.service"),
        "php-8.2" => Some("php8.2-fpm.service"),
        "php-8.3" => Some("php8.3-fpm.service"),
        "mysql-server" => Some("mysql.service"),
        "mariadb-server" => Some("mariadb.service"),
        "postgresql" => Some("postgresql.service"),
        "redis-server" => Some("redis-server.service"),
        "memcached" => Some("memcached.service"),
        _ => None,
    }
}

fn allowlisted_log_path(app_id: &str) -> Option<&'static str> {
    match app_id {
        "nginx" => Some("/var/log/nginx/error.log"),
        "apache2" => Some("/var/log/apache2/error.log"),
        "php-8.2" => Some("/var/log/php8.2-fpm.log"),
        "php-8.3" => Some("/var/log/php8.3-fpm.log"),
        "mysql-server" | "mariadb-server" => Some("/var/log/mysql/error.log"),
        "redis-server" => Some("/var/log/redis/redis-server.log"),
        _ => None,
    }
}

fn allowlisted_config_path(app_id: &str) -> Option<&'static str> {
    match app_id {
        "nginx" => Some("/etc/nginx/nginx.conf"),
        "apache2" => Some("/etc/apache2/apache2.conf"),
        "php-8.2" => Some("/etc/php/8.2/fpm/php.ini"),
        "php-8.3" => Some("/etc/php/8.3/fpm/php.ini"),
        "mysql-server" => Some("/etc/mysql/mysql.conf.d/mysqld.cnf"),
        "mariadb-server" => Some("/etc/mysql/mariadb.conf.d/50-server.cnf"),
        "postgresql" => Some("/etc/postgresql/16/main/postgresql.conf"),
        "redis-server" => Some("/etc/redis/redis.conf"),
        "memcached" => Some("/etc/memcached.conf"),
        _ => None,
    }
}

/// `GET /api/v1/applications`
pub async fn list_applications(
    State(state): State<AppState>,
) -> Result<Json<ApplicationsListResponse>, ApiError> {
    let manifests = load_manifests_from_dir(&state.manifests_dir)?;
    let applications = manifests
        .into_iter()
        .map(|m| {
            let caps = capabilities_for(&m.package.id);
            ApplicationSummary {
                id: m.package.id,
                name: m.package.name,
                version: m.package.version,
                category: m.package.category,
                capabilities: caps,
            }
        })
        .collect();
    Ok(Json(ApplicationsListResponse { applications }))
}

/// `GET /api/v1/applications/{id}/capabilities`
pub async fn get_capabilities(
    Path(id): Path<String>,
) -> Result<Json<ApplicationCapabilities>, ApiError> {
    Ok(Json(capabilities_for(&id)))
}

/// `GET /api/v1/applications/{id}/status`
pub async fn get_status(
    Path(id): Path<String>,
) -> Result<Json<ApplicationStatusResponse>, ApiError> {
    let Some(unit) = systemd_unit_for(&id) else {
        return Ok(Json(ApplicationStatusResponse {
            id,
            service_name: None,
            state: "unknown".to_string(),
            health: "unknown".to_string(),
            pid: None,
            startup_enabled: None,
            active_since: None,
        }));
    };

    let output = tokio::process::Command::new("systemctl")
        .args([
            "show",
            unit,
            "--property=ActiveState,MainPID,UnitFileState,ActiveEnterTimestamp",
        ])
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("systemctl show failed: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut active_state = "unknown".to_string();
    let mut pid: Option<u32> = None;
    let mut startup_enabled: Option<bool> = None;
    let mut active_since: Option<String> = None;

    for line in stdout.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k {
                "ActiveState" => {
                    active_state = match v {
                        "active" => "running".to_string(),
                        "inactive" => "stopped".to_string(),
                        "failed" => "failed".to_string(),
                        _ => "unknown".to_string(),
                    };
                }
                "MainPID" => {
                    if let Ok(parsed) = v.parse::<u32>() {
                        if parsed > 0 {
                            pid = Some(parsed);
                        }
                    }
                }
                "UnitFileState" => {
                    startup_enabled = Some(v == "enabled");
                }
                "ActiveEnterTimestamp" if !v.is_empty() => {
                    active_since = Some(v.to_string());
                }
                _ => {}
            }
        }
    }

    let health = match active_state.as_str() {
        "running" => "healthy".to_string(),
        "stopped" | "failed" => "unhealthy".to_string(),
        _ => "unknown".to_string(),
    };

    Ok(Json(ApplicationStatusResponse {
        id,
        service_name: Some(unit.to_string()),
        state: active_state,
        health,
        pid,
        startup_enabled,
        active_since,
    }))
}

/// `GET /api/v1/applications/{id}/logs`
pub async fn get_logs(
    Path(id): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<ApplicationLogsResponse>, ApiError> {
    let log_type = query.log_type.as_deref().unwrap_or("error");
    let filter = query.q.as_deref().unwrap_or("").trim().to_lowercase();

    if log_type == "service" {
        let Some(unit) = systemd_unit_for(&id) else {
            return Err(ApiError::BadRequest(format!("no systemd unit for '{id}'")));
        };
        let output = tokio::process::Command::new("journalctl")
            .args(["-u", unit, "-n", "100", "--no-pager"])
            .output()
            .await
            .map_err(|e| ApiError::Internal(format!("journalctl failed: {e}")))?;
        let lines = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| filter.is_empty() || l.to_lowercase().contains(&filter))
            .map(str::to_string)
            .collect();
        return Ok(Json(ApplicationLogsResponse {
            id,
            path: format!("journalctl:{unit}"),
            lines,
        }));
    }

    let path = if log_type == "access" {
        match id.as_str() {
            "nginx" => "/var/log/nginx/access.log",
            "apache2" => "/var/log/apache2/access.log",
            _ => {
                return Err(ApiError::BadRequest(format!(
                    "no allowlisted access log for '{id}'"
                )));
            }
        }
    } else {
        let Some(p) = allowlisted_log_path(&id) else {
            return Err(ApiError::BadRequest(format!(
                "no allowlisted log path for '{id}'"
            )));
        };
        p
    };

    let output = tokio::process::Command::new("tail")
        .args(["-n", "100", path])
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("failed to read log: {e}")))?;

    let lines = if output.status.success() {
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| filter.is_empty() || l.to_lowercase().contains(&filter))
            .map(str::to_string)
            .collect()
    } else {
        Vec::new()
    };

    Ok(Json(ApplicationLogsResponse {
        id,
        path: path.to_string(),
        lines,
    }))
}

async fn run_config_validation(id: &str) -> Result<(bool, String), ApiError> {
    let (bin, args): (&str, &[&str]) = match id {
        "nginx" => ("nginx", &["-t"]),
        "apache2" => ("apache2ctl", &["configtest"]),
        _ => return Ok((true, "No validation command for this application".to_string())),
    };
    let output = tokio::process::Command::new(bin)
        .args(args)
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("validation command '{bin}' failed: {e}")))?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok((output.status.success(), combined.trim().to_string()))
}

/// `GET /api/v1/applications/{id}/health`
pub async fn get_health(
    Path(id): Path<String>,
) -> Result<Json<ApplicationHealthResponse>, ApiError> {
    let status = get_status(Path(id.clone())).await?.0;
    let systemd_active = status.state == "running";
    let process_running = status.pid.is_some();
    let config_valid = if id == "nginx" || id == "apache2" {
        run_config_validation(&id).await.ok().map(|(v, _)| v)
    } else {
        None
    };

    let overall = match (systemd_active, process_running, config_valid) {
        (true, true, Some(false)) => "degraded",
        (true, true, _) => "healthy",
        (false, false, _) if status.state == "unknown" => "unknown",
        _ => "unhealthy",
    }
    .to_string();

    Ok(Json(ApplicationHealthResponse {
        id,
        overall,
        systemd_active,
        process_running,
        config_valid,
        listening_ports: Vec::new(),
    }))
}

/// `GET /api/v1/applications/{id}/config`
pub async fn get_config(
    Path(id): Path<String>,
) -> Result<Json<ApplicationConfigResponse>, ApiError> {
    let Some(path) = allowlisted_config_path(&id) else {
        return Err(ApiError::BadRequest(format!(
            "no allowlisted config path for '{id}'"
        )));
    };

    let content = tokio::fs::read_to_string(path)
        .await
        .unwrap_or_else(|_| String::new());

    Ok(Json(ApplicationConfigResponse {
        id,
        path: path.to_string(),
        content,
    }))
}

/// `PUT /api/v1/applications/{id}/config` — Atomic write with backup and automatic rollback on validation failure.
pub async fn save_config(
    Path(id): Path<String>,
    Json(req): Json<SaveConfigRequest>,
) -> Result<Json<ConfigValidationResponse>, ApiError> {
    let Some(path) = allowlisted_config_path(&id) else {
        return Err(ApiError::BadRequest(format!(
            "no allowlisted config path for '{id}'"
        )));
    };

    let backup_dir = std::path::Path::new("/opt/red-union/webserver/backups");
    tokio::fs::create_dir_all(backup_dir)
        .await
        .map_err(|e| ApiError::Internal(format!("failed to create backup dir: {e}")))?;

    let existing = tokio::fs::read_to_string(path).await.ok();
    if let Some(ref prev) = existing {
        let ts = chrono::Utc::now().format("%Y%m%d%H%M%S");
        let backup_path = backup_dir.join(format!("{id}-{ts}.conf"));
        let _ = tokio::fs::write(&backup_path, prev).await;
    }

    let tmp_path = format!("{path}.ru-tmp");
    tokio::fs::write(&tmp_path, &req.content)
        .await
        .map_err(|e| ApiError::Internal(format!("failed to write temp config: {e}")))?;
    tokio::fs::rename(&tmp_path, path)
        .await
        .map_err(|e| ApiError::Internal(format!("failed to apply config: {e}")))?;

    let (valid, output) = run_config_validation(&id).await?;
    if !valid {
        if let Some(prev) = existing {
            let _ = tokio::fs::write(path, prev).await;
        }
        return Err(ApiError::BadRequest(format!(
            "configuration validation failed (rolled back): {output}"
        )));
    }

    Ok(Json(ConfigValidationResponse { id, valid, output }))
}

/// `POST /api/v1/applications/{id}/config/validate`
pub async fn validate_config(
    Path(id): Path<String>,
) -> Result<Json<ConfigValidationResponse>, ApiError> {
    let (valid, output) = run_config_validation(&id).await?;
    Ok(Json(ConfigValidationResponse { id, valid, output }))
}

/// `GET /api/v1/applications/{id}/config/history`
pub async fn list_config_history(
    Path(id): Path<String>,
) -> Result<Json<ConfigHistoryResponse>, ApiError> {
    let backup_dir = std::path::Path::new("/opt/red-union/webserver/backups");
    let mut backups = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(backup_dir).await {
        let prefix = format!("{id}-");
        while let Ok(Some(entry)) = entries.next_entry().await {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with(&prefix) && name.ends_with(".conf") {
                    backups.push(name.to_string());
                }
            }
        }
    }
    backups.sort();
    backups.reverse();
    Ok(Json(ConfigHistoryResponse { id, backups }))
}

/// `POST /api/v1/applications/{id}/config/restore`
pub async fn restore_config(
    Path(id): Path<String>,
    Json(req): Json<RestoreConfigRequest>,
) -> Result<Json<ConfigValidationResponse>, ApiError> {
    let Some(path) = allowlisted_config_path(&id) else {
        return Err(ApiError::BadRequest(format!(
            "no allowlisted config path for '{id}'"
        )));
    };
    if req.backup_name.contains("..") || req.backup_name.contains('/') || !req.backup_name.starts_with(&format!("{id}-")) {
        return Err(ApiError::BadRequest("invalid backup_name".to_string()));
    }
    let backup_path = std::path::Path::new("/opt/red-union/webserver/backups").join(&req.backup_name);
    let content = tokio::fs::read_to_string(&backup_path)
        .await
        .map_err(|e| ApiError::BadRequest(format!("backup not found: {e}")))?;

    tokio::fs::write(path, &content)
        .await
        .map_err(|e| ApiError::Internal(format!("failed to restore config: {e}")))?;

    let (valid, output) = run_config_validation(&id).await?;
    Ok(Json(ConfigValidationResponse { id, valid, output }))
}
