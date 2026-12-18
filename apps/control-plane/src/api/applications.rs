//! Unified Application Management (UAM) API endpoints with RBAC, node scoping,
//! typed operations, job tracking, and audit logging.

use axum::extract::{Path, Query, State};
use axum::Json;
use red_union_audit::{record_event, sanitize_json};
use red_union_auth::Permission;
use red_union_core::{JobState, NodeRole};
use red_union_job_engine::{
    enqueue_idempotent_job, execute_typed_operation, transition_job_state, EnqueueJobInput,
};
use red_union_operation_registry::{ManagedAppId, TypedOperation};
use red_union_package_manager::load_manifests_from_dir;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::api::nodes::{resolve_target_node, NodeTarget};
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
    pub node_id: Uuid,
    pub hostname: String,
    pub node_role: &'static str,
    pub execution_target: &'static str,
    pub applications: Vec<ApplicationSummary>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationStatusResponse {
    pub id: String,
    pub node_id: Uuid,
    pub hostname: String,
    pub node_role: &'static str,
    pub execution_target: &'static str,
    pub data_source: &'static str,
    pub service_name: Option<String>,
    pub state: String,
    pub health: String,
    pub version: Option<String>,
    pub config_available: bool,
    pub error_log_available: bool,
    pub access_log_available: bool,
    pub discovered_at: String,
    pub pid: Option<u32>,
    pub startup_enabled: Option<bool>,
    pub active_since: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationLogsResponse {
    pub id: String,
    pub node_id: Uuid,
    pub hostname: String,
    pub path: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationConfigResponse {
    pub id: String,
    pub node_id: Uuid,
    pub hostname: String,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct NodeQuery {
    pub node_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct SaveConfigRequest {
    pub node_id: Option<Uuid>,
    pub content: String,
}

#[derive(Debug, Serialize)]
pub struct ConfigValidationResponse {
    pub id: String,
    pub node_id: Uuid,
    pub execution_target: &'static str,
    pub job_id: Option<Uuid>,
    pub valid: bool,
    pub output: String,
}

#[derive(Debug, Serialize)]
pub struct ConfigHistoryResponse {
    pub id: String,
    pub node_id: Uuid,
    pub backups: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct RestoreConfigRequest {
    pub node_id: Option<Uuid>,
    pub backup_name: String,
}

#[derive(Debug, Deserialize)]
pub struct LogsQuery {
    pub node_id: Option<Uuid>,
    #[serde(rename = "type")]
    pub log_type: Option<String>,
    pub q: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ApplicationHealthResponse {
    pub id: String,
    pub node_id: Uuid,
    pub hostname: String,
    pub execution_target: &'static str,
    pub overall: String,
    pub systemd_active: bool,
    pub process_running: bool,
    pub config_valid: Option<bool>,
    pub listening_ports: Vec<u16>,
}

/// Returns honest capability flags matching implemented Red Union operations.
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
            config_rollback: true,
            error_logs: true,
            access_logs: true,
            optimization: false,
            health_check: true,
            alarm: false,
            watchdog: false,
            port_management: false,
            user_management: false,
            persistence: false,
            public_access: false,
        },
        "php-8.2" | "php-8.3" => ApplicationCapabilities {
            service_control: true,
            reload: true,
            startup_control: true,
            version_switch: false,
            configuration: true,
            config_validation: true,
            config_rollback: true,
            error_logs: true,
            access_logs: false,
            optimization: true,
            health_check: true,
            alarm: false,
            watchdog: false,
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
            config_rollback: true,
            error_logs: true,
            access_logs: false,
            optimization: false,
            health_check: true,
            alarm: false,
            watchdog: false,
            port_management: false,
            user_management: true,
            persistence: false,
            public_access: false,
        },
        "postgresql" => ApplicationCapabilities {
            service_control: false,
            reload: false,
            startup_control: false,
            version_switch: false,
            configuration: true,
            config_validation: false,
            config_rollback: true,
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
        "redis-server" => ApplicationCapabilities {
            service_control: true,
            reload: false,
            startup_control: true,
            version_switch: false,
            configuration: true,
            config_validation: true,
            config_rollback: true,
            error_logs: true,
            access_logs: false,
            optimization: false,
            health_check: true,
            alarm: false,
            watchdog: false,
            port_management: false,
            user_management: false,
            persistence: true,
            public_access: false,
        },
        "memcached" => ApplicationCapabilities {
            service_control: false,
            reload: false,
            startup_control: false,
            version_switch: false,
            configuration: true,
            config_validation: false,
            config_rollback: true,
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
            health_check: false,
            alarm: false,
            watchdog: false,
            port_management: false,
            user_management: false,
            persistence: false,
            public_access: false,
        },
    }
}

fn systemd_unit_for(app_id: ManagedAppId) -> &'static str {
    match app_id {
        ManagedAppId::Nginx => "nginx.service",
        ManagedAppId::Apache2 => "apache2.service",
        ManagedAppId::Php81 => "php8.1-fpm.service",
        ManagedAppId::Php82 => "php8.2-fpm.service",
        ManagedAppId::Php83 => "php8.3-fpm.service",
        ManagedAppId::Php84 => "php8.4-fpm.service",
        ManagedAppId::MysqlServer => "mysql.service",
        ManagedAppId::MariadbServer => "mariadb.service",
        ManagedAppId::Postgresql => "postgresql.service",
        ManagedAppId::RedisServer => "redis-server.service",
        ManagedAppId::Memcached => "memcached.service",
        ManagedAppId::PhpMyAdmin => "nginx.service",
    }
}

fn allowlisted_log_path(app_id: ManagedAppId) -> Option<&'static str> {
    match app_id {
        ManagedAppId::Nginx => Some("/var/log/nginx/error.log"),
        ManagedAppId::Apache2 => Some("/var/log/apache2/error.log"),
        ManagedAppId::Php81 => Some("/var/log/php8.1-fpm.log"),
        ManagedAppId::Php82 => Some("/var/log/php8.2-fpm.log"),
        ManagedAppId::Php83 => Some("/var/log/php8.3-fpm.log"),
        ManagedAppId::Php84 => Some("/var/log/php8.4-fpm.log"),
        ManagedAppId::MysqlServer | ManagedAppId::MariadbServer => Some("/var/log/mysql/error.log"),
        ManagedAppId::RedisServer => Some("/var/log/redis/redis-server.log"),
        _ => None,
    }
}

fn ensure_node_online(target: &NodeTarget) -> Result<(), ApiError> {
    if target.role == NodeRole::Agent && target.status == "offline" {
        return Err(ApiError::NodeUnavailable(format!(
            "Worker node '{}' is offline.",
            target.hostname
        )));
    }
    Ok(())
}

/// `GET /api/v1/applications`
pub async fn list_applications(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<NodeQuery>,
) -> Result<Json<ApplicationsListResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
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
    Ok(Json(ApplicationsListResponse {
        node_id: target.id,
        hostname: target.hostname.clone(),
        node_role: target.role_str(),
        execution_target: target.execution_target(),
        applications,
    }))
}

/// `GET /api/v1/applications/{id}/capabilities`
pub async fn get_capabilities(
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
) -> Result<Json<ApplicationCapabilities>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    Ok(Json(capabilities_for(&id)))
}

async fn read_agent_snapshot_status(
    state: &AppState,
    target: &NodeTarget,
    app_id: ManagedAppId,
) -> Result<ApplicationStatusResponse, ApiError> {
    let unit = systemd_unit_for(app_id);
    let row = sqlx::query(
        "SELECT active_services_json, recorded_at FROM node_snapshots WHERE node_id = ?1 LIMIT 1",
    )
    .bind(target.id.to_string())
    .fetch_optional(&state.db)
    .await?;

    let (svc_state, recorded_at) = match row {
        Some(r) => {
            let json_str: String = r.try_get("active_services_json")?;
            let services: Vec<String> = serde_json::from_str(&json_str).unwrap_or_default();
            let ts: Option<String> = r.try_get("recorded_at").ok();
            let is_stale = ts
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| {
                    chrono::Utc::now() - dt.with_timezone(&chrono::Utc)
                        > chrono::Duration::seconds(120)
                })
                .unwrap_or(true);
            if is_stale {
                ("stale".to_string(), ts)
            } else {
                let active = services.iter().any(|s| {
                    s == unit
                        || s == app_id.as_str()
                        || s.trim_end_matches(".service") == unit.trim_end_matches(".service")
                });
                (if active { "running" } else { "stopped" }.to_string(), ts)
            }
        }
        None => ("unknown".to_string(), None),
    };

    let health = match svc_state.as_str() {
        "running" => "healthy",
        "stopped" => "unhealthy",
        _ => "unknown",
    }
    .to_string();

    Ok(ApplicationStatusResponse {
        id: app_id.as_str().to_string(),
        node_id: target.id,
        hostname: target.hostname.clone(),
        node_role: target.role_str(),
        execution_target: target.execution_target(),
        data_source: "agent_snapshot",
        service_name: Some(unit.to_string()),
        state: svc_state,
        health,
        version: None,
        config_available: false,
        error_log_available: false,
        access_log_available: false,
        discovered_at: chrono::Utc::now().to_rfc3339(),
        pid: None,
        startup_enabled: None,
        active_since: recorded_at,
    })
}

/// `GET /api/v1/applications/{id}/status`
pub async fn get_status(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
) -> Result<Json<ApplicationStatusResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let app_id = ManagedAppId::parse(&id)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    ensure_node_online(&target)?;

    if target.role == NodeRole::Agent {
        return Ok(Json(
            read_agent_snapshot_status(&state, &target, app_id).await?,
        ));
    }

    let unit = systemd_unit_for(app_id);
    let output = tokio::process::Command::new("systemctl")
        .args([
            "show",
            unit,
            "--property=ActiveState,MainPID,UnitFileState,ActiveEnterTimestamp",
        ])
        .output()
        .await;

    let mut active_state = "unknown".to_string();
    let mut pid: Option<u32> = None;
    let mut startup_enabled: Option<bool> = None;
    let mut active_since: Option<String> = None;

    if let Ok(output) = output {
        let stdout = String::from_utf8_lossy(&output.stdout);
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
                    "UnitFileState" => startup_enabled = Some(v == "enabled"),
                    "ActiveEnterTimestamp" if !v.is_empty() => active_since = Some(v.to_string()),
                    _ => {}
                }
            }
        }
    }

    let health = match active_state.as_str() {
        "running" => "healthy".to_string(),
        "stopped" | "failed" => "unhealthy".to_string(),
        _ => "unknown".to_string(),
    };

    let version = if app_id == ManagedAppId::Nginx {
        tokio::process::Command::new("nginx")
            .arg("-v")
            .output()
            .await
            .ok()
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stderr).trim().to_string();
                if s.is_empty() {
                    None
                } else {
                    Some(s)
                }
            })
    } else {
        None
    };

    let config_available = std::path::Path::new(app_id.config_path()).exists();
    let error_log_available = allowlisted_log_path(app_id)
        .map(|p| std::path::Path::new(p).exists())
        .unwrap_or(false);
    let access_log_available = match app_id {
        ManagedAppId::Nginx => std::path::Path::new("/var/log/nginx/access.log").exists(),
        ManagedAppId::Apache2 => std::path::Path::new("/var/log/apache2/access.log").exists(),
        _ => false,
    };

    Ok(Json(ApplicationStatusResponse {
        id: app_id.as_str().to_string(),
        node_id: target.id,
        hostname: target.hostname.clone(),
        node_role: target.role_str(),
        execution_target: target.execution_target(),
        data_source: "master_local_systemd",
        service_name: Some(unit.to_string()),
        state: active_state,
        health,
        version,
        config_available,
        error_log_available,
        access_log_available,
        discovered_at: chrono::Utc::now().to_rfc3339(),
        pid,
        startup_enabled,
        active_since,
    }))
}

/// `GET /api/v1/applications/{id}/logs`
pub async fn get_logs(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<ApplicationLogsResponse>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let app_id = ManagedAppId::parse(&id)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    ensure_node_online(&target)?;

    if target.role == NodeRole::Agent {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Live log streaming for remote Worker '{}' is not available via synchronous HTTP; Master logs will not be substituted.",
            target.hostname
        )));
    }

    let log_type = query.log_type.as_deref().unwrap_or("error");
    let filter = query.q.as_deref().unwrap_or("").trim().to_lowercase();

    if log_type == "service" {
        let unit = systemd_unit_for(app_id);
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
            id: app_id.as_str().to_string(),
            node_id: target.id,
            hostname: target.hostname.clone(),
            path: format!("journalctl:{unit}"),
            lines,
        }));
    }

    let path = if log_type == "access" {
        match app_id {
            ManagedAppId::Nginx => "/var/log/nginx/access.log",
            ManagedAppId::Apache2 => "/var/log/apache2/access.log",
            _ => {
                return Err(ApiError::BadRequest(format!(
                    "no allowlisted access log for '{}'",
                    app_id.as_str()
                )));
            }
        }
    } else {
        allowlisted_log_path(app_id).ok_or_else(|| {
            ApiError::BadRequest(format!("no allowlisted log path for '{}'", app_id.as_str()))
        })?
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
        id: app_id.as_str().to_string(),
        node_id: target.id,
        hostname: target.hostname.clone(),
        path: path.to_string(),
        lines,
    }))
}

/// `GET /api/v1/applications/{id}/health`
pub async fn get_health(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
) -> Result<Json<ApplicationHealthResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let status = get_status(
        State(state),
        AuthUser(principal),
        Path(id.clone()),
        Query(query),
    )
    .await?
    .0;

    let systemd_active = status.state == "running";
    let process_running = status.pid.is_some();
    let overall = match (systemd_active, status.state.as_str()) {
        (true, _) => "healthy",
        (_, "unknown") => "unknown",
        _ => "unhealthy",
    }
    .to_string();

    Ok(Json(ApplicationHealthResponse {
        id: status.id,
        node_id: status.node_id,
        hostname: status.hostname,
        execution_target: status.execution_target,
        overall,
        systemd_active,
        process_running,
        config_valid: None,
        listening_ports: Vec::new(),
    }))
}

/// `GET /api/v1/applications/{id}/config`
pub async fn get_config(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
) -> Result<Json<ApplicationConfigResponse>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let app_id = ManagedAppId::parse(&id)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    ensure_node_online(&target)?;

    if target.role == NodeRole::Agent {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Synchronous configuration read for remote Worker '{}' is not available; Master config will not be substituted.",
            target.hostname
        )));
    }

    let path = app_id.config_path();
    let content = tokio::fs::read_to_string(path)
        .await
        .unwrap_or_else(|_| String::new());

    Ok(Json(ApplicationConfigResponse {
        id: app_id.as_str().to_string(),
        node_id: target.id,
        hostname: target.hostname.clone(),
        path: path.to_string(),
        content,
    }))
}

async fn run_typed_app_job(
    state: &AppState,
    target: &NodeTarget,
    actor: &str,
    op: TypedOperation,
) -> Result<ConfigValidationResponse, ApiError> {
    let op_name = op.operation_name();
    let raw_params =
        serde_json::to_value(&op).map_err(|e| ApiError::Internal(format!("serialize op: {e}")))?;
    let sanitized = sanitize_json(&raw_params);
    let sanitized_str = serde_json::to_string(&sanitized)
        .map_err(|e| ApiError::Internal(format!("json encode: {e}")))?;

    let (job, _) = enqueue_idempotent_job(
        &state.db,
        &state.job_bus,
        EnqueueJobInput {
            node_id: target.id,
            idempotency_key: &Uuid::new_v4().to_string(),
            operation: op_name,
            sanitized_params_json: &sanitized_str,
            actor,
            timeout_secs: 60,
        },
    )
    .await?;

    let app_str = match &op {
        TypedOperation::ApplicationConfigWrite { app_id, .. }
        | TypedOperation::ApplicationConfigRestore { app_id, .. }
        | TypedOperation::ApplicationConfigValidate { app_id } => app_id.as_str().to_string(),
        _ => String::new(),
    };

    if target.role == NodeRole::Agent {
        record_event(
            &state.db,
            actor,
            Some(target.id),
            op_name,
            &sanitized,
            "queued",
            None,
        )
        .await?;
        return Ok(ConfigValidationResponse {
            id: app_str,
            node_id: target.id,
            execution_target: target.execution_target(),
            job_id: Some(job.id),
            valid: true,
            output: format!(
                "Queued {op_name} for remote Worker '{}' (job {}).",
                target.hostname, job.id
            ),
        });
    }

    let _ = transition_job_state(
        &state.db,
        &state.job_bus,
        job.id,
        JobState::Dispatched,
        None,
        None,
    )
    .await;
    let _ = transition_job_state(
        &state.db,
        &state.job_bus,
        job.id,
        JobState::Running,
        None,
        None,
    )
    .await;

    match execute_typed_operation(
        state.runner.as_ref(),
        &state.manifests_dir,
        &state.os_info,
        &op,
    )
    .await
    {
        Ok(res) => {
            let result_json = serde_json::to_string(&res).ok();
            let _ = transition_job_state(
                &state.db,
                &state.job_bus,
                job.id,
                JobState::Succeeded,
                result_json.as_deref(),
                None,
            )
            .await;
            record_event(
                &state.db,
                actor,
                Some(target.id),
                op_name,
                &sanitized,
                "succeeded",
                None,
            )
            .await?;
            let out = res
                .output
                .map(|o| format!("{}{}", o.stdout, o.stderr).trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(res.summary);
            Ok(ConfigValidationResponse {
                id: app_str,
                node_id: target.id,
                execution_target: target.execution_target(),
                job_id: Some(job.id),
                valid: true,
                output: out,
            })
        }
        Err(err) => {
            let msg = err.to_string();
            let _ = transition_job_state(
                &state.db,
                &state.job_bus,
                job.id,
                JobState::Failed,
                None,
                Some(&msg),
            )
            .await;
            record_event(
                &state.db,
                actor,
                Some(target.id),
                op_name,
                &sanitized,
                "failed",
                Some(&msg),
            )
            .await?;
            Err(ApiError::BadRequest(msg))
        }
    }
}

/// `PUT /api/v1/applications/{id}/config` — Authenticated, node-scoped, typed, audited config update.
pub async fn save_config(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
    Json(req): Json<SaveConfigRequest>,
) -> Result<Json<ConfigValidationResponse>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let app_id = ManagedAppId::parse(&id)?;
    let target = resolve_target_node(&state.db, req.node_id.or(query.node_id)).await?;
    ensure_node_online(&target)?;

    let op = TypedOperation::ApplicationConfigWrite {
        app_id,
        content: req.content,
    };
    op.validate()?;

    let res = run_typed_app_job(&state, &target, &principal.username, op).await?;
    Ok(Json(res))
}

#[derive(Debug, Serialize)]
pub struct RedisInfoResponse {
    pub node_id: Uuid,
    pub hostname: String,
    pub available: bool,
    pub redis_version: Option<String>,
    pub uptime_in_seconds: Option<u64>,
    pub role: Option<String>,
    pub tcp_port: Option<u16>,
    pub connected_clients: Option<u64>,
    pub blocked_clients: Option<u64>,
    pub used_memory_human: Option<String>,
    pub used_memory_peak_human: Option<String>,
    pub mem_fragmentation_ratio: Option<f64>,
    pub rdb_last_bgsave_status: Option<String>,
    pub rdb_changes_since_last_save: Option<u64>,
    pub aof_enabled: Option<bool>,
    pub aof_last_write_status: Option<String>,
    pub evicted_keys: Option<u64>,
    pub message: Option<String>,
}

/// `GET /api/v1/applications/redis-server/info` — Read-only `redis-cli INFO` parser.
pub async fn get_redis_info(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<NodeQuery>,
) -> Result<Json<RedisInfoResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    ensure_node_online(&target)?;

    if target.role == NodeRole::Agent {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Synchronous Redis INFO for remote Worker '{}' is not available; Master Redis will not be substituted.",
            target.hostname
        )));
    }

    let output = tokio::process::Command::new("/usr/bin/redis-cli")
        .arg("INFO")
        .output()
        .await;

    let mut resp = RedisInfoResponse {
        node_id: target.id,
        hostname: target.hostname.clone(),
        available: false,
        redis_version: None,
        uptime_in_seconds: None,
        role: None,
        tcp_port: None,
        connected_clients: None,
        blocked_clients: None,
        used_memory_human: None,
        used_memory_peak_human: None,
        mem_fragmentation_ratio: None,
        rdb_last_bgsave_status: None,
        rdb_changes_since_last_save: None,
        aof_enabled: None,
        aof_last_write_status: None,
        evicted_keys: None,
        message: None,
    };

    let Ok(out) = output else {
        resp.message = Some("redis-cli binary not available on Master host.".to_string());
        return Ok(Json(resp));
    };
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        resp.message = Some(if stderr.contains("NOAUTH") {
            "Redis requires authentication.".to_string()
        } else {
            "Redis instance is unreachable.".to_string()
        });
        return Ok(Json(resp));
    }

    resp.available = true;
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if let Some((k, v)) = line.trim().split_once(':') {
            match k {
                "redis_version" => resp.redis_version = Some(v.to_string()),
                "uptime_in_seconds" => resp.uptime_in_seconds = v.parse().ok(),
                "role" => resp.role = Some(v.to_string()),
                "tcp_port" => resp.tcp_port = v.parse().ok(),
                "connected_clients" => resp.connected_clients = v.parse().ok(),
                "blocked_clients" => resp.blocked_clients = v.parse().ok(),
                "used_memory_human" => resp.used_memory_human = Some(v.to_string()),
                "used_memory_peak_human" => resp.used_memory_peak_human = Some(v.to_string()),
                "mem_fragmentation_ratio" => resp.mem_fragmentation_ratio = v.parse().ok(),
                "rdb_last_bgsave_status" => resp.rdb_last_bgsave_status = Some(v.to_string()),
                "rdb_changes_since_last_save" => resp.rdb_changes_since_last_save = v.parse().ok(),
                "aof_enabled" => resp.aof_enabled = Some(v == "1"),
                "aof_last_write_status" => resp.aof_last_write_status = Some(v.to_string()),
                "evicted_keys" => resp.evicted_keys = v.parse().ok(),
                _ => {}
            }
        }
    }

    Ok(Json(resp))
}

/// `POST /api/v1/applications/{id}/config/validate`
pub async fn validate_config(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
) -> Result<Json<ConfigValidationResponse>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let app_id = ManagedAppId::parse(&id)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    ensure_node_online(&target)?;

    let op = TypedOperation::ApplicationConfigValidate { app_id };
    let res = run_typed_app_job(&state, &target, &principal.username, op).await?;
    Ok(Json(res))
}

/// `GET /api/v1/applications/{id}/config/history`
pub async fn list_config_history(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
) -> Result<Json<ConfigHistoryResponse>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let app_id = ManagedAppId::parse(&id)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    ensure_node_online(&target)?;

    if target.role == NodeRole::Agent {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Configuration backup history for remote Worker '{}' is not available via synchronous HTTP.",
            target.hostname
        )));
    }

    let backup_dir = std::path::Path::new("/opt/red-union/webserver/backups");
    let mut backups = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(backup_dir).await {
        let prefix = format!("{}-", app_id.as_str());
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
    Ok(Json(ConfigHistoryResponse {
        id: app_id.as_str().to_string(),
        node_id: target.id,
        backups,
    }))
}

/// `POST /api/v1/applications/{id}/config/restore`
pub async fn restore_config(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
    Json(req): Json<RestoreConfigRequest>,
) -> Result<Json<ConfigValidationResponse>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let app_id = ManagedAppId::parse(&id)?;
    let target = resolve_target_node(&state.db, req.node_id.or(query.node_id)).await?;
    ensure_node_online(&target)?;

    let op = TypedOperation::ApplicationConfigRestore {
        app_id,
        backup_name: req.backup_name,
    };
    op.validate()?;

    let res = run_typed_app_job(&state, &target, &principal.username, op).await?;
    Ok(Json(res))
}

#[derive(Debug, Serialize)]
pub struct DbServerStatusResponse {
    pub id: String,
    pub node_id: Uuid,
    pub hostname: String,
    pub available: bool,
    pub version: Option<String>,
    pub uptime: Option<u64>,
    pub threads_connected: Option<u64>,
    pub threads_running: Option<u64>,
    pub questions: Option<u64>,
    pub slow_queries: Option<u64>,
    pub max_connections: Option<u64>,
    pub message: Option<String>,
}

/// `GET /api/v1/applications/{id}/db-status` — Read-only MySQL/MariaDB server status.
pub async fn get_db_server_status(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<String>,
    Query(query): Query<NodeQuery>,
) -> Result<Json<DbServerStatusResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let app_id = ManagedAppId::parse(&id)?;
    if !matches!(
        app_id,
        ManagedAppId::MysqlServer | ManagedAppId::MariadbServer
    ) {
        return Err(ApiError::BadRequest(format!(
            "db-status is only supported for mysql-server or mariadb-server, got '{}'",
            app_id.as_str()
        )));
    }

    let target = resolve_target_node(&state.db, query.node_id).await?;
    ensure_node_online(&target)?;

    if target.role == NodeRole::Agent {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Synchronous DB status for remote Worker '{}' is not available; Master DB will not be substituted.",
            target.hostname
        )));
    }

    let mut resp = DbServerStatusResponse {
        id: app_id.as_str().to_string(),
        node_id: target.id,
        hostname: target.hostname.clone(),
        available: false,
        version: None,
        uptime: None,
        threads_connected: None,
        threads_running: None,
        questions: None,
        slow_queries: None,
        max_connections: None,
        message: None,
    };

    let output = tokio::process::Command::new("/usr/bin/mysql")
        .args(["-N", "-B", "-e", "SHOW GLOBAL STATUS; SHOW VARIABLES LIKE 'max_connections'; SHOW VARIABLES LIKE 'version';"])
        .output()
        .await;

    let Ok(out) = output else {
        resp.message = Some("mysql client binary not available on Master host.".to_string());
        return Ok(Json(resp));
    };
    if !out.status.success() {
        resp.message =
            Some("Database server is unreachable or requires authentication.".to_string());
        return Ok(Json(resp));
    }

    resp.available = true;
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if let Some((k, v)) = line.split_once('\t') {
            match k.trim() {
                "Uptime" => resp.uptime = v.trim().parse().ok(),
                "Threads_connected" => resp.threads_connected = v.trim().parse().ok(),
                "Threads_running" => resp.threads_running = v.trim().parse().ok(),
                "Questions" => resp.questions = v.trim().parse().ok(),
                "Slow_queries" => resp.slow_queries = v.trim().parse().ok(),
                "max_connections" => resp.max_connections = v.trim().parse().ok(),
                "version" => resp.version = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }

    Ok(Json(resp))
}

#[derive(Debug, Deserialize)]
pub struct RedisKeysQuery {
    pub db: Option<u8>,
    pub q: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RedisKeyEntry {
    pub key: String,
    pub value: String,
    #[serde(rename = "type")]
    pub key_type: String,
    pub ttl: i64,
}

#[derive(Debug, Serialize)]
pub struct RedisKeysResponse {
    pub db: u8,
    pub keys: Vec<RedisKeyEntry>,
}

#[derive(Debug, Deserialize)]
pub struct SetRedisKeyRequest {
    pub db: Option<u8>,
    pub key: String,
    pub value: String,
    pub ttl: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteRedisKeyQuery {
    pub db: Option<u8>,
    pub key: String,
}

/// `GET /api/v1/redis/keys` — Lists keys in a Redis logical DB (`0..=15`) via `redis-cli`.
pub async fn list_redis_keys(
    Query(query): Query<RedisKeysQuery>,
) -> Result<Json<RedisKeysResponse>, ApiError> {
    let db = query.db.unwrap_or(0).min(15);
    let db_str = db.to_string();
    let filter = query.q.as_deref().unwrap_or("").trim().to_lowercase();

    let output = tokio::process::Command::new("redis-cli")
        .args(["-n", &db_str, "--scan", "--count", "100"])
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("redis-cli failed: {e}")))?;

    if !output.status.success() {
        return Ok(Json(RedisKeysResponse {
            db,
            keys: Vec::new(),
        }));
    }

    let mut keys = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines().take(100) {
        let key = line.trim().to_string();
        if key.is_empty() || (!filter.is_empty() && !key.to_lowercase().contains(&filter)) {
            continue;
        }
        let val_out = tokio::process::Command::new("redis-cli")
            .args(["-n", &db_str, "GET", &key])
            .output()
            .await
            .ok();
        let value = val_out
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let ttl_out = tokio::process::Command::new("redis-cli")
            .args(["-n", &db_str, "TTL", &key])
            .output()
            .await
            .ok();
        let ttl = ttl_out
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .parse::<i64>()
                    .ok()
            })
            .unwrap_or(-1);

        keys.push(RedisKeyEntry {
            key,
            value,
            key_type: "string".to_string(),
            ttl,
        });
    }

    Ok(Json(RedisKeysResponse { db, keys }))
}

/// `POST /api/v1/redis/keys` — Sets a Redis key in a logical DB (`0..=15`).
pub async fn set_redis_key(
    Json(req): Json<SetRedisKeyRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let db = req.db.unwrap_or(0).min(15).to_string();
    let key = req.key.trim();
    if key.is_empty() {
        return Err(ApiError::BadRequest("key must not be empty".to_string()));
    }
    let mut args = vec![
        "-n".to_string(),
        db,
        "SET".to_string(),
        key.to_string(),
        req.value,
    ];
    if let Some(ttl) = req.ttl {
        if ttl > 0 {
            args.push("EX".to_string());
            args.push(ttl.to_string());
        }
    }
    let output = tokio::process::Command::new("redis-cli")
        .args(&args)
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("redis-cli SET failed: {e}")))?;

    if !output.status.success() {
        return Err(ApiError::Internal(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// `DELETE /api/v1/redis/keys` — Deletes a Redis key from a logical DB (`0..=15`).
pub async fn delete_redis_key(
    Query(query): Query<DeleteRedisKeyQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let db = query.db.unwrap_or(0).min(15).to_string();
    let output = tokio::process::Command::new("redis-cli")
        .args(["-n", &db, "DEL", query.key.trim()])
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("redis-cli DEL failed: {e}")))?;

    if !output.status.success() {
        return Err(ApiError::Internal(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub struct WebsiteVhostQuery {
    pub engine: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WebsiteVhostResponse {
    pub slug: String,
    pub engine: String,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveWebsiteVhostRequest {
    pub engine: String,
    pub content: String,
}

fn validate_vhost_slug_and_engine(
    slug: &str,
    engine: &str,
) -> Result<(&'static str, String), ApiError> {
    if slug.is_empty()
        || !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ApiError::BadRequest("invalid site slug".to_string()));
    }
    let dir = match engine {
        "nginx" => "nginx",
        "apache" => "apache",
        "rewrite" => "rewrite",
        _ => return Err(ApiError::BadRequest("invalid vhost engine".to_string())),
    };
    Ok((dir, format!("/opt/red-union/vhost/{dir}/{slug}.conf")))
}

async fn resolve_canonical_vhost_path(
    db: &sqlx::SqlitePool,
    slug: &str,
    engine: &str,
) -> Result<(String, bool), ApiError> {
    let (_, fallback_path) = validate_vhost_slug_and_engine(slug, engine)?;
    if engine != "nginx" {
        return Ok((fallback_path, false));
    }
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT domain, status FROM websites WHERE site_slug = ?1 LIMIT 1")
            .bind(slug)
            .fetch_optional(db)
            .await
            .map_err(|e| ApiError::Internal(format!("failed to query website: {e}")))?;

    let Some((domain, status)) = row else {
        return Err(ApiError::NotFound(format!("website '{slug}' not found")));
    };
    if status == "suspended" {
        Ok((
            format!("/opt/red-union/vhost/nginx/{domain}.conf.suspended"),
            true,
        ))
    } else {
        Ok((format!("/etc/nginx/sites-enabled/{domain}.conf"), false))
    }
}

/// `GET /api/v1/websites/{slug}/vhost?engine=nginx|apache|rewrite`
pub async fn get_website_vhost(
    _auth: crate::api::auth::AuthUser,
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(query): Query<WebsiteVhostQuery>,
) -> Result<Json<WebsiteVhostResponse>, ApiError> {
    let engine = query.engine.as_deref().unwrap_or("nginx");
    let (path, _) = resolve_canonical_vhost_path(&state.db, &slug, engine).await?;
    let content = tokio::fs::read_to_string(&path)
        .await
        .unwrap_or_else(|_| String::new());
    Ok(Json(WebsiteVhostResponse {
        slug,
        engine: engine.to_string(),
        path,
        content,
    }))
}

#[derive(Debug, Serialize)]
pub struct VhostSaveResponse {
    pub slug: String,
    pub valid: bool,
    pub output: String,
}

/// `PUT /api/v1/websites/{slug}/vhost`
pub async fn save_website_vhost(
    _auth: crate::api::auth::AuthUser,
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Json(req): Json<SaveWebsiteVhostRequest>,
) -> Result<Json<VhostSaveResponse>, ApiError> {
    let (path, is_suspended) = resolve_canonical_vhost_path(&state.db, &slug, &req.engine).await?;
    let existing = tokio::fs::read_to_string(&path).await.ok();
    let tmp_path = format!("{path}.ru-tmp");
    tokio::fs::write(&tmp_path, &req.content)
        .await
        .map_err(|e| ApiError::Internal(format!("failed to write temp vhost: {e}")))?;
    tokio::fs::rename(&tmp_path, &path)
        .await
        .map_err(|e| ApiError::Internal(format!("failed to apply vhost: {e}")))?;

    let (valid, output) = match req.engine.as_str() {
        "nginx" => {
            let out = tokio::process::Command::new("nginx")
                .args(["-t"])
                .output()
                .await
                .map_err(|e| ApiError::Internal(format!("nginx -t failed: {e}")))?;
            let ok = out.status.success();
            let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if ok && !is_suspended {
                let _ = tokio::process::Command::new("systemctl")
                    .args(["reload", "nginx"])
                    .output()
                    .await;
            }
            (ok, msg)
        }
        "apache" => {
            let out = tokio::process::Command::new("apache2ctl")
                .args(["configtest"])
                .output()
                .await
                .map_err(|e| ApiError::Internal(format!("apache2ctl configtest failed: {e}")))?;
            (
                out.status.success(),
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            )
        }
        _ => (true, "Rewrite rules saved".to_string()),
    };

    if !valid {
        if let Some(prev) = existing {
            let _ = tokio::fs::write(&path, prev).await;
        }
        return Err(ApiError::BadRequest(format!(
            "vhost validation failed (rolled back): {output}"
        )));
    }

    Ok(Json(VhostSaveResponse {
        slug,
        valid,
        output,
    }))
}

#[derive(Debug, Deserialize)]
pub struct WebsiteLogsQuery {
    #[serde(rename = "type")]
    pub log_type: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct WebsiteLogsResponse {
    pub slug: String,
    pub log_type: String,
    pub lines: Vec<String>,
    pub returned_count: usize,
    pub truncated: bool,
}

fn redact_log_line(line: &str) -> String {
    let mut out = line.to_string();
    if let Some(idx) = out.to_lowercase().find("bearer ") {
        out.replace_range(idx + 7.., "[REDACTED]");
    }
    if let Some(idx) = out.to_lowercase().find("password=") {
        out.replace_range(idx + 9.., "[REDACTED]");
    }
    out
}

/// `GET /api/v1/websites/{slug}/logs?type=access|error&limit=100`
pub async fn get_website_logs(
    _auth: crate::api::auth::AuthUser,
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(query): Query<WebsiteLogsQuery>,
) -> Result<Json<WebsiteLogsResponse>, ApiError> {
    if slug.is_empty()
        || !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ApiError::BadRequest("invalid site slug".to_string()));
    }

    let exists: Option<(String,)> =
        sqlx::query_as("SELECT id FROM websites WHERE site_slug = ?1 LIMIT 1")
            .bind(&slug)
            .fetch_optional(&state.db)
            .await
            .map_err(|e| ApiError::Internal(format!("failed to query website: {e}")))?;
    if exists.is_none() {
        return Err(ApiError::NotFound(format!("website '{slug}' not found")));
    }

    let log_type = match query.log_type.as_deref().unwrap_or("access") {
        "access" => "access",
        "error" => "error",
        other => {
            return Err(ApiError::BadRequest(format!(
                "invalid log type '{other}' (allowed: access, error)"
            )));
        }
    };
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let path = format!("/var/www/red-union/{slug}/logs/{log_type}.log");

    let limit_arg = (limit + 1).to_string();
    let output = tokio::process::Command::new("tail")
        .args(["-n", &limit_arg, &path])
        .output()
        .await
        .map_err(|e| ApiError::Internal(format!("failed to read website log: {e}")))?;

    let mut lines: Vec<String> = if output.status.success() {
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(redact_log_line)
            .collect()
    } else {
        Vec::new()
    };

    let truncated = lines.len() > limit;
    if truncated {
        lines.truncate(limit);
    }
    let returned_count = lines.len();

    Ok(Json(WebsiteLogsResponse {
        slug,
        log_type: log_type.to_string(),
        lines,
        returned_count,
        truncated,
    }))
}
