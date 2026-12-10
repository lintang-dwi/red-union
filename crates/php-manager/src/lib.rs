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

#[cfg(test)]
mod tests {
    use super::PhpRuntimeLayout;

    #[test]
    fn side_by_side_php_versions_have_distinct_services_configs_and_sockets() {
        let p82 = PhpRuntimeLayout::for_version("8.2").expect("8.2");
        let p83 = PhpRuntimeLayout::for_version("8.3").expect("8.3");

        assert_ne!(p82.fpm_service, p83.fpm_service);
        assert_ne!(p82.config_dir, p83.config_dir);
        assert_ne!(p82.fpm_socket, p83.fpm_socket);
        assert_eq!(p83.fpm_service, "php8.3-fpm");
    }
}
