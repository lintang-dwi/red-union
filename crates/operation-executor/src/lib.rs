//! Restricted privileged command executor for Red Union.
//!
//! Invokes OS binaries directly with explicit argument arrays (`Command::new(bin).args(...)`).
//! Never constructs or invokes shell strings (`sh -c`), enforces explicit timeouts,
//! and caps captured stdout/stderr output size.

use std::future::Future;
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::process::Command;

/// Maximum captured stdout/stderr bytes per command invocation (256 KiB).
pub const MAX_OUTPUT_BYTES: usize = 256 * 1024;

/// Allowlisted system binaries that may be invoked by the restricted executor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllowedBinary {
    AptGet,
    DpkgQuery,
    Systemctl,
    Nginx,
    Apache2Ctl,
    PhpFpm81,
    PhpFpm82,
    PhpFpm83,
    PhpFpm84,
    Mysql,
    Curl,
    Gpg,
    Useradd,
    Chown,
    Chmod,
    Certbot,
    Tar,
    Psql,
    Git,
    Composer,
    Ufw,
    Df,
    Docker,
    Setquota,
    Rclone,
    Usermod,
}

impl AllowedBinary {
    /// Resolves to the exact OS binary path/name without shell lookup.
    #[must_use]
    pub const fn binary_name(self) -> &'static str {
        match self {
            Self::AptGet => "/usr/bin/apt-get",
            Self::DpkgQuery => "/usr/bin/dpkg-query",
            Self::Systemctl => "/usr/bin/systemctl",
            Self::Nginx => "/usr/sbin/nginx",
            Self::Apache2Ctl => "/usr/sbin/apache2ctl",
            Self::PhpFpm81 => "/usr/sbin/php-fpm8.1",
            Self::PhpFpm82 => "/usr/sbin/php-fpm8.2",
            Self::PhpFpm83 => "/usr/sbin/php-fpm8.3",
            Self::PhpFpm84 => "/usr/sbin/php-fpm8.4",
            Self::Mysql => "/usr/bin/mysql",
            Self::Curl => "/usr/bin/curl",
            Self::Gpg => "/usr/bin/gpg",
            Self::Useradd => "/usr/sbin/useradd",
            Self::Chown => "/usr/bin/chown",
            Self::Chmod => "/usr/bin/chmod",
            Self::Certbot => "/usr/bin/certbot",
            Self::Tar => "/usr/bin/tar",
            Self::Psql => "/usr/bin/psql",
            Self::Git => "/usr/bin/git",
            Self::Composer => "/usr/bin/composer",
            Self::Ufw => "/usr/sbin/ufw",
            Self::Df => "/bin/df",
            Self::Docker => "/usr/bin/docker",
            Self::Setquota => "/usr/sbin/setquota",
            Self::Rclone => "/usr/bin/rclone",
            Self::Usermod => "/usr/sbin/usermod",
        }
    }
}

/// Specification for a single restricted process execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub binary: AllowedBinary,
    pub args: Vec<String>,
    pub timeout: Duration,
}

/// Bounded output returned by a restricted process execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Errors returned by the restricted executor.
#[derive(Debug, Error)]
pub enum ExecutorError {
    #[error("argument rejected by safety policy: {0}")]
    UnsafeArgument(String),

    #[error("process execution timed out after {0:?}")]
    Timeout(Duration),

    #[error("failed to spawn or wait on process: {0}")]
    Io(#[from] std::io::Error),
}

/// Abstraction over OS process execution enabling deterministic testing and
/// symmetric Master-local vs remote Agent execution.
pub trait CommandRunner: Send + Sync {
    fn run<'a>(
        &'a self,
        spec: &'a CommandSpec,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>>;
}

/// Production runner invoking native Linux binaries directly via `tokio::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsCommandRunner;

impl CommandRunner for OsCommandRunner {
    fn run<'a>(
        &'a self,
        spec: &'a CommandSpec,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        Box::pin(async move { execute_os_command(spec).await })
    }
}

/// Validates arguments and runs `spec` directly without invoking any shell.
pub async fn execute_os_command(spec: &CommandSpec) -> Result<CommandOutput, ExecutorError> {
    validate_args(&spec.args)?;

    let bin = spec.binary.binary_name();
    tracing::debug!(
        binary = bin,
        args = ?redact_args(&spec.args),
        "executing allowlisted binary"
    );

    let mut cmd = Command::new(bin);
    cmd.args(&spec.args)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(unix)]
    {
        cmd.process_group(0);
    }

    let child = cmd.spawn()?;
    let output = tokio::time::timeout(spec.timeout, child.wait_with_output())
        .await
        .map_err(|_| ExecutorError::Timeout(spec.timeout))??;

    Ok(CommandOutput {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: truncate_utf8(&output.stdout, MAX_OUTPUT_BYTES),
        stderr: truncate_utf8(&output.stderr, MAX_OUTPUT_BYTES),
    })
}

/// Masks arguments that may contain secrets before logging or error reporting.
#[must_use]
pub fn redact_args(args: &[String]) -> Vec<String> {
    const MARKERS: [&str; 5] = ["authorization", "bearer", "token", "password", "secret"];
    args.iter()
        .map(|arg| {
            let lc = arg.to_ascii_lowercase();
            if MARKERS.iter().any(|m| lc.contains(m)) {
                "<redacted>".to_string()
            } else {
                arg.clone()
            }
        })
        .collect()
}

/// Rejects NUL bytes or newlines in process arguments.
pub fn validate_args(args: &[String]) -> Result<(), ExecutorError> {
    for arg in args {
        if arg.contains('\0') || arg.contains('\n') || arg.contains('\r') {
            return Err(ExecutorError::UnsafeArgument(
                "control characters are forbidden in process arguments".into(),
            ));
        }
    }
    Ok(())
}

fn truncate_utf8(bytes: &[u8], limit: usize) -> String {
    let slice = if bytes.len() > limit {
        &bytes[..limit]
    } else {
        bytes
    };
    String::from_utf8_lossy(slice).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{validate_args, ExecutorError};

    #[test]
    fn rejects_newline_and_nul_injection_in_args() {
        assert!(matches!(
            validate_args(&["install".into(), "nginx\nrm -rf /".into()]),
            Err(ExecutorError::UnsafeArgument(_))
        ));
        assert!(matches!(
            validate_args(&["ok".into(), "bad\0arg".into()]),
            Err(ExecutorError::UnsafeArgument(_))
        ));
        assert!(validate_args(&["-t".into()]).is_ok());
    }
}
