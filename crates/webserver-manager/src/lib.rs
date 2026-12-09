//! Nginx and Apache web-server adapters with config validation before reload
//! and automatic last-known-good rollback on validation failure.

use std::path::Path;
use std::time::Duration;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{ServiceAction, WebServerEngine};
use red_union_system_adapter::{restore_backup, write_with_backup, SystemAdapterError};
use thiserror::Error;

/// Errors raised by web-server management operations.
#[derive(Debug, Error)]
pub enum WebServerError {
    #[error("executor error: {0}")]
    Executor(#[from] ExecutorError),

    #[error("system adapter error: {0}")]
    System(#[from] SystemAdapterError),

    #[error("configuration validation failed; previous configuration preserved: {0}")]
    ConfigValidationFailed(String),

    #[error("web server command failed (exit {exit_code}): {stderr}")]
    CommandFailed { exit_code: i32, stderr: String },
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

async fn run_checked(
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
