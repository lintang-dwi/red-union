//! Per-site Linux user, document root, isolated PHP-FPM pool, virtual host,
//! and Let's Encrypt SSL provisioning for Red Union (Phase 2).

use std::path::{Path, PathBuf};
use std::time::Duration;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{
    validate_cert_domains, validate_cron_schedule, validate_domain_name, validate_email,
    validate_php_version, validate_site_slug, validate_slug, RegistryError, ServiceAction,
    WebServerEngine,
};
use red_union_php_manager::{manage_php_fpm_service, PhpError};
use red_union_system_adapter::{restore_backup, write_with_backup, SystemAdapterError};
use red_union_webserver_manager::{apply_config_safely, manage_service, WebServerError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod site_config;
pub mod ssl;
pub use site_config::{
    apply_site_config, auth_dir_from_env, render_maintenance_html, render_site_vhost,
    render_site_vhost_with_paths, RED_UNION_AUTH_DIR,
};
pub use ssl::{
    decode_certificate_pem, inspect_live_certificate, letsencrypt_dir_from_env,
    parse_certificate_der, parse_certificate_pem, CertificateInfo, LiveCertificate,
    DEFAULT_LETSENCRYPT_DIR,
};

/// Isolated hosting paths and Linux identity computed for a single website.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteIsolationSpec {
    pub domain: String,
    pub site_slug: String,
    pub linux_user: String,
    pub site_root: String,
    pub document_root: String,
    pub logs_dir: String,
    pub php_version: Option<String>,
    pub fpm_socket: Option<String>,
}

impl SiteIsolationSpec {
    /// Computes validated, collision-free isolation paths for a website.
    pub fn new(
        domain: &str,
        site_slug: &str,
        php_version: Option<&str>,
    ) -> Result<Self, ProvisioningError> {
        validate_domain_name(domain)?;
        validate_site_slug(site_slug)?;
        if let Some(ver) = php_version {
            validate_php_version(ver)?;
        }

        let linux_user = format!("ru_{site_slug}");
        let site_root = format!("/var/www/red-union/{site_slug}");
        let document_root = format!("{site_root}/public_html");
        let logs_dir = format!("{site_root}/logs");
        let fpm_socket = php_version.map(|ver| format!("/run/php/php{ver}-fpm-{site_slug}.sock"));

        Ok(Self {
            domain: domain.to_string(),
            site_slug: site_slug.to_string(),
            linux_user,
            site_root,
            document_root,
            logs_dir,
            php_version: php_version.map(str::to_string),
            fpm_socket,
        })
    }
}

/// Configurable root paths (allowlisted production roots by default, overridable in tests).
#[derive(Debug, Clone)]
pub struct ProvisioningRoots {
    pub www_root: PathBuf,
    pub nginx_sites_dir: PathBuf,
    pub apache_sites_dir: PathBuf,
    pub php_etc_root: PathBuf,
}

impl Default for ProvisioningRoots {
    fn default() -> Self {
        Self {
            www_root: PathBuf::from("/var/www/red-union"),
            nginx_sites_dir: PathBuf::from("/etc/nginx/sites-enabled"),
            apache_sites_dir: PathBuf::from("/etc/apache2/sites-enabled"),
            php_etc_root: PathBuf::from("/etc/php"),
        }
    }
}

impl ProvisioningRoots {
    /// Loads production roots, overridable via `RED_UNION_WWW_ROOT`,
    /// `RED_UNION_NGINX_SITES_DIR`, `RED_UNION_APACHE_SITES_DIR`, and `RED_UNION_PHP_ETC_ROOT`.
    #[must_use]
    pub fn from_env() -> Self {
        let defaults = Self::default();
        let env_path = |key: &str, fallback: PathBuf| {
            std::env::var(key)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or(fallback)
        };
        Self {
            www_root: env_path("RED_UNION_WWW_ROOT", defaults.www_root),
            nginx_sites_dir: env_path("RED_UNION_NGINX_SITES_DIR", defaults.nginx_sites_dir),
            apache_sites_dir: env_path("RED_UNION_APACHE_SITES_DIR", defaults.apache_sites_dir),
            php_etc_root: env_path("RED_UNION_PHP_ETC_ROOT", defaults.php_etc_root),
        }
    }
}

/// Errors raised during website provisioning, SSL issuance, or removal.
#[derive(Debug, Error)]
pub enum ProvisioningError {
    #[error("validation error: {0}")]
    Validation(#[from] RegistryError),

    #[error("executor error: {0}")]
    Executor(#[from] ExecutorError),

    #[error("system adapter error: {0}")]
    System(#[from] SystemAdapterError),

    #[error("webserver error: {0}")]
    WebServer(#[from] WebServerError),

    #[error("php error: {0}")]
    Php(#[from] PhpError),

    #[error("provisioning command failed (exit {exit_code}): {stderr}")]
    CommandFailed { exit_code: i32, stderr: String },

    #[error("certificate error: {0}")]
    Certificate(String),
}

/// Renders a clean, isolated Nginx virtual host configuration for `spec`.
#[must_use]
pub fn render_nginx_vhost(spec: &SiteIsolationSpec) -> String {
    let php_block = match &spec.fpm_socket {
        Some(sock) => format!(
            "    location ~ \\.php$ {{\n        include snippets/fastcgi-php.conf;\n        fastcgi_pass unix:{sock};\n    }}\n"
        ),
        None => String::new(),
    };

    format!(
        "server {{\n    listen 80;\n    server_name {domain};\n    root {docroot};\n    index index.php index.html;\n\n    access_log {logs}/access.log;\n    error_log {logs}/error.log;\n\n    location / {{\n        try_files $uri $uri/ /index.php?$query_string;\n    }}\n\n{php_block}}}\n",
        domain = spec.domain,
        docroot = spec.document_root,
        logs = spec.logs_dir,
        php_block = php_block,
    )
}

/// Renders an isolated Apache VirtualHost configuration for `spec`.
#[must_use]
pub fn render_apache_vhost(spec: &SiteIsolationSpec) -> String {
    let php_block = match &spec.fpm_socket {
        Some(sock) => format!(
            "    <FilesMatch \\.php$>\n        SetHandler \"proxy:unix:{sock}|fcgi://localhost\"\n    </FilesMatch>\n"
        ),
        None => String::new(),
    };

    format!(
        "<VirtualHost *:80>\n    ServerName {domain}\n    DocumentRoot {docroot}\n\n    <Directory {docroot}>\n        AllowOverride All\n        Require all granted\n    </Directory>\n\n    ErrorLog {logs}/error.log\n    CustomLog {logs}/access.log combined\n{php_block}</VirtualHost>\n",
        domain = spec.domain,
        docroot = spec.document_root,
        logs = spec.logs_dir,
        php_block = php_block,
    )
}

/// Renders an isolated per-site PHP-FPM pool running under `spec.linux_user`.
#[must_use]
pub fn render_php_fpm_pool(spec: &SiteIsolationSpec) -> Option<String> {
    let socket = spec.fpm_socket.as_deref()?;
    Some(format!(
        "[{slug}]\nuser = {user}\ngroup = {user}\nlisten = {socket}\nlisten.owner = www-data\nlisten.group = www-data\nlisten.mode = 0660\npm = dynamic\npm.max_children = 5\npm.start_servers = 2\npm.min_spare_servers = 1\npm.max_spare_servers = 3\n",
        slug = spec.site_slug,
        user = spec.linux_user,
        socket = socket,
    ))
}

/// Provisions a website's Linux user, isolated directories, optional PHP-FPM pool,
/// and validated Nginx/Apache virtual host.
pub async fn provision_website(
    runner: &dyn CommandRunner,
    roots: &ProvisioningRoots,
    spec: &SiteIsolationSpec,
    webserver: WebServerEngine,
) -> Result<String, ProvisioningError> {
    // 1. Create isolated non-login Linux system user.
    let useradd = CommandSpec {
        binary: AllowedBinary::Useradd,
        args: vec![
            "--system".into(),
            "--home-dir".into(),
            spec.site_root.clone(),
            "--shell".into(),
            "/usr/sbin/nologin".into(),
            spec.linux_user.clone(),
        ],
        timeout: Duration::from_secs(15),
    };
    let ua_out = runner.run(&useradd).await?;
    // Exit code 9 means user already exists (idempotent).
    if ua_out.exit_code != 0 && ua_out.exit_code != 9 {
        return Err(ProvisioningError::CommandFailed {
            exit_code: ua_out.exit_code,
            stderr: ua_out.stderr,
        });
    }

    // 2. Create isolated document root and logs directory inside roots.www_root.
    let site_dir = roots.www_root.join(&spec.site_slug);
    let docroot_dir = site_dir.join("public_html");
    let logs_dir = site_dir.join("logs");
    std::fs::create_dir_all(&docroot_dir).map_err(SystemAdapterError::Io)?;
    std::fs::create_dir_all(&logs_dir).map_err(SystemAdapterError::Io)?;

    let chown = CommandSpec {
        binary: AllowedBinary::Chown,
        args: vec![
            "-R".into(),
            format!("{}:{}", spec.linux_user, spec.linux_user),
            site_dir.to_string_lossy().into_owned(),
        ],
        timeout: Duration::from_secs(15),
    };
    run_checked(runner, &chown).await?;

    let chmod = CommandSpec {
        binary: AllowedBinary::Chmod,
        args: vec!["0751".into(), site_dir.to_string_lossy().into_owned()],
        timeout: Duration::from_secs(15),
    };
    run_checked(runner, &chmod).await?;

    // 3. Optional isolated PHP-FPM pool with validation & transactional rollback.
    let mut created_pool_path: Option<PathBuf> = None;
    if let (Some(ver), Some(pool_cfg)) = (spec.php_version.as_deref(), render_php_fpm_pool(spec)) {
        let pool_dir = roots.php_etc_root.join(ver).join("fpm").join("pool.d");
        std::fs::create_dir_all(&pool_dir).map_err(SystemAdapterError::Io)?;
        let pool_path = pool_dir.join(format!("{}.conf", spec.site_slug));
        let backup = write_with_backup(
            &pool_path,
            &[roots.php_etc_root.as_path()],
            pool_cfg.as_bytes(),
        )?;

        if let Err(err) = manage_php_fpm_service(runner, ver, ServiceAction::Reload).await {
            if let Some(bak) = backup {
                let _ = restore_backup(&pool_path, &bak);
            } else {
                let _ = std::fs::remove_file(&pool_path);
            }
            let _ = std::fs::remove_dir_all(&site_dir);
            return Err(err.into());
        }
        created_pool_path = Some(pool_path);
    }

    // 4. Web server virtual host with config test & transactional multi-step rollback.
    let (vhost_path, allowed_root, vhost_body) = match webserver {
        WebServerEngine::Nginx => {
            std::fs::create_dir_all(&roots.nginx_sites_dir).map_err(SystemAdapterError::Io)?;
            (
                roots.nginx_sites_dir.join(format!("{}.conf", spec.domain)),
                roots.nginx_sites_dir.as_path(),
                render_nginx_vhost(spec),
            )
        }
        WebServerEngine::Apache => {
            std::fs::create_dir_all(&roots.apache_sites_dir).map_err(SystemAdapterError::Io)?;
            (
                roots.apache_sites_dir.join(format!("{}.conf", spec.domain)),
                roots.apache_sites_dir.as_path(),
                render_apache_vhost(spec),
            )
        }
    };

    if let Err(err) = apply_config_safely(
        runner,
        webserver,
        &vhost_path,
        &[allowed_root],
        vhost_body.as_bytes(),
    )
    .await
    {
        if let Some(pool_path) = created_pool_path {
            let _ = std::fs::remove_file(pool_path);
        }
        let _ = std::fs::remove_dir_all(&site_dir);
        return Err(err.into());
    }

    Ok(format!(
        "Provisioned '{}' (user={}, docroot={})",
        spec.domain, spec.linux_user, spec.document_root
    ))
}

/// Removes website vhost and isolated PHP-FPM pool config cleanly and reloads services.
pub async fn remove_website_configs(
    runner: &dyn CommandRunner,
    roots: &ProvisioningRoots,
    spec: &SiteIsolationSpec,
    webserver: WebServerEngine,
) -> Result<String, ProvisioningError> {
    let vhost_path = match webserver {
        WebServerEngine::Nginx => roots.nginx_sites_dir.join(format!("{}.conf", spec.domain)),
        WebServerEngine::Apache => roots.apache_sites_dir.join(format!("{}.conf", spec.domain)),
    };
    if vhost_path.exists() {
        std::fs::remove_file(&vhost_path).map_err(SystemAdapterError::Io)?;
        manage_service(runner, webserver, ServiceAction::Reload).await?;
    }

    if let Some(ver) = spec.php_version.as_deref() {
        let pool_path = roots
            .php_etc_root
            .join(ver)
            .join("fpm")
            .join("pool.d")
            .join(format!("{}.conf", spec.site_slug));
        if pool_path.exists() {
            std::fs::remove_file(&pool_path).map_err(SystemAdapterError::Io)?;
            manage_php_fpm_service(runner, ver, ServiceAction::Reload).await?;
        }
    }

    Ok(format!(
        "Removed virtual host and pool configs for '{}'",
        spec.domain
    ))
}

fn certbot_plugin_arg(webserver: WebServerEngine) -> &'static str {
    match webserver {
        WebServerEngine::Nginx => "--nginx",
        WebServerEngine::Apache => "--apache",
    }
}

/// Builds `certbot certonly` arguments. Uses the authenticator plugin only
/// (`certonly` never installs or edits virtual hosts; Red Union renders its own).
fn certbot_certonly_args(
    domain: &str,
    domains: &[String],
    email: Option<&str>,
    webserver: WebServerEngine,
    renewal: bool,
) -> Vec<String> {
    let mut args = vec![
        "certonly".to_string(),
        certbot_plugin_arg(webserver).to_string(),
        "--cert-name".to_string(),
        domain.to_string(),
    ];
    for san in domains {
        args.push("-d".to_string());
        args.push(san.clone());
    }
    args.push("--non-interactive".to_string());
    args.push("--agree-tos".to_string());
    if let Some(email) = email {
        args.push("--email".to_string());
        args.push(email.to_string());
    }
    if renewal {
        args.push("--expand".to_string());
        args.push("--force-renewal".to_string());
    } else {
        args.push("--keep-until-expiring".to_string());
        args.push("--expand".to_string());
    }
    args
}

/// Issues (or expands) a multi-domain Let's Encrypt certificate with `certbot certonly`
/// under lineage name `domain` (`/etc/letsencrypt/live/<domain>/`), without shell
/// interpolation or Certbot-managed virtual host edits.
pub async fn issue_ssl_certificate(
    runner: &dyn CommandRunner,
    domain: &str,
    domains: &[String],
    email: &str,
    webserver: WebServerEngine,
) -> Result<CommandOutput, ProvisioningError> {
    validate_domain_name(domain)?;
    validate_email(email)?;
    validate_cert_domains(domain, domains)?;

    let spec = CommandSpec {
        binary: AllowedBinary::Certbot,
        args: certbot_certonly_args(domain, domains, Some(email), webserver, false),
        timeout: Duration::from_secs(300),
    };
    run_checked(runner, &spec).await
}

/// Renews the Let's Encrypt certificate lineage `domain`, keeping the current SAN set
/// (with `--expand`) and forcing renewal for an explicit renew request.
pub async fn renew_ssl_certificate(
    runner: &dyn CommandRunner,
    domain: &str,
    domains: &[String],
    email: Option<&str>,
    webserver: WebServerEngine,
) -> Result<CommandOutput, ProvisioningError> {
    validate_domain_name(domain)?;
    validate_cert_domains(domain, domains)?;
    if let Some(email) = email {
        validate_email(email)?;
    }

    let spec = CommandSpec {
        binary: AllowedBinary::Certbot,
        args: certbot_certonly_args(domain, domains, email, webserver, true),
        timeout: Duration::from_secs(300),
    };
    run_checked(runner, &spec).await
}

/// Runs a basic website health check (verifying local HTTP response via curl).
pub async fn health_check_website(
    runner: &dyn CommandRunner,
    domain: &str,
) -> Result<CommandOutput, ProvisioningError> {
    validate_domain_name(domain)?;
    let spec = CommandSpec {
        binary: AllowedBinary::Curl,
        args: vec![
            "-sS".into(),
            "-o".into(),
            "/dev/null".into(),
            "-w".into(),
            "%{http_code}".into(),
            "--max-time".into(),
            "5".into(),
            "-H".into(),
            format!("Host: {domain}"),
            "http://127.0.0.1/".into(),
        ],
        timeout: Duration::from_secs(10),
    };
    run_checked(runner, &spec).await
}

/// Creates a compressed tar.gz backup of `/var/www/red-union/<site_slug>` inside `backups_root`.
pub async fn create_site_backup(
    runner: &dyn CommandRunner,
    www_root: &Path,
    backups_root: &Path,
    site_slug: &str,
    retention_days: u16,
) -> Result<String, ProvisioningError> {
    validate_site_slug(site_slug)?;
    std::fs::create_dir_all(backups_root).map_err(SystemAdapterError::Io)?;
    let archive_name = format!("{site_slug}-backup.tar.gz");
    let archive_path = backups_root.join(&archive_name);

    let spec = CommandSpec {
        binary: AllowedBinary::Tar,
        args: vec![
            "-czf".into(),
            archive_path.to_string_lossy().into_owned(),
            "-C".into(),
            www_root.to_string_lossy().into_owned(),
            site_slug.to_string(),
        ],
        timeout: Duration::from_secs(300),
    };
    run_checked(runner, &spec).await?;
    Ok(format!(
        "Created backup '{archive_name}' (retention: {retention_days}d)"
    ))
}

/// Restores a site backup archive from `backups_root` into `www_root`.
pub async fn restore_site_backup(
    runner: &dyn CommandRunner,
    www_root: &Path,
    backups_root: &Path,
    site_slug: &str,
    archive_name: &str,
) -> Result<String, ProvisioningError> {
    validate_site_slug(site_slug)?;
    validate_slug(archive_name, "archive_name")?;
    let archive_path = backups_root.join(format!("{archive_name}.tar.gz"));

    let spec = CommandSpec {
        binary: AllowedBinary::Tar,
        args: vec![
            "-xzf".into(),
            archive_path.to_string_lossy().into_owned(),
            "-C".into(),
            www_root.to_string_lossy().into_owned(),
        ],
        timeout: Duration::from_secs(300),
    };
    run_checked(runner, &spec).await?;
    Ok(format!(
        "Restored backup '{archive_name}' for '{site_slug}'"
    ))
}

/// Writes an allowlisted, non-arbitrary cron job file under `cron_dir`.
pub fn upsert_cron_job(
    cron_dir: &Path,
    job_slug: &str,
    schedule: &str,
    site_slug: &str,
    command_kind: &str,
) -> Result<String, ProvisioningError> {
    validate_site_slug(job_slug)?;
    validate_site_slug(site_slug)?;
    validate_cron_schedule(schedule)?;

    let command = match command_kind {
        "wp_cron" => format!(
            "/usr/bin/php /var/www/red-union/{site_slug}/public_html/wp-cron.php >/dev/null 2>&1"
        ),
        "artisan_schedule" => format!(
            "/usr/bin/php /var/www/red-union/{site_slug}/public_html/artisan schedule:run >/dev/null 2>&1"
        ),
        "backup_site" => format!(
            "/usr/bin/tar -czf /var/backups/red-union/{site_slug}-auto.tar.gz -C /var/www/red-union {site_slug}"
        ),
        other => {
            return Err(ProvisioningError::Validation(
                RegistryError::InvalidParameters(format!("unsupported command_kind '{other}'")),
            ))
        }
    };

    std::fs::create_dir_all(cron_dir).map_err(SystemAdapterError::Io)?;
    let cron_path = cron_dir.join(format!("red-union-{job_slug}"));
    let content = format!("# Managed by Red Union\n{schedule} ru_{site_slug} {command}\n");
    write_with_backup(&cron_path, &[cron_dir], content.as_bytes())?;
    Ok(format!("Scheduled cron job 'red-union-{job_slug}'"))
}

/// Removes a Red Union managed cron job file from `cron_dir`.
pub fn remove_cron_job(cron_dir: &Path, job_slug: &str) -> Result<String, ProvisioningError> {
    validate_site_slug(job_slug)?;
    let cron_path = cron_dir.join(format!("red-union-{job_slug}"));
    if cron_path.exists() {
        std::fs::remove_file(&cron_path).map_err(SystemAdapterError::Io)?;
    }
    Ok(format!("Removed cron job 'red-union-{job_slug}'"))
}

/// Deploys an HTTPS Git repository into `/var/www/red-union/<site_slug>/public_html`
/// and optionally runs `composer install --no-dev`.
pub async fn deploy_git_repository(
    runner: &dyn CommandRunner,
    www_root: &Path,
    site_slug: &str,
    repo_url: &str,
    branch: &str,
    run_composer: bool,
) -> Result<String, ProvisioningError> {
    validate_site_slug(site_slug)?;
    validate_slug(branch, "branch")?;
    if !repo_url.starts_with("https://") {
        return Err(ProvisioningError::Validation(
            RegistryError::InvalidParameters("repo_url must use HTTPS".into()),
        ));
    }

    let docroot = www_root.join(site_slug).join("public_html");
    let spec = if docroot.join(".git").exists() {
        CommandSpec {
            binary: AllowedBinary::Git,
            args: vec![
                "-C".into(),
                docroot.to_string_lossy().into_owned(),
                "pull".into(),
                "origin".into(),
                branch.to_string(),
            ],
            timeout: Duration::from_secs(180),
        }
    } else {
        CommandSpec {
            binary: AllowedBinary::Git,
            args: vec![
                "clone".into(),
                "--depth".into(),
                "1".into(),
                "--branch".into(),
                branch.to_string(),
                repo_url.to_string(),
                docroot.to_string_lossy().into_owned(),
            ],
            timeout: Duration::from_secs(180),
        }
    };
    run_checked(runner, &spec).await?;

    if run_composer {
        let comp = CommandSpec {
            binary: AllowedBinary::Composer,
            args: vec![
                "install".into(),
                "--no-dev".into(),
                "--no-interaction".into(),
                "--working-dir".into(),
                docroot.to_string_lossy().into_owned(),
            ],
            timeout: Duration::from_secs(180),
        };
        run_checked(runner, &comp).await?;
    }

    Ok(format!("Deployed '{repo_url}' ({branch}) to '{site_slug}'"))
}

/// Applies kernel-enforced disk quota (`setquota`) for `ru_<site_slug>`.
pub async fn apply_site_quota(
    runner: &dyn CommandRunner,
    site_slug: &str,
    disk_mb: u32,
) -> Result<String, ProvisioningError> {
    validate_site_slug(site_slug)?;
    let blocks_kb = u64::from(disk_mb) * 1024;
    let spec = CommandSpec {
        binary: AllowedBinary::Setquota,
        args: vec![
            "-u".into(),
            format!("ru_{site_slug}"),
            blocks_kb.to_string(),
            blocks_kb.to_string(),
            "0".into(),
            "0".into(),
            "/".into(),
        ],
        timeout: Duration::from_secs(15),
    };
    run_checked(runner, &spec).await?;
    Ok(format!(
        "Applied {disk_mb} MB disk quota for 'ru_{site_slug}'"
    ))
}

/// Syncs site backups off-site using `rclone copy` to a configured remote.
pub async fn sync_backup_offsite(
    runner: &dyn CommandRunner,
    backups_root: &Path,
    site_slug: &str,
    remote_name: &str,
) -> Result<String, ProvisioningError> {
    validate_site_slug(site_slug)?;
    validate_slug(remote_name, "remote_name")?;
    let archive = backups_root.join(format!("{site_slug}-backup.tar.gz"));
    let spec = CommandSpec {
        binary: AllowedBinary::Rclone,
        args: vec![
            "copy".into(),
            archive.to_string_lossy().into_owned(),
            format!("{remote_name}:red-union-backups/{site_slug}"),
        ],
        timeout: Duration::from_secs(300),
    };
    run_checked(runner, &spec).await?;
    Ok(format!(
        "Synced backup for '{site_slug}' to off-site remote '{remote_name}'"
    ))
}

/// Enables or disables SFTP access for `ru_<site_slug>` via `usermod`.
pub async fn configure_sftp_user(
    runner: &dyn CommandRunner,
    site_slug: &str,
    enabled: bool,
) -> Result<String, ProvisioningError> {
    validate_site_slug(site_slug)?;
    let shell = if enabled {
        "/usr/lib/openssh/sftp-server"
    } else {
        "/usr/sbin/nologin"
    };
    let spec = CommandSpec {
        binary: AllowedBinary::Usermod,
        args: vec!["--shell".into(), shell.into(), format!("ru_{site_slug}")],
        timeout: Duration::from_secs(15),
    };
    run_checked(runner, &spec).await?;
    Ok(format!(
        "SFTP {} for 'ru_{site_slug}'",
        if enabled { "enabled" } else { "disabled" }
    ))
}

async fn run_checked(
    runner: &dyn CommandRunner,
    spec: &CommandSpec,
) -> Result<CommandOutput, ProvisioningError> {
    let out = runner.run(spec).await?;
    if out.exit_code != 0 {
        return Err(ProvisioningError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

async fn find_nginx_vhost_for_slug(
    nginx_sites_dir: &Path,
    site_slug: &str,
) -> Result<(PathBuf, String), ProvisioningError> {
    let root_marker = format!("root /var/www/red-union/{site_slug}/public_html;");
    let entries =
        std::fs::read_dir(nginx_sites_dir).map_err(|e| ProvisioningError::CommandFailed {
            exit_code: -1,
            stderr: e.to_string(),
        })?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("conf") {
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&path) {
            if content.contains(&root_marker) {
                return Ok((path, content));
            }
        }
    }
    Err(ProvisioningError::CommandFailed {
        exit_code: -1,
        stderr: format!("nginx vhost not found for site '{site_slug}'"),
    })
}

async fn validate_and_reload_nginx(runner: &dyn CommandRunner) -> Result<(), ProvisioningError> {
    let test_spec = CommandSpec {
        binary: AllowedBinary::Nginx,
        args: vec!["-t".into()],
        timeout: Duration::from_secs(15),
    };
    let test_out = runner.run(&test_spec).await?;
    if test_out.exit_code != 0 {
        return Err(ProvisioningError::CommandFailed {
            exit_code: test_out.exit_code,
            stderr: test_out.stderr,
        });
    }
    let reload_spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec!["reload".into(), "nginx".into()],
        timeout: Duration::from_secs(20),
    };
    let reload_out = runner.run(&reload_spec).await?;
    if reload_out.exit_code != 0 {
        return Err(ProvisioningError::CommandFailed {
            exit_code: reload_out.exit_code,
            stderr: reload_out.stderr,
        });
    }
    Ok(())
}

static ALIAS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn normalize_domain_name(domain: &str) -> String {
    domain.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn check_domain_ownership_conflict(
    nginx_sites_dir: &Path,
    normalized_alias: &str,
) -> Result<(), ProvisioningError> {
    let entries =
        std::fs::read_dir(nginx_sites_dir).map_err(|e| ProvisioningError::CommandFailed {
            exit_code: -1,
            stderr: e.to_string(),
        })?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("conf") {
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("server_name ") && trimmed.ends_with(';') {
                    let inner = trimmed
                        .trim_start_matches("server_name ")
                        .trim_end_matches(';');
                    for name in inner.split_whitespace() {
                        if normalize_domain_name(name) == normalized_alias {
                            return Err(ProvisioningError::CommandFailed {
                                exit_code: -1,
                                stderr: format!(
                                    "domain '{normalized_alias}' is already owned by another website or already configured"
                                ),
                            });
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Adds a domain alias to an existing Nginx site vhost, validates with `nginx -t`, and reloads Nginx.
pub async fn add_website_alias(
    runner: &dyn CommandRunner,
    nginx_sites_dir: &Path,
    site_slug: &str,
    alias_domain: &str,
) -> Result<String, ProvisioningError> {
    let normalized_alias = normalize_domain_name(alias_domain);
    let (vhost_path, prev_content) = find_nginx_vhost_for_slug(nginx_sites_dir, site_slug).await?;
    {
        let _guard = ALIAS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        check_domain_ownership_conflict(nginx_sites_dir, &normalized_alias)?;
        let mut updated = String::with_capacity(prev_content.len() + alias_domain.len() + 2);
        let mut changed = false;

        for line in prev_content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("server_name ") && trimmed.ends_with(';') {
                let inner = trimmed
                    .trim_start_matches("server_name ")
                    .trim_end_matches(';');
                let mut names: Vec<&str> = inner.split_whitespace().collect();
                if !names.contains(&alias_domain) {
                    names.push(alias_domain);
                    changed = true;
                }
                updated.push_str("    server_name ");
                updated.push_str(&names.join(" "));
                updated.push_str(";\n");
            } else {
                updated.push_str(line);
                updated.push('\n');
            }
        }

        if !changed {
            return Ok(format!(
                "alias '{alias_domain}' already present in {}",
                vhost_path.display()
            ));
        }

        let tmp_path = vhost_path.with_extension("conf.ru-tmp");
        std::fs::write(&tmp_path, &updated).map_err(|e| ProvisioningError::CommandFailed {
            exit_code: -1,
            stderr: e.to_string(),
        })?;
        std::fs::rename(&tmp_path, &vhost_path).map_err(|e| ProvisioningError::CommandFailed {
            exit_code: -1,
            stderr: e.to_string(),
        })?;
    }

    if let Err(err) = validate_and_reload_nginx(runner).await {
        let _ = std::fs::write(&vhost_path, &prev_content);
        return Err(err);
    }

    Ok(format!(
        "added alias '{alias_domain}' to {} and reloaded nginx",
        vhost_path.display()
    ))
}

/// Removes a domain alias from an existing Nginx site vhost, validates with `nginx -t`, and reloads Nginx.
pub async fn remove_website_alias(
    runner: &dyn CommandRunner,
    nginx_sites_dir: &Path,
    site_slug: &str,
    alias_domain: &str,
) -> Result<String, ProvisioningError> {
    let (vhost_path, prev_content) = find_nginx_vhost_for_slug(nginx_sites_dir, site_slug).await?;
    let mut updated = String::with_capacity(prev_content.len());
    let mut changed = false;

    for line in prev_content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("server_name ") && trimmed.ends_with(';') {
            let inner = trimmed
                .trim_start_matches("server_name ")
                .trim_end_matches(';');
            let names: Vec<&str> = inner
                .split_whitespace()
                .filter(|n| *n != alias_domain)
                .collect();
            if names.len() != inner.split_whitespace().count() {
                changed = true;
            }
            updated.push_str("    server_name ");
            updated.push_str(&names.join(" "));
            updated.push_str(";\n");
        } else {
            updated.push_str(line);
            updated.push('\n');
        }
    }

    if !changed {
        return Ok(format!(
            "alias '{alias_domain}' not present in {}",
            vhost_path.display()
        ));
    }

    let tmp_path = vhost_path.with_extension("conf.ru-tmp");
    std::fs::write(&tmp_path, &updated).map_err(|e| ProvisioningError::CommandFailed {
        exit_code: -1,
        stderr: e.to_string(),
    })?;
    std::fs::rename(&tmp_path, &vhost_path).map_err(|e| ProvisioningError::CommandFailed {
        exit_code: -1,
        stderr: e.to_string(),
    })?;

    if let Err(err) = validate_and_reload_nginx(runner).await {
        let _ = std::fs::write(&vhost_path, &prev_content);
        return Err(err);
    }

    Ok(format!(
        "removed alias '{alias_domain}' from {} and reloaded nginx",
        vhost_path.display()
    ))
}

/// Suspends a website by moving its Nginx vhost out of `sites-enabled` into `/opt/red-union/vhost/nginx/`, validating, and reloading Nginx.
pub async fn suspend_website_vhost(
    runner: &dyn CommandRunner,
    nginx_sites_dir: &Path,
    site_slug: &str,
) -> Result<String, ProvisioningError> {
    if let Ok((vhost_path, _)) = find_nginx_vhost_for_slug(nginx_sites_dir, site_slug).await {
        let suspended_dir = Path::new("/opt/red-union/vhost/nginx");
        let _ = std::fs::create_dir_all(suspended_dir);
        let file_name = vhost_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("site.conf");
        let suspended_path = suspended_dir.join(format!("{file_name}.suspended"));
        std::fs::rename(&vhost_path, &suspended_path).map_err(|e| {
            ProvisioningError::CommandFailed {
                exit_code: -1,
                stderr: e.to_string(),
            }
        })?;
        if let Err(err) = validate_and_reload_nginx(runner).await {
            let _ = std::fs::rename(&suspended_path, &vhost_path);
            return Err(err);
        }
        return Ok(format!("suspended vhost {}", vhost_path.display()));
    }
    Ok(format!("website '{site_slug}' already suspended"))
}

/// Unsuspends a website by restoring its Nginx vhost from `/opt/red-union/vhost/nginx/` to `sites-enabled`, validating, and reloading Nginx.
pub async fn unsuspend_website_vhost(
    runner: &dyn CommandRunner,
    nginx_sites_dir: &Path,
    site_slug: &str,
) -> Result<String, ProvisioningError> {
    let root_marker = format!("root /var/www/red-union/{site_slug}/public_html;");
    let suspended_dir = Path::new("/opt/red-union/vhost/nginx");
    if let Ok(entries) = std::fs::read_dir(suspended_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.to_string_lossy().ends_with(".conf.suspended") {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    if content.contains(&root_marker) {
                        let file_name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("site.conf.suspended")
                            .trim_end_matches(".suspended");
                        let active_path = nginx_sites_dir.join(file_name);
                        std::fs::rename(&path, &active_path).map_err(|e| {
                            ProvisioningError::CommandFailed {
                                exit_code: -1,
                                stderr: e.to_string(),
                            }
                        })?;
                        if let Err(err) = validate_and_reload_nginx(runner).await {
                            let _ = std::fs::rename(&active_path, &path);
                            return Err(err);
                        }
                        return Ok(format!("unsuspended vhost {}", active_path.display()));
                    }
                }
            }
        }
    }
    Ok(format!("website '{site_slug}' already active"))
}

#[cfg(test)]
mod tests {
    use super::{
        issue_ssl_certificate, render_nginx_vhost, render_php_fpm_pool, renew_ssl_certificate,
        SiteIsolationSpec,
    };
    use red_union_operation_executor::{
        AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
    };
    use red_union_operation_registry::WebServerEngine;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Mutex;

    #[derive(Default)]
    struct SslRecordingRunner {
        calls: Mutex<Vec<(AllowedBinary, Vec<String>)>>,
    }

    impl SslRecordingRunner {
        fn calls(&self) -> Vec<(AllowedBinary, Vec<String>)> {
            self.calls.lock().expect("lock").clone()
        }
    }

    impl CommandRunner for SslRecordingRunner {
        fn run<'a>(
            &'a self,
            spec: &'a CommandSpec,
        ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>>
        {
            Box::pin(async move {
                self.calls
                    .lock()
                    .expect("lock")
                    .push((spec.binary, spec.args.clone()));
                Ok(CommandOutput {
                    exit_code: 0,
                    stdout: "Successfully received certificate.".into(),
                    stderr: String::new(),
                })
            })
        }
    }

    #[tokio::test]
    async fn issue_ssl_uses_certonly_with_cert_name_and_san_domains() {
        let runner = SslRecordingRunner::default();
        let domains = vec![
            "shop.example.com".to_string(),
            "www.shop.example.com".to_string(),
        ];
        issue_ssl_certificate(
            &runner,
            "shop.example.com",
            &domains,
            "ops@example.com",
            WebServerEngine::Nginx,
        )
        .await
        .expect("issue ssl");

        let calls = runner.calls();
        assert_eq!(calls.len(), 1);
        let (binary, args) = &calls[0];
        assert_eq!(*binary, AllowedBinary::Certbot);
        assert_eq!(
            args,
            &vec![
                "certonly".to_string(),
                "--nginx".to_string(),
                "--cert-name".to_string(),
                "shop.example.com".to_string(),
                "-d".to_string(),
                "shop.example.com".to_string(),
                "-d".to_string(),
                "www.shop.example.com".to_string(),
                "--non-interactive".to_string(),
                "--agree-tos".to_string(),
                "--email".to_string(),
                "ops@example.com".to_string(),
                "--keep-until-expiring".to_string(),
                "--expand".to_string(),
            ]
        );
        assert!(!args.iter().any(|a| a == "--redirect" || a == "--install"));

        // Wildcard SANs and invalid emails are rejected before any command runs.
        let bad_runner = SslRecordingRunner::default();
        assert!(issue_ssl_certificate(
            &bad_runner,
            "shop.example.com",
            &[
                "shop.example.com".to_string(),
                "*.shop.example.com".to_string()
            ],
            "ops@example.com",
            WebServerEngine::Nginx,
        )
        .await
        .is_err());
        assert!(issue_ssl_certificate(
            &bad_runner,
            "shop.example.com",
            &["shop.example.com".to_string()],
            "bad;email@example.com",
            WebServerEngine::Apache,
        )
        .await
        .is_err());
        assert!(bad_runner.calls().is_empty());
    }

    #[tokio::test]
    async fn renew_ssl_keeps_san_domains_with_expand_and_force_renewal() {
        let runner = SslRecordingRunner::default();
        let domains = vec![
            "shop.example.com".to_string(),
            "www.shop.example.com".to_string(),
        ];
        renew_ssl_certificate(
            &runner,
            "shop.example.com",
            &domains,
            Some("ops@example.com"),
            WebServerEngine::Apache,
        )
        .await
        .expect("renew ssl");

        let calls = runner.calls();
        let (binary, args) = &calls[0];
        assert_eq!(*binary, AllowedBinary::Certbot);
        assert!(args.starts_with(&[
            "certonly".to_string(),
            "--apache".to_string(),
            "--cert-name".to_string(),
            "shop.example.com".to_string(),
        ]));
        assert_eq!(args.iter().filter(|a| *a == "-d").count(), 2);
        assert!(args.contains(&"--expand".to_string()));
        assert!(args.contains(&"--force-renewal".to_string()));
        assert!(args.contains(&"--email".to_string()));

        // Email is optional on renewal (existing Certbot account is reused).
        let runner = SslRecordingRunner::default();
        renew_ssl_certificate(
            &runner,
            "shop.example.com",
            &["shop.example.com".to_string()],
            None,
            WebServerEngine::Nginx,
        )
        .await
        .expect("renew without email");
        let calls = runner.calls();
        assert!(!calls[0].1.contains(&"--email".to_string()));
    }

    #[test]
    fn site_isolation_generates_distinct_user_docroot_and_fpm_socket() {
        let s1 = SiteIsolationSpec::new("alpha.example.com", "alpha_site", Some("8.3"))
            .expect("valid site");
        let s2 = SiteIsolationSpec::new("beta.example.com", "beta_site", Some("8.2"))
            .expect("valid site");

        assert_eq!(s1.linux_user, "ru_alpha_site");
        assert_ne!(s1.linux_user, s2.linux_user);
        assert_ne!(s1.document_root, s2.document_root);
        assert_ne!(s1.fpm_socket, s2.fpm_socket);

        let vhost = render_nginx_vhost(&s1);
        assert!(vhost.contains("server_name alpha.example.com;"));
        assert!(vhost.contains("php8.3-fpm-alpha_site.sock"));

        let pool = render_php_fpm_pool(&s1).expect("pool");
        assert!(pool.contains("user = ru_alpha_site"));
    }

    #[test]
    fn domain_ownership_enforces_uniqueness_normalization_and_release() {
        use super::{check_domain_ownership_conflict, normalize_domain_name};

        let dir = std::env::temp_dir().join(format!("ru-own-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        std::fs::write(
            dir.join("a.conf"),
            "server {\n    server_name alpha.example.test alpha-alias.example.test;\n    root /var/www/red-union/alpha_site/public_html;\n}\n",
        )
        .expect("write a.conf");
        std::fs::write(
            dir.join("b.conf"),
            "server {\n    server_name beta.example.test;\n    root /var/www/red-union/beta_site/public_html;\n}\n",
        )
        .expect("write b.conf");

        // 1. Unowned domain is allowed
        assert!(check_domain_ownership_conflict(
            &dir,
            &normalize_domain_name("fresh.example.test")
        )
        .is_ok());

        // 2. Main domain of another site is rejected
        assert!(check_domain_ownership_conflict(
            &dir,
            &normalize_domain_name("alpha.example.test")
        )
        .is_err());

        // 3. Alias of another site is rejected
        assert!(check_domain_ownership_conflict(
            &dir,
            &normalize_domain_name("alpha-alias.example.test")
        )
        .is_err());

        // 4. Case-insensitive and trailing-dot normalization are rejected
        assert!(check_domain_ownership_conflict(
            &dir,
            &normalize_domain_name("ALPHA.EXAMPLE.TEST.")
        )
        .is_err());
        assert!(check_domain_ownership_conflict(
            &dir,
            &normalize_domain_name("Alpha-Alias.Example.Test.")
        )
        .is_err());

        // 5. Removing alias from a.conf frees the domain
        std::fs::write(
            dir.join("a.conf"),
            "server {\n    server_name alpha.example.test;\n    root /var/www/red-union/alpha_site/public_html;\n}\n",
        )
        .expect("update a.conf");
        assert!(check_domain_ownership_conflict(
            &dir,
            &normalize_domain_name("alpha-alias.example.test")
        )
        .is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
