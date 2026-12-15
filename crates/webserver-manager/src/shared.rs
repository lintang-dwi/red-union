use std::path::Path;
use std::time::Duration;

use red_union_operation_executor::{AllowedBinary, CommandOutput, CommandRunner, CommandSpec};
use red_union_operation_registry::{ServiceAction, WebServerEngine};
use red_union_system_adapter::{restore_backup, write_with_backup};

use crate::error::WebServerError;

pub(crate) const RED_UNION_MANAGED_MARKER: &str = "# Managed by Red Union";

/// Ownership classification for a web-server virtual host / server block configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerBlockOwnership {
    ManagedByRedUnion,
    External,
    Unknown,
}

/// Verification result for a PHP-FPM listener socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhpFpmListenerStatus {
    pub socket_path: String,
    pub path_valid: bool,
    pub socket_exists: bool,
}

/// Verifies that a PHP-FPM Unix socket path is safely contained inside `/run/php/`
/// and checks whether the socket currently exists on disk.
pub fn verify_php_fpm_listener(socket_path: &str) -> Result<PhpFpmListenerStatus, WebServerError> {
    if socket_path.is_empty()
        || socket_path.contains("..")
        || socket_path.contains('\0')
        || !socket_path.starts_with("/run/php/")
        || !socket_path.ends_with(".sock")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "php_fpm_socket must be a .sock path inside /run/php/".into(),
        ));
    }
    let p = Path::new(socket_path);
    let socket_exists = match std::fs::symlink_metadata(p) {
        Ok(meta) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::FileTypeExt;
                if !meta.file_type().is_socket() {
                    return Err(WebServerError::ConfigValidationFailed(
                        "php_fpm_socket exists but is not a Unix socket".into(),
                    ));
                }
            }
            let _ = meta;
            true
        }
        Err(_) => false,
    };
    Ok(PhpFpmListenerStatus {
        socket_path: socket_path.to_string(),
        path_valid: true,
        socket_exists,
    })
}

/// Detects ownership of an existing Nginx config file without mutating it.
#[must_use]
pub fn detect_ownership(content: &str) -> ServerBlockOwnership {
    if content
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        ServerBlockOwnership::ManagedByRedUnion
    } else if content.contains("server {") || content.contains("server{") {
        ServerBlockOwnership::External
    } else {
        ServerBlockOwnership::Unknown
    }
}

/// Installs Nginx or Apache via `apt-get`.
pub async fn install_webserver(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
) -> Result<CommandOutput, WebServerError> {
    let pkg = match engine {
        WebServerEngine::Nginx => "nginx",
        WebServerEngine::Apache => "apache2",
    };
    let spec = CommandSpec {
        binary: AllowedBinary::AptGet,
        args: vec![
            "install".into(),
            "-y".into(),
            "--no-install-recommends".into(),
            pkg.into(),
        ],
        timeout: Duration::from_secs(240),
    };
    run_checked(runner, &spec).await
}

/// Runs `nginx -t` or `apache2ctl configtest` without mutating running state.
pub async fn test_config(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
) -> Result<CommandOutput, WebServerError> {
    let spec = match engine {
        WebServerEngine::Nginx => CommandSpec {
            binary: AllowedBinary::Nginx,
            args: vec!["-t".into()],
            timeout: Duration::from_secs(15),
        },
        WebServerEngine::Apache => CommandSpec {
            binary: AllowedBinary::Apache2Ctl,
            args: vec!["configtest".into()],
            timeout: Duration::from_secs(15),
        },
    };
    let out = runner.run(&spec).await?;
    if out.exit_code != 0 {
        return Err(WebServerError::ConfigValidationFailed(out.stderr));
    }
    Ok(out)
}

/// Manages `nginx` or `apache2` via `systemctl`, validating configuration
/// before any `Reload` or `Restart`.
pub async fn manage_service(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
    action: ServiceAction,
) -> Result<CommandOutput, WebServerError> {
    if matches!(action, ServiceAction::Reload | ServiceAction::Restart) {
        test_config(runner, engine).await?;
    }

    let unit = match engine {
        WebServerEngine::Nginx => "nginx",
        WebServerEngine::Apache => "apache2",
    };

    let spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec![action.as_systemctl_arg().into(), unit.into()],
        timeout: Duration::from_secs(30),
    };
    run_checked(runner, &spec).await
}

/// Writes a configuration file, validates it with `test_config`, and reloads;
/// if validation fails, immediately restores the previous last-known-good file.
pub async fn apply_config_safely(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
    target_path: &Path,
    allowed_roots: &[&Path],
    new_content: &[u8],
) -> Result<CommandOutput, WebServerError> {
    let backup = write_with_backup(target_path, allowed_roots, new_content)?;

    if let Err(err) = test_config(runner, engine).await {
        if let Some(bak) = backup {
            restore_backup(target_path, &bak)?;
        }
        return Err(err);
    }

    manage_service(runner, engine, ServiceAction::Reload).await
}

pub(crate) async fn run_checked(
    runner: &dyn CommandRunner,
    spec: &CommandSpec,
) -> Result<CommandOutput, WebServerError> {
    let out = runner.run(spec).await?;
    if out.exit_code != 0 {
        return Err(WebServerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}
