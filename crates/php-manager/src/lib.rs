//! Multi-version PHP & PHP-FPM service, extension, and config manager.
//!
//! Each PHP version (`8.1`, `8.2`, `8.3`, `8.4`) has its own isolated binary,
//! `systemd` unit (`php{version}-fpm`), socket path, and `/etc/php/{version}/fpm` root
//! so multiple versions run side by side without collisions.

use std::path::Path;
use std::time::Duration;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{
    validate_php_version, validate_slug, RegistryError, ServiceAction,
};
use red_union_system_adapter::{restore_backup, write_with_backup, SystemAdapterError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Isolated layout descriptor for a single installed PHP version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhpRuntimeLayout {
    pub version: String,
    pub fpm_service: String,
    pub config_dir: String,
    pub fpm_socket: String,
}

impl PhpRuntimeLayout {
    /// Computes collision-free paths and service unit names for `version`.
    pub fn for_version(version: &str) -> Result<Self, PhpError> {
        validate_php_version(version)?;
        Ok(Self {
            version: version.to_string(),
            fpm_service: format!("php{version}-fpm"),
            config_dir: format!("/etc/php/{version}/fpm"),
            fpm_socket: format!("/run/php/php{version}-fpm.sock"),
        })
    }
}

/// Errors raised by PHP runtime operations.
#[derive(Debug, Error)]
pub enum PhpError {
    #[error("validation error: {0}")]
    Validation(#[from] RegistryError),

    #[error("executor error: {0}")]
    Executor(#[from] ExecutorError),

    #[error("system adapter error: {0}")]
    System(#[from] SystemAdapterError),

    #[error("PHP command failed (exit {exit_code}): {stderr}")]
    CommandFailed { exit_code: i32, stderr: String },
}

/// Installs a PHP version (`php{v}-cli`, `php{v}-fpm`, `php{v}-common`) via `apt-get`.
pub async fn install_php_version(
    runner: &dyn CommandRunner,
    version: &str,
) -> Result<CommandOutput, PhpError> {
    let layout = PhpRuntimeLayout::for_version(version)?;
    let spec = CommandSpec {
        binary: AllowedBinary::AptGet,
        args: vec![
            "install".into(),
            "-y".into(),
            "--no-install-recommends".into(),
            format!("php{}-cli", layout.version),
            layout.fpm_service,
            format!("php{}-common", layout.version),
            format!("php{}-redis", layout.version),
        ],
        timeout: Duration::from_secs(300),
    };
    run_checked(runner, &spec).await
}

/// Installs a validated PHP extension package (`php{version}-{extension}`).
pub async fn install_php_extension(
    runner: &dyn CommandRunner,
    version: &str,
    extension: &str,
) -> Result<CommandOutput, PhpError> {
    validate_php_version(version)?;
    validate_slug(extension, "extension")?;

    if extension == "ioncube" {
        return install_ioncube_loader(runner, version).await;
    }

    let pkg = format!("php{version}-{extension}");
    let spec = CommandSpec {
        binary: AllowedBinary::AptGet,
        args: vec![
            "install".into(),
            "-y".into(),
            "--no-install-recommends".into(),
            pkg,
        ],
        timeout: Duration::from_secs(180),
    };
    run_checked(runner, &spec).await
}

async fn install_ioncube_loader(
    runner: &dyn CommandRunner,
    version: &str,
) -> Result<CommandOutput, PhpError> {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "aarch64",
        _ => "x86-64",
    };
    let url =
        format!("https://downloads.ioncube.com/loader_downloads/ioncube_loaders_lin_{arch}.tar.gz");
    let tmp_tar = "/tmp/red-union-ioncube.tar.gz";
    let dest_dir = "/redunion/php/ioncube";

    let dl_spec = CommandSpec {
        binary: AllowedBinary::Curl,
        args: vec!["-fsSL".into(), "-o".into(), tmp_tar.into(), url],
        timeout: Duration::from_secs(120),
    };
    let dl = runner
        .run(&dl_spec)
        .await
        .map_err(|e| PhpError::CommandFailed {
            exit_code: -1,
            stderr: format!("failed to download ionCube loader: {e}"),
        })?;
    if dl.exit_code != 0 {
        return Err(PhpError::CommandFailed {
            exit_code: dl.exit_code,
            stderr: format!("ionCube download failed: {}", dl.stderr),
        });
    }

    tokio::fs::create_dir_all(dest_dir)
        .await
        .map_err(|e| PhpError::CommandFailed {
            exit_code: -1,
            stderr: format!("failed to create {dest_dir}: {e}"),
        })?;

    let member = format!("ioncube/ioncube_loader_lin_{version}.so");
    let extract_spec = CommandSpec {
        binary: AllowedBinary::Tar,
        args: vec![
            "-xzf".into(),
            tmp_tar.into(),
            "-C".into(),
            dest_dir.into(),
            "--strip-components=1".into(),
            member,
        ],
        timeout: Duration::from_secs(60),
    };
    let extract = runner
        .run(&extract_spec)
        .await
        .map_err(|e| PhpError::CommandFailed {
            exit_code: -1,
            stderr: format!("failed to extract ionCube loader: {e}"),
        })?;
    let _ = tokio::fs::remove_file(tmp_tar).await;
    if extract.exit_code != 0 {
        return Err(PhpError::CommandFailed {
            exit_code: extract.exit_code,
            stderr: format!(
                "ionCube extract failed for PHP {version}: {}",
                extract.stderr
            ),
        });
    }

    let so_path = format!("{dest_dir}/ioncube_loader_lin_{version}.so");
    let ini_content = format!("zend_extension={so_path}\n");
    for conf_dir in [
        format!("/etc/php/{version}/fpm/conf.d"),
        format!("/etc/php/{version}/cli/conf.d"),
    ] {
        if tokio::fs::try_exists(&conf_dir).await.unwrap_or(false) {
            let ini_path = format!("{conf_dir}/00-ioncube.ini");
            tokio::fs::write(&ini_path, &ini_content)
                .await
                .map_err(|e| PhpError::CommandFailed {
                    exit_code: -1,
                    stderr: format!("failed to write {ini_path}: {e}"),
                })?;
        }
    }

    manage_php_fpm_service(runner, version, ServiceAction::Reload).await
}

/// Manages an independent `php{version}-fpm` `systemd` unit.
/// Before `Reload` or `Restart`, runs `php-fpm{version} -t` to validate config.
pub async fn manage_php_fpm_service(
    runner: &dyn CommandRunner,
    version: &str,
    action: ServiceAction,
) -> Result<CommandOutput, PhpError> {
    let layout = PhpRuntimeLayout::for_version(version)?;

    if matches!(action, ServiceAction::Reload | ServiceAction::Restart) {
        let fpm_bin = fpm_binary_for_version(version)?;
        let test_spec = CommandSpec {
            binary: fpm_bin,
            args: vec!["-t".into()],
            timeout: Duration::from_secs(15),
        };
        run_checked(runner, &test_spec).await?;
    }

    let svc_spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec![action.as_systemctl_arg().into(), layout.fpm_service],
        timeout: Duration::from_secs(30),
    };
    run_checked(runner, &svc_spec).await
}

fn fpm_binary_for_version(version: &str) -> Result<AllowedBinary, PhpError> {
    match version {
        "8.1" => Ok(AllowedBinary::PhpFpm81),
        "8.2" => Ok(AllowedBinary::PhpFpm82),
        "8.3" => Ok(AllowedBinary::PhpFpm83),
        "8.4" => Ok(AllowedBinary::PhpFpm84),
        other => Err(PhpError::Validation(RegistryError::InvalidParameters(
            format!("unsupported PHP version '{other}'"),
        ))),
    }
}

async fn run_checked(
    runner: &dyn CommandRunner,
    spec: &CommandSpec,
) -> Result<CommandOutput, PhpError> {
    let output = runner.run(spec).await?;
    if output.exit_code != 0 {
        return Err(PhpError::CommandFailed {
            exit_code: output.exit_code,
            stderr: output.stderr,
        });
    }
    Ok(output)
}

/// Updates allowlisted `php.ini` keys atomically, validates with `php-fpm -t`,
/// and reloads `php{version}-fpm` (rolling back on validation failure).
pub async fn update_php_ini(
    runner: &dyn CommandRunner,
    etc_root: &Path,
    version: &str,
    settings: &[(String, String)],
) -> Result<String, PhpError> {
    validate_php_version(version)?;
    let fpm_dir = etc_root.join(version).join("fpm");
    std::fs::create_dir_all(&fpm_dir).map_err(SystemAdapterError::Io)?;
    let ini_path = fpm_dir.join("php.ini");

    let existing = if ini_path.exists() {
        std::fs::read_to_string(&ini_path).map_err(SystemAdapterError::Io)?
    } else {
        String::new()
    };

    let mut lines: Vec<String> = existing.lines().map(str::to_string).collect();
    for (key, val) in settings {
        let formatted = format!("{key} = {val}");
        if let Some(slot) = lines.iter_mut().find(|l| {
            let trimmed = l.trim_start();
            trimmed.starts_with(key) && trimmed[key.len()..].trim_start().starts_with('=')
        }) {
            *slot = formatted;
        } else {
            lines.push(formatted);
        }
    }

    let updated = format!("{}\n", lines.join("\n"));
    let backup = write_with_backup(&ini_path, &[etc_root], updated.as_bytes())?;

    if let Err(err) = manage_php_fpm_service(runner, version, ServiceAction::Reload).await {
        if let Some(bak) = backup {
            let _ = restore_backup(&ini_path, &bak);
        }
        return Err(err);
    }

    Ok(format!(
        "Updated {} settings in php{version} php.ini",
        settings.len()
    ))
}

/// Reads the last `max_lines` lines from `/var/log/php{version}-fpm.log` safely.
pub fn read_php_fpm_logs(
    log_root: &Path,
    version: &str,
    max_lines: u16,
) -> Result<String, PhpError> {
    validate_php_version(version)?;
    let log_path = log_root.join(format!("php{version}-fpm.log"));
    if !log_path.exists() {
        return Ok(format!(
            "Log file {} does not exist yet.",
            log_path.display()
        ));
    }
    let content = std::fs::read_to_string(&log_path).map_err(SystemAdapterError::Io)?;
    let limit = usize::from(max_lines.clamp(1, 500));
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(limit);
    Ok(lines[start..].join("\n"))
}

/// Validated PHP-FPM pool configuration descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhpFpmPoolConfig {
    pub pool_name: String,
    pub php_version: String,
    pub user: String,
    pub group: String,
    pub listen_socket: String,
    pub pm_mode: String,
    pub max_children: u16,
    pub start_servers: u16,
    pub min_spare_servers: u16,
    pub max_spare_servers: u16,
    pub max_requests: u32,
}

/// Validates a PHP-FPM pool configuration, rejecting `root` users and unsafe socket paths.
pub fn validate_pool_config(cfg: &PhpFpmPoolConfig) -> Result<(), PhpError> {
    validate_slug(&cfg.pool_name, "pool_name")?;
    validate_php_version(&cfg.php_version)?;
    validate_slug(&cfg.user, "user")?;
    validate_slug(&cfg.group, "group")?;
    if cfg.user == "root" || cfg.group == "root" {
        return Err(PhpError::Validation(RegistryError::InvalidParameters(
            "PHP-FPM pool must not run as root".into(),
        )));
    }
    if cfg.listen_socket.contains("..")
        || cfg.listen_socket.contains('\0')
        || !cfg.listen_socket.starts_with("/run/php/")
        || !cfg.listen_socket.ends_with(".sock")
    {
        return Err(PhpError::Validation(RegistryError::InvalidParameters(
            "listen_socket must be a .sock path inside /run/php/".into(),
        )));
    }
    if !matches!(cfg.pm_mode.as_str(), "dynamic" | "static" | "ondemand") {
        return Err(PhpError::Validation(RegistryError::InvalidParameters(
            "pm_mode must be dynamic, static, or ondemand".into(),
        )));
    }
    if cfg.max_children == 0
        || cfg.min_spare_servers > cfg.max_spare_servers
        || cfg.max_spare_servers > cfg.max_children
    {
        return Err(PhpError::Validation(RegistryError::InvalidParameters(
            "invalid PHP-FPM process manager bounds".into(),
        )));
    }
    Ok(())
}

/// Renders a validated PHP-FPM pool configuration file.
pub fn render_pool_conf(cfg: &PhpFpmPoolConfig) -> Result<String, PhpError> {
    validate_pool_config(cfg)?;
    Ok(format!(
        "[{name}]\nuser = {user}\ngroup = {group}\nlisten = {sock}\nlisten.owner = www-data\nlisten.group = www-data\nlisten.mode = 0660\npm = {pm}\npm.max_children = {max_c}\npm.start_servers = {start_s}\npm.min_spare_servers = {min_s}\npm.max_spare_servers = {max_s}\npm.max_requests = {max_r}\n",
        name = cfg.pool_name,
        user = cfg.user,
        group = cfg.group,
        sock = cfg.listen_socket,
        pm = cfg.pm_mode,
        max_c = cfg.max_children,
        start_s = cfg.start_servers,
        min_s = cfg.min_spare_servers,
        max_s = cfg.max_spare_servers,
        max_r = cfg.max_requests,
    ))
}

/// Writes a PHP-FPM pool config atomically with backup, validates via `php-fpm -t`,
/// and reloads `php{version}-fpm` (rolling back on validation/reload failure).
pub async fn write_pool_config(
    runner: &dyn CommandRunner,
    etc_root: &Path,
    cfg: &PhpFpmPoolConfig,
) -> Result<String, PhpError> {
    let rendered = render_pool_conf(cfg)?;
    let pool_dir = etc_root.join(&cfg.php_version).join("fpm").join("pool.d");
    std::fs::create_dir_all(&pool_dir).map_err(SystemAdapterError::Io)?;
    let pool_path = pool_dir.join(format!("{}.conf", cfg.pool_name));
    let backup = write_with_backup(&pool_path, &[etc_root], rendered.as_bytes())?;

    if let Err(err) = manage_php_fpm_service(runner, &cfg.php_version, ServiceAction::Reload).await
    {
        if let Some(bak) = backup {
            let _ = restore_backup(&pool_path, &bak);
        } else {
            let _ = std::fs::remove_file(&pool_path);
        }
        return Err(err);
    }

    Ok(format!(
        "Pool '{}' written, validated, and activated for PHP {}",
        cfg.pool_name, cfg.php_version
    ))
}

/// Removes a managed PHP-FPM pool config and reloads `php{version}-fpm`.
pub async fn delete_pool_config(
    runner: &dyn CommandRunner,
    etc_root: &Path,
    version: &str,
    pool_name: &str,
) -> Result<String, PhpError> {
    validate_php_version(version)?;
    validate_slug(pool_name, "pool_name")?;
    let pool_path = etc_root
        .join(version)
        .join("fpm")
        .join("pool.d")
        .join(format!("{pool_name}.conf"));
    if !pool_path.exists() {
        return Err(PhpError::Validation(RegistryError::InvalidParameters(
            format!("pool '{pool_name}' does not exist for PHP {version}"),
        )));
    }
    std::fs::remove_file(&pool_path).map_err(SystemAdapterError::Io)?;
    manage_php_fpm_service(runner, version, ServiceAction::Reload).await?;
    Ok(format!("Pool '{pool_name}' deleted for PHP {version}"))
}

#[cfg(test)]
mod tests {
    use super::{
        render_pool_conf, validate_pool_config, PhpError, PhpFpmPoolConfig, PhpRuntimeLayout,
    };

    #[test]
    fn side_by_side_php_versions_have_distinct_services_configs_and_sockets() {
        let p82 = PhpRuntimeLayout::for_version("8.2").expect("8.2");
        let p83 = PhpRuntimeLayout::for_version("8.3").expect("8.3");

        assert_ne!(p82.fpm_service, p83.fpm_service);
        assert_ne!(p82.config_dir, p83.config_dir);
        assert_ne!(p82.fpm_socket, p83.fpm_socket);
        assert_eq!(p83.fpm_service, "php8.3-fpm");
    }

    #[test]
    fn pool_rejects_root_user_and_socket_traversal() {
        let mut cfg = PhpFpmPoolConfig {
            pool_name: "site_alpha".into(),
            php_version: "8.3".into(),
            user: "root".into(),
            group: "www-data".into(),
            listen_socket: "/run/php/site_alpha.sock".into(),
            pm_mode: "dynamic".into(),
            max_children: 10,
            start_servers: 2,
            min_spare_servers: 1,
            max_spare_servers: 4,
            max_requests: 500,
        };
        assert!(matches!(
            validate_pool_config(&cfg),
            Err(PhpError::Validation(_))
        ));

        cfg.user = "site_alpha".into();
        cfg.listen_socket = "/run/php/../etc/passwd.sock".into();
        assert!(matches!(
            validate_pool_config(&cfg),
            Err(PhpError::Validation(_))
        ));

        cfg.listen_socket = "/run/php/site_alpha.sock".into();
        let rendered = render_pool_conf(&cfg).expect("valid pool");
        assert!(rendered.contains("[site_alpha]"));
        assert!(rendered.contains("user = site_alpha"));
    }
}
