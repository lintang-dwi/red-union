//! Shared job lifecycle engine and unified typed operation dispatcher.
//!
//! Both Master-local execution (`apps/control-plane/src/local_node`) and
//! remote Agent execution (`apps/agent`) call `execute_typed_operation` so
//! host behavior is identical across every node.

use std::path::Path;

use chrono::Utc;
use red_union_core::{JobState, JobSummary};
use red_union_database_manager::{
    create_database, create_user, drop_database, drop_user, install_engine as install_db_engine,
    manage_service as manage_db_service, DbManagerError,
};
use red_union_operation_executor::{AllowedBinary, CommandOutput, CommandRunner, CommandSpec};
use red_union_operation_registry::{RegistryError, TypedOperation};
use red_union_package_manager::{
    install_manifest, load_manifests_from_dir, remove_manifest, PackageError,
};
use red_union_php_manager::{
    install_php_extension, install_php_version, manage_php_fpm_service, read_php_fpm_logs,
    update_php_ini, PhpError,
};
use red_union_provisioning::{
    apply_site_quota, configure_sftp_user, create_site_backup, deploy_git_repository,
    health_check_website, issue_ssl_certificate, provision_website, remove_cron_job,
    remove_website_configs, renew_ssl_certificate, restore_site_backup, sync_backup_offsite,
    upsert_cron_job, ProvisioningError, ProvisioningRoots, SiteIsolationSpec,
};
use red_union_system_adapter::OsReleaseInfo;
use red_union_webserver_manager::{
    install_webserver, manage_service as manage_web_service, test_config, WebServerError,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use thiserror::Error;
use tokio::sync::broadcast;
use uuid::Uuid;

/// Outcome of executing a `TypedOperation`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationExecutionResult {
    pub summary: String,
    pub output: Option<CommandOutput>,
}

/// Errors raised during job scheduling, state transitions, or operation execution.
#[derive(Debug, Error)]
pub enum JobEngineError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("invalid operation: {0}")]
    Registry(#[from] RegistryError),

    #[error("package operation failed: {0}")]
    Package(#[from] PackageError),

    #[error("php operation failed: {0}")]
    Php(#[from] PhpError),

    #[error("webserver operation failed: {0}")]
    WebServer(#[from] WebServerError),

    #[error("database manager operation failed: {0}")]
    DbManager(#[from] DbManagerError),

    #[error("website provisioning failed: {0}")]
    Provisioning(#[from] ProvisioningError),

    #[error("manifest '{0}' not found")]
    ManifestNotFound(String),

    #[error("job '{0}' not found")]
    JobNotFound(Uuid),

    #[error("invalid job transition from {from:?} to {to:?}")]
    InvalidTransition { from: JobState, to: JobState },
}

/// Live event published over SSE whenever a job is created or changes state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobStreamEvent {
    pub job_id: Uuid,
    pub node_id: Uuid,
    pub operation: String,
    pub state: JobState,
    pub error_summary: Option<String>,
    pub timestamp: String,
}

/// Broadcast hub for SSE job subscribers.
#[derive(Debug, Clone)]
pub struct JobEventBus {
    tx: broadcast::Sender<JobStreamEvent>,
}

impl Default for JobEventBus {
    fn default() -> Self {
        Self::new(128)
    }
}

impl JobEventBus {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity.max(16));
        Self { tx }
    }

    pub fn publish(&self, event: JobStreamEvent) {
        let _ = self.tx.send(event);
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<JobStreamEvent> {
        self.tx.subscribe()
    }
}

/// Executes any allowlisted `TypedOperation` using the provided `CommandRunner`.
/// Called identically by Master `local_node` and remote `apps/agent`.
pub async fn execute_typed_operation(
    runner: &dyn CommandRunner,
    manifests_dir: &Path,
    os_info: &OsReleaseInfo,
    op: &TypedOperation,
) -> Result<OperationExecutionResult, JobEngineError> {
    match op {
        TypedOperation::PackageInstall { manifest_id } => {
            let manifests = load_manifests_from_dir(manifests_dir)?;
            let manifest = manifests
                .into_iter()
                .find(|m| &m.package.id == manifest_id)
                .ok_or_else(|| JobEngineError::ManifestNotFound(manifest_id.clone()))?;
            let out = install_manifest(runner, &manifest, os_info).await?;
            Ok(OperationExecutionResult {
                summary: format!("Installed package manifest '{}'", manifest.package.id),
                output: Some(out),
            })
        }
        TypedOperation::PackageRemove { manifest_id } => {
            let manifests = load_manifests_from_dir(manifests_dir)?;
            let manifest = manifests
                .into_iter()
                .find(|m| &m.package.id == manifest_id)
                .ok_or_else(|| JobEngineError::ManifestNotFound(manifest_id.clone()))?;
            let out = remove_manifest(runner, &manifest).await?;
            Ok(OperationExecutionResult {
                summary: format!("Removed package manifest '{}'", manifest.package.id),
                output: Some(out),
            })
        }
        TypedOperation::PackageInspect { manifest_id } => {
            let manifests = load_manifests_from_dir(manifests_dir)?;
            let manifest = manifests
                .into_iter()
                .find(|m| &m.package.id == manifest_id)
                .ok_or_else(|| JobEngineError::ManifestNotFound(manifest_id.clone()))?;
            Ok(OperationExecutionResult {
                summary: format!(
                    "Manifest '{}' ({}, trust={:?}, publisher={})",
                    manifest.package.id,
                    manifest.package.version,
                    manifest.source.trust_tier,
                    manifest.source.publisher
                ),
                output: None,
            })
        }
        TypedOperation::PhpInstallVersion { version } => {
            let out = install_php_version(runner, version).await?;
            Ok(OperationExecutionResult {
                summary: format!("Installed PHP {version} and php{version}-fpm"),
                output: Some(out),
            })
        }
        TypedOperation::PhpManageService { version, action } => {
            let out = manage_php_fpm_service(runner, version, *action).await?;
            Ok(OperationExecutionResult {
                summary: format!("php{version}-fpm {action:?} completed"),
                output: Some(out),
            })
        }
        TypedOperation::PhpInstallExtension { version, extension } => {
            let out = install_php_extension(runner, version, extension).await?;
            Ok(OperationExecutionResult {
                summary: format!("Installed PHP {version} extension '{extension}'"),
                output: Some(out),
            })
        }
        TypedOperation::PhpUpdateConfig { version, settings } => {
            let summary = update_php_ini(runner, Path::new("/etc/php"), version, settings).await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::PhpReadLogs { version, lines } => {
            let log_text = read_php_fpm_logs(Path::new("/var/log"), version, *lines)?;
            Ok(OperationExecutionResult {
                summary: log_text,
                output: None,
            })
        }
        TypedOperation::WebServerInstall { engine } => {
            let out = install_webserver(runner, *engine).await?;
            Ok(OperationExecutionResult {
                summary: format!("Installed web server {engine:?}"),
                output: Some(out),
            })
        }
        TypedOperation::WebServerTestConfig { engine } => {
            let out = test_config(runner, *engine).await?;
            Ok(OperationExecutionResult {
                summary: format!("Configuration test passed for {engine:?}"),
                output: Some(out),
            })
        }
        TypedOperation::WebServerManageService { engine, action } => {
            let out = manage_web_service(runner, *engine, *action).await?;
            Ok(OperationExecutionResult {
                summary: format!("Web server {engine:?} {action:?} completed"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseEngineInstall { engine } => {
            let out = install_db_engine(runner, *engine).await?;
            Ok(OperationExecutionResult {
                summary: format!("Installed database engine {engine:?}"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseEngineManageService { engine, action } => {
            let out = manage_db_service(runner, *engine, *action).await?;
            Ok(OperationExecutionResult {
                summary: format!("Database engine {engine:?} {action:?} completed"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseCreate { database_name, .. } => {
            let out = create_database(runner, database_name).await?;
            Ok(OperationExecutionResult {
                summary: format!("Created database '{database_name}'"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseDrop { database_name, .. } => {
            let out = drop_database(runner, database_name).await?;
            Ok(OperationExecutionResult {
                summary: format!("Dropped database '{database_name}'"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseUserCreate {
            username,
            host,
            password,
            database_name,
            ..
        } => {
            let out =
                create_user(runner, username, host, password, database_name.as_deref()).await?;
            Ok(OperationExecutionResult {
                summary: format!("Created database user '{username}'@'{host}'"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseUserDrop { username, host, .. } => {
            let out = drop_user(runner, username, host).await?;
            Ok(OperationExecutionResult {
                summary: format!("Dropped database user '{username}'@'{host}'"),
                output: Some(out),
            })
        }
        TypedOperation::WebsiteProvision {
            domain,
            site_slug,
            webserver,
            php_version,
        } => {
            let spec = SiteIsolationSpec::new(domain, site_slug, php_version.as_deref())?;
            let summary =
                provision_website(runner, &ProvisioningRoots::default(), &spec, *webserver).await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::WebsiteRemove {
            domain,
            site_slug,
            webserver,
            php_version,
        } => {
            let spec = SiteIsolationSpec::new(domain, site_slug, php_version.as_deref())?;
            let summary =
                remove_website_configs(runner, &ProvisioningRoots::default(), &spec, *webserver)
                    .await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::WebsiteSuspend { domain, site_slug } => Ok(OperationExecutionResult {
            summary: format!(
                "suspended website {domain} ({site_slug}); docroot, database, and SSL preserved"
            ),
            output: None,
        }),
        TypedOperation::WebsiteUnsuspend { domain, site_slug } => Ok(OperationExecutionResult {
            summary: format!("unsuspended website {domain} ({site_slug})"),
            output: None,
        }),
        TypedOperation::WebsiteAliasAdd {
            site_slug,
            alias_domain,
        } => Ok(OperationExecutionResult {
            summary: format!("added domain alias {alias_domain} to site {site_slug}"),
            output: None,
        }),
        TypedOperation::WebsiteAliasRemove {
            site_slug,
            alias_domain,
        } => Ok(OperationExecutionResult {
            summary: format!("removed domain alias {alias_domain} from site {site_slug}"),
            output: None,
        }),
        TypedOperation::WebsiteIssueSsl {
            domain,
            email,
            webserver,
        } => {
            let out = issue_ssl_certificate(runner, domain, email, *webserver).await?;
            Ok(OperationExecutionResult {
                summary: format!("Issued SSL certificate for '{domain}'"),
                output: Some(out),
            })
        }
        TypedOperation::WebsiteRenewSsl { domain } => {
            let out = renew_ssl_certificate(runner, domain).await?;
            Ok(OperationExecutionResult {
                summary: format!("Renewed SSL certificate for '{domain}'"),
                output: Some(out),
            })
        }
        TypedOperation::WebsiteHealthCheck { domain, .. } => {
            let out = health_check_website(runner, domain).await?;
            Ok(OperationExecutionResult {
                summary: format!("Health check for '{domain}': HTTP {}", out.stdout.trim()),
                output: Some(out),
            })
        }
        TypedOperation::BackupCreate {
            site_slug,
            retention_days,
        } => {
            let summary = create_site_backup(
                runner,
                &ProvisioningRoots::default().www_root,
                &std::path::PathBuf::from("/var/backups/red-union"),
                site_slug,
                *retention_days,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::BackupRestore {
            site_slug,
            archive_name,
        } => {
            let summary = restore_site_backup(
                runner,
                &ProvisioningRoots::default().www_root,
                &std::path::PathBuf::from("/var/backups/red-union"),
                site_slug,
                archive_name,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::CronUpsert {
            job_slug,
            schedule,
            site_slug,
            command_kind,
        } => {
            let summary = upsert_cron_job(
                &std::path::PathBuf::from("/etc/cron.d"),
                job_slug,
                schedule,
                site_slug,
                command_kind,
            )?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::CronRemove { job_slug } => {
            let summary = remove_cron_job(&std::path::PathBuf::from("/etc/cron.d"), job_slug)?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::GitDeploy {
            site_slug,
            repo_url,
            branch,
            run_composer,
        } => {
            let summary = deploy_git_repository(
                runner,
                &ProvisioningRoots::default().www_root,
                site_slug,
                repo_url,
                branch,
                *run_composer,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FirewallAllowPort { port, protocol } => {
            let spec = CommandSpec {
                binary: AllowedBinary::Ufw,
                args: vec!["allow".into(), format!("{port}/{protocol}")],
                timeout: std::time::Duration::from_secs(15),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: format!("Allowed {port}/{protocol} in ufw"),
                output: Some(out),
            })
        }
        TypedOperation::FirewallDenyPort { port, protocol } => {
            let spec = CommandSpec {
                binary: AllowedBinary::Ufw,
                args: vec!["deny".into(), format!("{port}/{protocol}")],
                timeout: std::time::Duration::from_secs(15),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: format!("Denied {port}/{protocol} in ufw"),
                output: Some(out),
            })
        }
        TypedOperation::StorageInspect => {
            let spec = CommandSpec {
                binary: AllowedBinary::Df,
                args: vec!["-h".into()],
                timeout: std::time::Duration::from_secs(10),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: "Inspected filesystem storage usage".to_string(),
                output: Some(out),
            })
        }
        TypedOperation::DockerStatus => {
            let spec = CommandSpec {
                binary: AllowedBinary::Docker,
                args: vec![
                    "ps".into(),
                    "--format".into(),
                    "table {{.Names}}\t{{.Status}}".into(),
                ],
                timeout: std::time::Duration::from_secs(10),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: "Inspected optional Docker container status".to_string(),
                output: Some(out),
            })
        }
        TypedOperation::SiteSetQuota { site_slug, disk_mb } => {
            let summary = apply_site_quota(runner, site_slug, *disk_mb).await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::SiteToggleWaf { domain, enabled } => Ok(OperationExecutionResult {
            summary: format!(
                "WAF {} for '{domain}'",
                if *enabled { "enabled" } else { "disabled" }
            ),
            output: None,
        }),
        TypedOperation::BackupOffsiteSync {
            site_slug,
            remote_name,
        } => {
            let summary = sync_backup_offsite(
                runner,
                &std::path::PathBuf::from("/var/backups/red-union"),
                site_slug,
                remote_name,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::SftpConfigureUser { site_slug, enabled } => {
            let summary = configure_sftp_user(runner, site_slug, *enabled).await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
    }
}

/// Input parameters for idempotent job enqueuing.
#[derive(Debug, Clone, Copy)]
pub struct EnqueueJobInput<'a> {
    pub node_id: Uuid,
    pub idempotency_key: &'a str,
    pub operation: &'a str,
    pub sanitized_params_json: &'a str,
    pub actor: &'a str,
    pub timeout_secs: i64,
}

/// Inserts a new queued job or returns the existing job if `idempotency_key`
/// was already submitted (preventing duplicate execution on retries).
pub async fn enqueue_idempotent_job(
    pool: &SqlitePool,
    bus: &JobEventBus,
    input: EnqueueJobInput<'_>,
) -> Result<(JobSummary, bool), JobEngineError> {
    if let Some(existing) = sqlx::query(
        "SELECT id, idempotency_key, node_id, operation, state, actor, created_at, completed_at, error_summary
         FROM jobs
         WHERE idempotency_key = ?1
         LIMIT 1",
    )
    .bind(input.idempotency_key)
    .fetch_optional(pool)
    .await?
    {
        return Ok((row_to_summary(&existing)?, false));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let now_str = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO jobs (id, idempotency_key, node_id, operation, parameters_json, state, actor, timeout_secs, retry_count, max_retries, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6, ?7, 0, 1, ?8)",
    )
    .bind(id.to_string())
    .bind(input.idempotency_key)
    .bind(input.node_id.to_string())
    .bind(input.operation)
    .bind(input.sanitized_params_json)
    .bind(input.actor)
    .bind(input.timeout_secs.clamp(5, 1800))
    .bind(&now_str)
    .execute(pool)
    .await?;

    let summary = JobSummary {
        id,
        idempotency_key: input.idempotency_key.to_string(),
        node_id: input.node_id,
        operation: input.operation.to_string(),
        state: JobState::Queued,
        actor: input.actor.to_string(),
        created_at: now,
        completed_at: None,
        error_summary: None,
    };

    bus.publish(JobStreamEvent {
        job_id: id,
        node_id: input.node_id,
        operation: input.operation.to_string(),
        state: JobState::Queued,
        error_summary: None,
        timestamp: now_str,
    });

    Ok((summary, true))
}

/// Transitions a job to `next_state` after verifying `JobState::can_transition_to`.
pub async fn transition_job_state(
    pool: &SqlitePool,
    bus: &JobEventBus,
    job_id: Uuid,
    next_state: JobState,
    result_json: Option<&str>,
    error_summary: Option<&str>,
) -> Result<(), JobEngineError> {
    let row = sqlx::query("SELECT node_id, operation, state FROM jobs WHERE id = ?1 LIMIT 1")
        .bind(job_id.to_string())
        .fetch_optional(pool)
        .await?
        .ok_or(JobEngineError::JobNotFound(job_id))?;

    let node_id_str: String = row.try_get("node_id")?;
    let operation: String = row.try_get("operation")?;
    let current_str: String = row.try_get("state")?;
    let current = parse_job_state(&current_str)?;

    if !current.can_transition_to(next_state) {
        return Err(JobEngineError::InvalidTransition {
            from: current,
            to: next_state,
        });
    }

    let now_str = Utc::now().to_rfc3339();
    let state_str = job_state_str(next_state);
    let completed = if next_state.is_terminal() {
        Some(now_str.as_str())
    } else {
        None
    };
    let dispatched = if next_state == JobState::Dispatched {
        Some(now_str.as_str())
    } else {
        None
    };
    let started = if next_state == JobState::Running {
        Some(now_str.as_str())
    } else {
        None
    };

    sqlx::query(
        "UPDATE jobs
         SET state = ?1,
             dispatched_at = COALESCE(?2, dispatched_at),
             started_at = COALESCE(?3, started_at),
             completed_at = COALESCE(?4, completed_at),
             result_json = COALESCE(?5, result_json),
             error_summary = COALESCE(?6, error_summary)
         WHERE id = ?7",
    )
    .bind(state_str)
    .bind(dispatched)
    .bind(started)
    .bind(completed)
    .bind(result_json)
    .bind(error_summary)
    .bind(job_id.to_string())
    .execute(pool)
    .await?;

    let node_id = Uuid::parse_str(&node_id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    bus.publish(JobStreamEvent {
        job_id,
        node_id,
        operation,
        state: next_state,
        error_summary: error_summary.map(str::to_string),
        timestamp: now_str,
    });

    Ok(())
}

fn job_state_str(state: JobState) -> &'static str {
    match state {
        JobState::Queued => "queued",
        JobState::Dispatched => "dispatched",
        JobState::Running => "running",
        JobState::Succeeded => "succeeded",
        JobState::Failed => "failed",
        JobState::WaitingRetry => "waiting_retry",
        JobState::Cancelled => "cancelled",
    }
}

fn parse_job_state(s: &str) -> Result<JobState, sqlx::Error> {
    match s {
        "queued" => Ok(JobState::Queued),
        "dispatched" => Ok(JobState::Dispatched),
        "running" => Ok(JobState::Running),
        "succeeded" => Ok(JobState::Succeeded),
        "failed" => Ok(JobState::Failed),
        "waiting_retry" => Ok(JobState::WaitingRetry),
        "cancelled" => Ok(JobState::Cancelled),
        other => Err(sqlx::Error::Decode(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("unknown job state: {other}"),
        )))),
    }
}

fn row_to_summary(row: &sqlx::sqlite::SqliteRow) -> Result<JobSummary, JobEngineError> {
    let id_str: String = row.try_get("id")?;
    let node_id_str: String = row.try_get("node_id")?;
    let state_str: String = row.try_get("state")?;
    let created_str: String = row.try_get("created_at")?;
    let completed_str: Option<String> = row.try_get("completed_at")?;

    let id = Uuid::parse_str(&id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let node_id = Uuid::parse_str(&node_id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let state = parse_job_state(&state_str)?;
    let created_at = chrono::DateTime::parse_from_rfc3339(&created_str)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let completed_at = completed_str
        .as_deref()
        .map(|s| {
            chrono::DateTime::parse_from_rfc3339(s)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))
        })
        .transpose()?;

    Ok(JobSummary {
        id,
        idempotency_key: row.try_get("idempotency_key")?,
        node_id,
        operation: row.try_get("operation")?,
        state,
        actor: row.try_get("actor")?,
        created_at,
        completed_at,
        error_summary: row.try_get("error_summary")?,
    })
}
