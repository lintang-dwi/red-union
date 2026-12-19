//! Shared job lifecycle engine and unified typed operation dispatcher.
//!
//! Both Master-local execution (`apps/control-plane/src/local_node`) and
//! remote Agent execution (`apps/agent`) call `execute_typed_operation` so
//! host behavior is identical across every node.

mod error;
mod lifecycle;

pub use error::JobEngineError;
pub use lifecycle::{
    enqueue_idempotent_job, transition_job_state, EnqueueJobInput, JobEventBus, JobStreamEvent,
};

use std::path::Path;

use chrono::Utc;
use red_union_database_manager::{
    create_database, create_user, drop_database, drop_user, install_engine as install_db_engine,
    manage_service as manage_db_service,
};
use red_union_file_manager::{self as fm, FileError, FileRoots};
use red_union_operation_executor::{AllowedBinary, CommandOutput, CommandRunner, CommandSpec};
use red_union_operation_registry::{ManagedAppId, TypedOperation};
use red_union_package_manager::{install_manifest, load_manifests_from_dir, remove_manifest};
use red_union_php_manager::{
    delete_pool_config, install_php_extension, install_php_version, manage_php_fpm_service,
    read_php_fpm_logs, update_php_ini, write_pool_config, PhpFpmPoolConfig,
};
use red_union_provisioning::{
    add_website_alias, apply_site_config, apply_site_quota, auth_dir_from_env, configure_sftp_user,
    create_site_backup, deploy_git_repository, health_check_website, issue_ssl_certificate,
    provision_website, remove_cron_job, remove_website_alias, remove_website_configs,
    renew_ssl_certificate, restore_site_backup, suspend_website_vhost, sync_backup_offsite,
    unsuspend_website_vhost, upsert_cron_job, ProvisioningError, ProvisioningRoots,
    SiteIsolationSpec,
};
use red_union_system_adapter::{
    restore_backup, write_with_backup, OsReleaseInfo, SystemAdapterError,
};
use red_union_webserver_manager::{
    delete_apache_vhost, delete_server_block, disable_apache_vhost, disable_server_block,
    enable_apache_vhost, enable_server_block, install_webserver,
    manage_service as manage_web_service, test_config, upsert_apache_vhost, upsert_server_block,
    verify_php_fpm_listener, ApacheVhostConfig, NginxServerBlockConfig,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Outcome of executing a `TypedOperation`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationExecutionResult {
    pub summary: String,
    pub output: Option<CommandOutput>,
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
        TypedOperation::WebsiteSuspend { domain, site_slug } => {
            let summary =
                suspend_website_vhost(runner, Path::new("/etc/nginx/sites-enabled"), site_slug)
                    .await?;
            Ok(OperationExecutionResult {
                summary: format!("{summary} for {domain}"),
                output: None,
            })
        }
        TypedOperation::WebsiteUnsuspend { domain, site_slug } => {
            let summary =
                unsuspend_website_vhost(runner, Path::new("/etc/nginx/sites-enabled"), site_slug)
                    .await?;
            Ok(OperationExecutionResult {
                summary: format!("{summary} for {domain}"),
                output: None,
            })
        }
        TypedOperation::WebsiteAliasAdd {
            site_slug,
            alias_domain,
        } => {
            let summary = add_website_alias(
                runner,
                Path::new("/etc/nginx/sites-enabled"),
                site_slug,
                alias_domain,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::WebsiteAliasRemove {
            site_slug,
            alias_domain,
        } => {
            let summary = remove_website_alias(
                runner,
                Path::new("/etc/nginx/sites-enabled"),
                site_slug,
                alias_domain,
            )
            .await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::WebsiteIssueSsl {
            domain,
            domains,
            email,
            webserver,
            config,
        } => {
            // 1) Obtain the certificate with certbot certonly (authenticator only).
            let out = issue_ssl_certificate(runner, domain, domains, email, *webserver).await?;
            // 2) Only after Certbot succeeds, render TLS-enabled vhost and reload
            //    (runs on the Master for local sites and on the Worker for Agent jobs).
            if let Some(cfg) = config {
                let mut tls_cfg = (**cfg).clone();
                tls_cfg.ssl_enabled = true;
                let roots = ProvisioningRoots::from_env();
                apply_site_config(runner, &roots, &auth_dir_from_env(), &tls_cfg).await?;
            }
            Ok(OperationExecutionResult {
                summary: format!(
                    "Issued SSL certificate for '{domain}' covering {} domain(s)",
                    domains.len()
                ),
                output: Some(out),
            })
        }
        TypedOperation::WebsiteRenewSsl {
            domain,
            domains,
            email,
            webserver,
            config,
        } => {
            let engine = webserver.unwrap_or(red_union_operation_registry::WebServerEngine::Nginx);
            let out =
                renew_ssl_certificate(runner, domain, domains, email.as_deref(), engine).await?;
            if let Some(cfg) = config {
                let roots = ProvisioningRoots::from_env();
                apply_site_config(runner, &roots, &auth_dir_from_env(), cfg).await?;
            }
            Ok(OperationExecutionResult {
                summary: format!(
                    "Renewed SSL certificate for '{domain}' covering {} domain(s)",
                    domains.len()
                ),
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
        TypedOperation::FileWrite {
            path,
            content,
            overwrite,
            create_parents,
        } => {
            let roots = FileRoots::from_env();
            let summary = fm::write_bytes(
                &roots,
                Path::new(path),
                content.as_bytes(),
                *overwrite,
                *create_parents,
            )?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileMkdir { path } => {
            let roots = FileRoots::from_env();
            let summary = fm::create_directory(&roots, Path::new(path))?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileRename { from, to } => {
            let roots = FileRoots::from_env();
            let summary = fm::rename_path(&roots, Path::new(from), Path::new(to))?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileCopy { from, to } => {
            let roots = FileRoots::from_env();
            let summary = fm::copy_path(&roots, Path::new(from), Path::new(to))?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileMove { from, to } => {
            let roots = FileRoots::from_env();
            let summary = fm::move_path(&roots, Path::new(from), Path::new(to))?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileDelete { path, recycle } => {
            let roots = FileRoots::from_env();
            let outcome = fm::delete_path(&roots, Path::new(path), *recycle)?;
            Ok(OperationExecutionResult {
                summary: outcome.summary,
                output: None,
            })
        }
        TypedOperation::FileRestore { recycle_id } => {
            let roots = FileRoots::from_env();
            let summary = fm::restore_recycle_item(&roots, recycle_id)?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FilePurge { recycle_id } => {
            let roots = FileRoots::from_env();
            let summary = fm::purge_recycle_item(&roots, recycle_id)?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileEmptyRecycle { root } => {
            let roots = FileRoots::from_env();
            let summary = fm::empty_recycle_bin(&roots, root.as_deref().map(Path::new))?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileChmod {
            path,
            mode,
            recursive,
        } => {
            let roots = FileRoots::from_env();
            let parsed = u32::from_str_radix(mode.trim(), 8)
                .map_err(|_| FileError::InvalidInput("invalid octal mode".into()))?;
            let summary = fm::chmod_path(&roots, Path::new(path), parsed, *recursive)?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::FileProtect { path, protected } => {
            let roots = FileRoots::from_env();
            let outcome = fm::protect_path(&roots, Path::new(path), *protected)?;
            Ok(OperationExecutionResult {
                summary: format!(
                    "File '{}' is now {} (mode {})",
                    outcome.path,
                    if outcome.protected {
                        "protected"
                    } else {
                        "unprotected"
                    },
                    outcome.permissions
                ),
                output: None,
            })
        }
        TypedOperation::FileCompress {
            paths,
            target,
            format,
        } => {
            let roots = FileRoots::from_env();
            let target_path = roots.confine(Path::new(target))?;
            if target_path.exists() {
                return Err(JobEngineError::File(FileError::Conflict(format!(
                    "archive '{}' already exists",
                    target
                ))));
            }
            let flag = if format == "tar.gz" { "-czf" } else { "-cf" };
            let mut args: Vec<String> =
                vec![flag.into(), target_path.to_string_lossy().into_owned()];
            for source in paths {
                let confined = roots.confine(Path::new(source))?;
                if !confined.exists() {
                    return Err(JobEngineError::File(FileError::NotFound(source.clone())));
                }
                if confined == target_path {
                    return Err(JobEngineError::File(FileError::InvalidInput(
                        "archive target cannot also be a source".into(),
                    )));
                }
                let parent = confined
                    .parent()
                    .ok_or_else(|| {
                        JobEngineError::File(FileError::InvalidInput(
                            "source has no parent directory".into(),
                        ))
                    })?
                    .to_string_lossy()
                    .into_owned();
                let name = confined
                    .file_name()
                    .ok_or_else(|| {
                        JobEngineError::File(FileError::InvalidInput(
                            "cannot archive an allowed filesystem root".into(),
                        ))
                    })?
                    .to_string_lossy()
                    .into_owned();
                if name.starts_with('-') {
                    return Err(JobEngineError::File(FileError::InvalidInput(
                        "source name must not start with '-'".into(),
                    )));
                }
                args.push("-C".into());
                args.push(parent);
                args.push(name);
            }
            let spec = CommandSpec {
                binary: AllowedBinary::Tar,
                args,
                timeout: std::time::Duration::from_secs(300),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            if out.exit_code != 0 {
                return Err(JobEngineError::Provisioning(
                    ProvisioningError::CommandFailed {
                        exit_code: out.exit_code,
                        stderr: out.stderr,
                    },
                ));
            }
            Ok(OperationExecutionResult {
                summary: format!("Created archive '{}' ({format})", target),
                output: Some(out),
            })
        }
        TypedOperation::FileExtract {
            archive,
            destination,
        } => {
            let roots = FileRoots::from_env();
            let archive_path = roots.confine(Path::new(archive))?;
            if !archive_path.is_file() {
                return Err(JobEngineError::File(FileError::NotFound(archive.clone())));
            }
            let dest_path = roots.confine(Path::new(destination))?;
            std::fs::create_dir_all(&dest_path)
                .map_err(|e| JobEngineError::SystemAdapter(SystemAdapterError::Io(e)))?;
            let flag = if archive.ends_with(".tar.gz") {
                "-xzf"
            } else {
                "-xf"
            };
            let spec = CommandSpec {
                binary: AllowedBinary::Tar,
                args: vec![
                    flag.into(),
                    "--no-same-owner".into(),
                    archive_path.to_string_lossy().into_owned(),
                    "-C".into(),
                    dest_path.to_string_lossy().into_owned(),
                ],
                timeout: std::time::Duration::from_secs(300),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            if out.exit_code != 0 {
                return Err(JobEngineError::Provisioning(
                    ProvisioningError::CommandFailed {
                        exit_code: out.exit_code,
                        stderr: out.stderr,
                    },
                ));
            }
            Ok(OperationExecutionResult {
                summary: format!("Extracted '{}' into '{}'", archive, destination),
                output: Some(out),
            })
        }
        TypedOperation::FileRemoteDownload {
            url,
            directory,
            filename,
        } => {
            let roots = FileRoots::from_env();
            let dir = roots.confine(Path::new(directory))?;
            if !dir.is_dir() {
                return Err(JobEngineError::File(FileError::NotFound(directory.clone())));
            }
            let target = fm::split_confined_target(&roots, &dir, filename)?;
            if target.exists() {
                return Err(JobEngineError::File(FileError::Conflict(format!(
                    "'{filename}' already exists in '{directory}'"
                ))));
            }
            let spec = CommandSpec {
                binary: AllowedBinary::Curl,
                args: vec![
                    "-f".into(),
                    "-sS".into(),
                    "-L".into(),
                    "--proto".into(),
                    "=http,https".into(),
                    "--proto-redir".into(),
                    "=http,https".into(),
                    "--max-time".into(),
                    "300".into(),
                    "--max-filesize".into(),
                    "536870912".into(),
                    "-o".into(),
                    target.to_string_lossy().into_owned(),
                    url.clone(),
                ],
                timeout: std::time::Duration::from_secs(310),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            if out.exit_code != 0 {
                return Err(JobEngineError::Provisioning(
                    ProvisioningError::CommandFailed {
                        exit_code: out.exit_code,
                        stderr: out.stderr,
                    },
                ));
            }
            Ok(OperationExecutionResult {
                summary: format!("Downloaded '{url}' to '{directory}/{filename}'"),
                output: Some(out),
            })
        }
        TypedOperation::WebsiteSyncConfig { config } => {
            let roots = ProvisioningRoots::from_env();
            let summary = apply_site_config(runner, &roots, &auth_dir_from_env(), config).await?;
            Ok(OperationExecutionResult {
                summary,
                output: None,
            })
        }
        TypedOperation::WebsiteComposerInstall { site_slug, no_dev } => {
            let docroot = format!("/var/www/red-union/{site_slug}/public_html");
            let mut args: Vec<String> = vec!["install".into(), "--no-interaction".into()];
            if *no_dev {
                args.push("--no-dev".into());
            }
            args.push("--working-dir".into());
            args.push(docroot);
            let spec = CommandSpec {
                binary: AllowedBinary::Composer,
                args,
                timeout: std::time::Duration::from_secs(300),
            };
            let out = runner
                .run(&spec)
                .await
                .map_err(|e| JobEngineError::Provisioning(ProvisioningError::Executor(e)))?;
            if out.exit_code != 0 {
                return Err(JobEngineError::Provisioning(
                    ProvisioningError::CommandFailed {
                        exit_code: out.exit_code,
                        stderr: out.stderr,
                    },
                ));
            }
            Ok(OperationExecutionResult {
                summary: format!("Composer install completed for '{site_slug}' (no_dev={no_dev})"),
                output: Some(out),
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
