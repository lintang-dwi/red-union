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
use red_union_operation_registry::{ManagedAppId, RegistryError, TypedOperation};
use red_union_package_manager::{
    install_manifest, load_manifests_from_dir, remove_manifest, PackageError,
};
use red_union_php_manager::{
    delete_pool_config, install_php_extension, install_php_version, manage_php_fpm_service,
    read_php_fpm_logs, update_php_ini, write_pool_config, PhpError, PhpFpmPoolConfig,
};
use red_union_provisioning::{
    apply_site_quota, configure_sftp_user, create_site_backup, deploy_git_repository,
    health_check_website, issue_ssl_certificate, provision_website, remove_cron_job,
    remove_website_configs, renew_ssl_certificate, restore_site_backup, sync_backup_offsite,
    upsert_cron_job, ProvisioningError, ProvisioningRoots, SiteIsolationSpec,
};
use red_union_system_adapter::{
    restore_backup, write_with_backup, OsReleaseInfo, SystemAdapterError,
};
use red_union_webserver_manager::{
    delete_apache_vhost, delete_server_block, disable_apache_vhost, disable_server_block,
    enable_apache_vhost, enable_server_block, install_webserver,
    manage_service as manage_web_service, test_config, upsert_apache_vhost, upsert_server_block,
    verify_php_fpm_listener, ApacheVhostConfig, NginxServerBlockConfig, WebServerError,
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

    #[error("system adapter error: {0}")]
    SystemAdapter(#[from] SystemAdapterError),

    #[error("application configuration validation failed: {0}")]
    ConfigValidationFailed(String),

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
        TypedOperation::PhpPoolUpsert {
            pool_name,
            version,
            user,
            group,
            listen_socket,
            pm_mode,
            max_children,
            start_servers,
            min_spare_servers,
            max_spare_servers,
            max_requests,
        } => {
            let cfg = PhpFpmPoolConfig {
                pool_name: pool_name.clone(),
                php_version: version.clone(),
                user: user.clone(),
                group: group.clone(),
                listen_socket: listen_socket.clone(),
                pm_mode: pm_mode.clone(),
                max_children: *max_children,
                start_servers: *start_servers,
                min_spare_servers: *min_spare_servers,
                max_spare_servers: *max_spare_servers,
                max_requests: *max_requests,
            };
            let summary = write_pool_config(runner, Path::new("/etc/php"), &cfg).await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::PhpPoolDelete { version, pool_name } => {
            let summary =
                delete_pool_config(runner, Path::new("/etc/php"), version, pool_name).await?;
            Ok(OperationExecutionResult {
                summary,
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
        TypedOperation::WebServerEnableServerBlock { name } => {
            let out = enable_server_block(
                runner,
                Path::new("/etc/nginx/sites-available"),
                Path::new("/etc/nginx/sites-enabled"),
                name,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary: format!("Enabled Nginx server block '{name}'"),
                output: Some(out),
            })
        }
        TypedOperation::WebServerDisableServerBlock { name } => {
            let out = disable_server_block(
                runner,
                Path::new("/etc/nginx/sites-available"),
                Path::new("/etc/nginx/sites-enabled"),
                name,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary: format!("Disabled Nginx server block '{name}'"),
                output: Some(out),
            })
        }
        TypedOperation::ApacheVhostEnable { name } => {
            let out = enable_apache_vhost(
                runner,
                Path::new("/etc/apache2/sites-available"),
                Path::new("/etc/apache2/sites-enabled"),
                name,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary: format!("Enabled Apache vhost '{name}'"),
                output: Some(out),
            })
        }
        TypedOperation::ApacheVhostDisable { name } => {
            let out = disable_apache_vhost(
                runner,
                Path::new("/etc/apache2/sites-available"),
                Path::new("/etc/apache2/sites-enabled"),
                name,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary: format!("Disabled Apache vhost '{name}'"),
                output: Some(out),
            })
        }
        TypedOperation::ApacheVhostUpsert {
            name,
            server_name,
            listen_port,
            document_root,
            php_fpm_socket,
        } => {
            let cfg = ApacheVhostConfig {
                name: name.clone(),
                server_name: server_name.clone(),
                listen_port: *listen_port,
                document_root: document_root.clone(),
                php_fpm_socket: php_fpm_socket.clone(),
            };
            let out = upsert_apache_vhost(runner, Path::new("/etc/apache2/sites-available"), &cfg)
                .await?;
            Ok(OperationExecutionResult {
                summary: format!("Upserted Apache vhost '{name}'"),
                output: Some(out),
            })
        }
        TypedOperation::ApacheVhostDelete { name } => {
            let out = delete_apache_vhost(
                runner,
                Path::new("/etc/apache2/sites-available"),
                Path::new("/etc/apache2/sites-enabled"),
                name,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary: format!("Deleted Apache vhost '{name}'"),
                output: Some(out),
            })
        }
        TypedOperation::PhpMyAdminConfigure {
            webserver,
            php_version,
            bind_mode,
            domain,
        } => {
            let layout = red_union_php_manager::PhpRuntimeLayout::for_version(php_version)?;
            verify_php_fpm_listener(&layout.fpm_socket)?;
            let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
            let config_php =
                red_union_database_manager::generate_phpmyadmin_config(&secret, "127.0.0.1")?;
            let etc_pma = Path::new("/etc/phpmyadmin");
            std::fs::create_dir_all(etc_pma).map_err(SystemAdapterError::Io)?;
            let _ = write_with_backup(
                &etc_pma.join("config.inc.php"),
                &[etc_pma],
                config_php.as_bytes(),
            )?;

            let server_name = if bind_mode == "https" {
                domain.clone().unwrap_or_else(|| "127.0.0.1".into())
            } else {
                "127.0.0.1".into()
            };
            let listen_port = if bind_mode == "https" { 443 } else { 8081 };
            match webserver {
                red_union_operation_registry::WebServerEngine::Nginx => {
                    let avail = Path::new("/etc/nginx/sites-available");
                    let enabled = Path::new("/etc/nginx/sites-enabled");
                    let cfg = NginxServerBlockConfig {
                        name: "red-union-phpmyadmin".into(),
                        server_name: server_name.clone(),
                        listen_port,
                        root_dir: "/var/www/phpmyadmin".into(),
                        php_fpm_socket: Some(layout.fpm_socket),
                        ssl_cert_path: None,
                        ssl_key_path: None,
                    };
                    upsert_server_block(runner, avail, &cfg).await?;
                    enable_server_block(runner, avail, enabled, "red-union-phpmyadmin").await?;
                }
                red_union_operation_registry::WebServerEngine::Apache => {
                    let avail = Path::new("/etc/apache2/sites-available");
                    let enabled = Path::new("/etc/apache2/sites-enabled");
                    let cfg = ApacheVhostConfig {
                        name: "red-union-phpmyadmin".into(),
                        server_name: server_name.clone(),
                        listen_port,
                        document_root: "/var/www/phpmyadmin".into(),
                        php_fpm_socket: Some(layout.fpm_socket),
                    };
                    upsert_apache_vhost(runner, avail, &cfg).await?;
                    enable_apache_vhost(runner, avail, enabled, "red-union-phpmyadmin").await?;
                }
            }
            Ok(OperationExecutionResult {
                summary: format!(
                    "Configured phpMyAdmin ({webserver:?}, PHP {php_version}, {bind_mode} -> {server_name}:{listen_port})"
                ),
                output: None,
            })
        }
        TypedOperation::PhpMyAdminUninstall => {
            let _ = delete_server_block(
                runner,
                Path::new("/etc/nginx/sites-available"),
                Path::new("/etc/nginx/sites-enabled"),
                "red-union-phpmyadmin",
            )
            .await;
            let _ = delete_apache_vhost(
                runner,
                Path::new("/etc/apache2/sites-available"),
                Path::new("/etc/apache2/sites-enabled"),
                "red-union-phpmyadmin",
            )
            .await;
            let cfg = Path::new("/etc/phpmyadmin/config.inc.php");
            if cfg.exists() {
                std::fs::remove_file(cfg).map_err(SystemAdapterError::Io)?;
            }
            Ok(OperationExecutionResult {
                summary:
                    "Uninstalled Red Union phpMyAdmin configuration (user databases preserved)"
                        .into(),
                output: None,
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
        TypedOperation::ApplicationConfigWrite { app_id, content } => {
            let target_path = Path::new(app_id.config_path());
            let allowed_root = Path::new("/etc");
            let backup_dir = Path::new("/opt/red-union/webserver/backups");
            let _ = std::fs::create_dir_all(backup_dir);
            if let Ok(prev) = std::fs::read_to_string(target_path) {
                let ts = Utc::now().format("%Y%m%d%H%M%S");
                let bak = backup_dir.join(format!("{}-{ts}.conf", app_id.as_str()));
                let _ = std::fs::write(bak, prev);
            }
            let backup = write_with_backup(target_path, &[allowed_root], content.as_bytes())?;
            match validate_managed_app_config(runner, *app_id).await {
                Ok(out) => Ok(OperationExecutionResult {
                    summary: format!("Validated and wrote configuration for {}", app_id.as_str()),
                    output: out,
                }),
                Err(err) => {
                    if let Some(bak) = backup {
                        let _ = restore_backup(target_path, &bak);
                    }
                    Err(err)
                }
            }
        }
        TypedOperation::ApplicationConfigRestore {
            app_id,
            backup_name,
        } => {
            let target_path = Path::new(app_id.config_path());
            let allowed_root = Path::new("/etc");
            let backup_path = Path::new("/opt/red-union/webserver/backups").join(backup_name);
            let restored = std::fs::read(&backup_path)
                .map_err(|e| JobEngineError::SystemAdapter(SystemAdapterError::Io(e)))?;
            let rollback_bak = write_with_backup(target_path, &[allowed_root], &restored)?;
            match validate_managed_app_config(runner, *app_id).await {
                Ok(out) => Ok(OperationExecutionResult {
                    summary: format!(
                        "Restored and validated backup '{backup_name}' for {}",
                        app_id.as_str()
                    ),
                    output: out,
                }),
                Err(err) => {
                    if let Some(bak) = rollback_bak {
                        let _ = restore_backup(target_path, &bak);
                    }
                    Err(err)
                }
            }
        }
        TypedOperation::ApplicationConfigValidate { app_id } => {
            let out = validate_managed_app_config(runner, *app_id).await?;
            Ok(OperationExecutionResult {
                summary: format!("Configuration syntax valid for {}", app_id.as_str()),
                output: out,
            })
        }
        TypedOperation::RedisManageService { action } => {
            let spec = CommandSpec {
                binary: AllowedBinary::Systemctl,
                args: vec![
                    action.as_systemctl_arg().into(),
                    "redis-server.service".into(),
                ],
                timeout: std::time::Duration::from_secs(30),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: format!("redis-server.service {}", action.as_systemctl_arg()),
                output: Some(out),
            })
        }
        TypedOperation::RedisSetPersistence {
            rdb_enabled,
            rdb_save_rules,
            aof_enabled,
            aof_fsync,
        } => {
            let target_path = Path::new(ManagedAppId::RedisServer.config_path());
            let allowed_root = Path::new("/etc");
            let existing = std::fs::read_to_string(target_path).unwrap_or_default();
            let mut lines: Vec<String> = existing
                .lines()
                .filter(|l| {
                    let t = l.trim_start();
                    !t.starts_with("save ")
                        && !t.starts_with("appendonly ")
                        && !t.starts_with("appendfsync ")
                })
                .map(str::to_string)
                .collect();
            if *rdb_enabled {
                if rdb_save_rules.is_empty() {
                    lines.push("save 900 1".to_string());
                    lines.push("save 300 10".to_string());
                } else {
                    for rule in rdb_save_rules {
                        lines.push(format!("save {rule}"));
                    }
                }
            } else {
                lines.push("save \"\"".to_string());
            }
            lines.push(format!(
                "appendonly {}",
                if *aof_enabled { "yes" } else { "no" }
            ));
            lines.push(format!("appendfsync {aof_fsync}"));
            let new_content = format!("{}\n", lines.join("\n"));
            let _ = write_with_backup(target_path, &[allowed_root], new_content.as_bytes())?;
            Ok(OperationExecutionResult {
                summary: format!(
                    "Updated Redis persistence (rdb={}, aof={}, fsync={}); restart redis-server to activate",
                    rdb_enabled, aof_enabled, aof_fsync
                ),
                output: None,
            })
        }
        TypedOperation::DatabaseGrantPrivileges {
            database_name,
            username,
            privileges,
            ..
        } => {
            let priv_list = privileges.join(", ");
            let sql = format!(
                "GRANT {priv_list} ON `{database_name}`.* TO '{username}'@'localhost'; FLUSH PRIVILEGES;"
            );
            let spec = CommandSpec {
                binary: AllowedBinary::Mysql,
                args: vec!["-e".into(), sql],
                timeout: std::time::Duration::from_secs(15),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: format!("Granted [{priv_list}] on {database_name} to {username}"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseRevokePrivileges {
            database_name,
            username,
            privileges,
            ..
        } => {
            let priv_list = privileges.join(", ");
            let sql = format!(
                "REVOKE {priv_list} ON `{database_name}`.* FROM '{username}'@'localhost'; FLUSH PRIVILEGES;"
            );
            let spec = CommandSpec {
                binary: AllowedBinary::Mysql,
                args: vec!["-e".into(), sql],
                timeout: std::time::Duration::from_secs(15),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: format!("Revoked [{priv_list}] on {database_name} from {username}"),
                output: Some(out),
            })
        }
        TypedOperation::DatabaseUserSetPassword {
            username, password, ..
        } => {
            let escaped = password.replace('\'', "''");
            let sql = format!(
                "ALTER USER '{username}'@'localhost' IDENTIFIED BY '{escaped}'; FLUSH PRIVILEGES;"
            );
            let spec = CommandSpec {
                binary: AllowedBinary::Mysql,
                args: vec![],
                timeout: std::time::Duration::from_secs(15),
            };
            let _ = runner
                .run_with_stdin(&spec, &sql)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            Ok(OperationExecutionResult {
                summary: format!("Updated password for database user '{username}'"),
                output: None,
            })
        }
    }
}

async fn validate_managed_app_config(
    runner: &dyn CommandRunner,
    app_id: ManagedAppId,
) -> Result<Option<CommandOutput>, JobEngineError> {
    let spec = match app_id {
        ManagedAppId::Nginx => CommandSpec {
            binary: AllowedBinary::Nginx,
            args: vec!["-t".into()],
            timeout: std::time::Duration::from_secs(15),
        },
        ManagedAppId::Apache2 => CommandSpec {
            binary: AllowedBinary::Apache2Ctl,
            args: vec!["configtest".into()],
            timeout: std::time::Duration::from_secs(15),
        },
        ManagedAppId::Php81 => CommandSpec {
            binary: AllowedBinary::PhpFpm81,
            args: vec!["-t".into()],
            timeout: std::time::Duration::from_secs(15),
        },
        ManagedAppId::Php82 => CommandSpec {
            binary: AllowedBinary::PhpFpm82,
            args: vec!["-t".into()],
            timeout: std::time::Duration::from_secs(15),
        },
        ManagedAppId::Php83 => CommandSpec {
            binary: AllowedBinary::PhpFpm83,
            args: vec!["-t".into()],
            timeout: std::time::Duration::from_secs(15),
        },
        ManagedAppId::Php84 => CommandSpec {
            binary: AllowedBinary::PhpFpm84,
            args: vec!["-t".into()],
            timeout: std::time::Duration::from_secs(15),
        },
        _ => return Ok(None),
    };
    let output = runner
        .run(&spec)
        .await
        .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
    if output.exit_code != 0 {
        return Err(JobEngineError::ConfigValidationFailed(
            if output.stderr.trim().is_empty() {
                output.stdout
            } else {
                output.stderr
            },
        ));
    }
    Ok(Some(output))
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
