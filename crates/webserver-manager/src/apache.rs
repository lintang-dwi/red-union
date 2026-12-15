use std::path::Path;
use std::time::Duration;

use red_union_operation_executor::{AllowedBinary, CommandOutput, CommandRunner, CommandSpec};
use red_union_operation_registry::{ServiceAction, WebServerEngine};
use red_union_system_adapter::SystemAdapterError;

use crate::error::WebServerError;
use crate::shared::{
    apply_config_safely, manage_service, test_config, verify_php_fpm_listener,
    ServerBlockOwnership, RED_UNION_MANAGED_MARKER,
};

/// Validated input for creating or updating a Red Union-managed Apache Virtual Host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApacheVhostConfig {
    pub name: String,
    pub server_name: String,
    pub listen_port: u16,
    pub document_root: String,
    pub php_fpm_socket: Option<String>,
}

/// Discovered Apache Virtual Host metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredApacheVhost {
    pub name: String,
    pub source_file: String,
    pub server_name: Option<String>,
    pub listen_port: Option<u16>,
    pub document_root: Option<String>,
    pub php_fpm_socket: Option<String>,
    pub ssl_enabled: bool,
    pub enabled: bool,
    pub ownership: ServerBlockOwnership,
}

/// Read-only Apache2 runtime discovery snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApacheRuntimeStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub service_unit: &'static str,
    pub service_state: String,
    pub enabled_modules: Vec<String>,
    pub main_config_path: &'static str,
    pub sites_available_dir: &'static str,
    pub sites_enabled_dir: &'static str,
    pub error_log_path: &'static str,
}

/// Validates an Apache Virtual Host configuration.
pub fn validate_apache_vhost_config(cfg: &ApacheVhostConfig) -> Result<(), WebServerError> {
    if cfg.name.is_empty()
        || cfg.name.len() > 64
        || !cfg
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        || cfg.name.contains("..")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    if cfg.server_name.is_empty()
        || cfg.server_name.contains('\0')
        || cfg.server_name.contains('\n')
        || cfg.server_name.contains(' ')
    {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid ServerName".into(),
        ));
    }
    if cfg.listen_port == 0 {
        return Err(WebServerError::ConfigValidationFailed(
            "listen_port must be 1..=65535".into(),
        ));
    }
    if cfg.document_root.contains("..")
        || cfg.document_root.contains('\0')
        || !cfg.document_root.starts_with("/var/www/")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "document_root must be inside /var/www/".into(),
        ));
    }
    if let Some(sock) = &cfg.php_fpm_socket {
        verify_php_fpm_listener(sock)?;
    }
    Ok(())
}

/// Renders a Red Union-managed Apache Virtual Host configuration with ownership marker.
pub fn render_apache_vhost_conf(cfg: &ApacheVhostConfig) -> Result<String, WebServerError> {
    validate_apache_vhost_config(cfg)?;
    let php_handler = match &cfg.php_fpm_socket {
        Some(sock) => format!(
            "\n    <FilesMatch \\.php$>\n        SetHandler \"proxy:unix:{sock}|fcgi://localhost/\"\n    </FilesMatch>\n"
        ),
        None => String::new(),
    };
    Ok(format!(
        "{RED_UNION_MANAGED_MARKER}\n<VirtualHost *:{port}>\n    ServerName {domain}\n    DocumentRoot {root}\n    <Directory {root}>\n        AllowOverride All\n        Require all granted\n    </Directory>{php_handler}</VirtualHost>\n",
        port = cfg.listen_port,
        domain = cfg.server_name,
        root = cfg.document_root,
    ))
}

/// Creates or updates a Red Union-managed Apache Virtual Host; refuses to overwrite external configs.
pub async fn upsert_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    cfg: &ApacheVhostConfig,
) -> Result<CommandOutput, WebServerError> {
    let rendered = render_apache_vhost_conf(cfg)?;
    std::fs::create_dir_all(sites_available).map_err(SystemAdapterError::Io)?;
    let target_path = sites_available.join(format!("{}.conf", cfg.name));
    if target_path.exists() {
        let existing = std::fs::read_to_string(&target_path).map_err(SystemAdapterError::Io)?;
        if !existing
            .lines()
            .take(5)
            .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
        {
            return Err(WebServerError::ConfigValidationFailed(
                "refusing to overwrite external or unknown Apache configuration".into(),
            ));
        }
    }
    apply_config_safely(
        runner,
        WebServerEngine::Apache,
        &target_path,
        &[sites_available],
        rendered.as_bytes(),
    )
    .await
}

/// Deletes a Red Union-managed Apache Virtual Host without touching DocumentRoot.
pub async fn delete_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "vhost '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if !existing
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to delete external or unknown Apache configuration".into(),
        ));
    }
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if enabled_path.exists() {
        std::fs::remove_file(&enabled_path).map_err(SystemAdapterError::Io)?;
    }
    std::fs::remove_file(&avail_path).map_err(SystemAdapterError::Io)?;
    manage_service(runner, WebServerEngine::Apache, ServiceAction::Reload).await
}

/// Enables a Red Union-managed Apache Virtual Host by creating its `sites-enabled` link,
/// validating with `apache2ctl configtest`, and reloading `apache2` (rolling back on failure).
pub async fn enable_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "vhost '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if !existing
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to enable external or unknown Apache configuration".into(),
        ));
    }
    std::fs::create_dir_all(sites_enabled).map_err(SystemAdapterError::Io)?;
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if enabled_path.exists() {
        return test_config(runner, WebServerEngine::Apache).await;
    }

    #[cfg(unix)]
    std::os::unix::fs::symlink(&avail_path, &enabled_path).map_err(SystemAdapterError::Io)?;
    #[cfg(not(unix))]
    std::fs::copy(&avail_path, &enabled_path).map_err(SystemAdapterError::Io)?;

    if let Err(err) = test_config(runner, WebServerEngine::Apache).await {
        let _ = std::fs::remove_file(&enabled_path);
        return Err(err);
    }
    if let Err(err) = manage_service(runner, WebServerEngine::Apache, ServiceAction::Reload).await {
        let _ = std::fs::remove_file(&enabled_path);
        return Err(err);
    }
    Ok(CommandOutput {
        exit_code: 0,
        stdout: format!("Enabled Apache vhost '{name}'"),
        stderr: String::new(),
    })
}

/// Disables a Red Union-managed Apache Virtual Host by removing its `sites-enabled` link
/// without touching the source configuration, then validating and reloading `apache2`.
pub async fn disable_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "vhost '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if !existing
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to disable external or unknown Apache configuration".into(),
        ));
    }
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if !enabled_path.exists() {
        return Ok(CommandOutput {
            exit_code: 0,
            stdout: format!("Apache vhost '{name}' already disabled"),
            stderr: String::new(),
        });
    }
    std::fs::remove_file(&enabled_path).map_err(SystemAdapterError::Io)?;
    if let Err(err) = manage_service(runner, WebServerEngine::Apache, ServiceAction::Reload).await {
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(&avail_path, &enabled_path);
        #[cfg(not(unix))]
        let _ = std::fs::copy(&avail_path, &enabled_path);
        return Err(err);
    }
    Ok(CommandOutput {
        exit_code: 0,
        stdout: format!("Disabled Apache vhost '{name}'"),
        stderr: String::new(),
    })
}

/// Discovers Apache Virtual Hosts in `sites_available` and checks `sites_enabled`.
pub fn discover_apache_vhosts(
    sites_available: &Path,
    sites_enabled: &Path,
) -> Result<Vec<DiscoveredApacheVhost>, WebServerError> {
    if !sites_available.exists() {
        return Ok(Vec::new());
    }
    let mut vhosts = Vec::new();
    for entry in std::fs::read_dir(sites_available).map_err(SystemAdapterError::Io)? {
        let entry = entry.map_err(SystemAdapterError::Io)?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let content = std::fs::read_to_string(&path).map_err(SystemAdapterError::Io)?;
        let ownership = if content
            .lines()
            .take(5)
            .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
        {
            ServerBlockOwnership::ManagedByRedUnion
        } else if content.contains("<VirtualHost") {
            ServerBlockOwnership::External
        } else {
            ServerBlockOwnership::Unknown
        };
        let enabled = sites_enabled.join(&name).exists();

        let mut server_name = None;
        let mut listen_port = None;
        let mut document_root = None;
        let mut php_fpm_socket = None;
        let mut ssl_enabled = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("ServerName ") {
                server_name = rest.split_whitespace().next().map(str::to_string);
            } else if let Some(rest) = trimmed.strip_prefix("DocumentRoot ") {
                document_root = rest.split_whitespace().next().map(str::to_string);
            } else if let Some(rest) = trimmed.strip_prefix("<VirtualHost ") {
                if let Some(p) = rest
                    .trim_end_matches('>')
                    .rsplit(':')
                    .next()
                    .and_then(|s| s.parse::<u16>().ok())
                {
                    listen_port = Some(p);
                }
            } else if trimmed.eq_ignore_ascii_case("SSLEngine on") {
                ssl_enabled = true;
            } else if let Some(idx) = trimmed.find("proxy:unix:") {
                let after = &trimmed[idx + "proxy:unix:".len()..];
                if let Some(end) = after.find('|') {
                    php_fpm_socket = Some(after[..end].to_string());
                }
            }
        }

        vhosts.push(DiscoveredApacheVhost {
            name,
            source_file: path.display().to_string(),
            server_name,
            listen_port,
            document_root,
            php_fpm_socket,
            ssl_enabled,
            enabled,
            ownership,
        });
    }
    Ok(vhosts)
}

/// Parses `apache2ctl -v` output into a version string (e.g. `Apache/2.4.58`).
#[must_use]
pub fn parse_apache_version(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .find_map(|l| l.trim().strip_prefix("Server version:"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Parses `apache2ctl -M` output into a list of loaded module names.
#[must_use]
pub fn parse_apache_modules(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|l| {
            let trimmed = l.trim();
            if trimmed.starts_with("Loaded Modules:") || trimmed.is_empty() {
                None
            } else {
                trimmed.split_whitespace().next().map(str::to_string)
            }
        })
        .collect()
}

/// Performs read-only Apache2 runtime discovery using allowlisted `apache2ctl` and `systemctl`.
pub async fn discover_apache_runtime(
    runner: &dyn CommandRunner,
) -> Result<ApacheRuntimeStatus, WebServerError> {
    let ver_spec = CommandSpec {
        binary: AllowedBinary::Apache2Ctl,
        args: vec!["-v".into()],
        timeout: Duration::from_secs(10),
    };
    let ver_out = match runner.run(&ver_spec).await {
        Ok(out) if out.exit_code == 0 => out,
        Ok(_) | Err(_) => {
            return Ok(ApacheRuntimeStatus {
                installed: false,
                version: None,
                service_unit: "apache2.service",
                service_state: "not_installed".into(),
                enabled_modules: Vec::new(),
                main_config_path: "/etc/apache2/apache2.conf",
                sites_available_dir: "/etc/apache2/sites-available",
                sites_enabled_dir: "/etc/apache2/sites-enabled",
                error_log_path: "/var/log/apache2/error.log",
            });
        }
    };

    let mod_spec = CommandSpec {
        binary: AllowedBinary::Apache2Ctl,
        args: vec!["-M".into()],
        timeout: Duration::from_secs(10),
    };
    let enabled_modules = match runner.run(&mod_spec).await {
        Ok(out) if out.exit_code == 0 => parse_apache_modules(&out.stdout),
        _ => Vec::new(),
    };

    let svc_spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec!["is-active".into(), "apache2".into()],
        timeout: Duration::from_secs(10),
    };
    let service_state = match runner.run(&svc_spec).await {
        Ok(out) => {
            let s = out.stdout.trim();
            if s.is_empty() {
                if out.exit_code == 0 {
                    "active".to_string()
                } else {
                    "inactive".to_string()
                }
            } else {
                s.to_string()
            }
        }
        Err(_) => "unknown".to_string(),
    };

    Ok(ApacheRuntimeStatus {
        installed: true,
        version: parse_apache_version(&ver_out.stdout),
        service_unit: "apache2.service",
        service_state,
        enabled_modules,
        main_config_path: "/etc/apache2/apache2.conf",
        sites_available_dir: "/etc/apache2/sites-available",
        sites_enabled_dir: "/etc/apache2/sites-enabled",
        error_log_path: "/var/log/apache2/error.log",
    })
}
