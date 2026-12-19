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
use tokio::io::AsyncWriteExt;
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
    RedisCli,
    Journalctl,
    Tail,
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
            Self::RedisCli => "/usr/bin/redis-cli",
            Self::Journalctl => "/usr/bin/journalctl",
            Self::Tail => "/usr/bin/tail",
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

    /// Executes `spec` while piping `stdin_data` to standard input so secrets
    /// never appear in process command-line arguments.
    fn run_with_stdin<'a>(
        &'a self,
        spec: &'a CommandSpec,
        _stdin_data: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        self.run(spec)
    }
}

/// Production runner invoking native Linux binaries directly via `tokio::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsCommandRunner;

impl CommandRunner for OsCommandRunner {
    fn run<'a>(
        &'a self,
        spec: &'a CommandSpec,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        Box::pin(async move { execute_os_command(spec, None).await })
    }

    fn run_with_stdin<'a>(
        &'a self,
        spec: &'a CommandSpec,
        stdin_data: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        Box::pin(async move { execute_os_command(spec, Some(stdin_data)).await })
    }
}

/// Validates arguments and runs `spec` directly without invoking any shell.
pub async fn execute_os_command(
    spec: &CommandSpec,
    stdin_data: Option<&str>,
) -> Result<CommandOutput, ExecutorError> {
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
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(unix)]
    {
        cmd.process_group(0);
    }

    let mut child = cmd.spawn()?;
    if let Some(data) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(data.as_bytes()).await?;
            stdin.shutdown().await?;
        }
    }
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
    use super::{
        redact_args, validate_args, AllowedBinary, CommandRunner, CommandSpec, ExecutorError,
        OsCommandRunner,
    };
    use std::time::Duration;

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

    #[test]
    fn redact_args_masks_sensitive_tokens() {
        let redacted = redact_args(&[
            "--user".into(),
            "root".into(),
            "--password=secret".into(),
            "Authorization: Bearer abc".into(),
        ]);
        assert_eq!(redacted, vec!["--user", "root", "<redacted>", "<redacted>"]);
    }

    #[tokio::test]
    async fn run_with_stdin_error_never_leaks_stdin_payload() {
        let runner = OsCommandRunner;
        let sentinel = "ULTRA_SECRET_DB_PASS_98765";
        let spec = CommandSpec {
            binary: AllowedBinary::Mysql,
            args: vec!["--invalid-flag-for-test".into()],
            timeout: Duration::from_secs(2),
        };
        let res = runner.run_with_stdin(&spec, sentinel).await;
        if let Err(err) = res {
            assert!(
                !err.to_string().contains(sentinel),
                "ExecutorError leaked stdin secret: {err}"
            );
        } else if let Ok(out) = res {
            assert!(
                !out.stderr.contains(sentinel) && !out.stdout.contains(sentinel),
                "CommandOutput leaked stdin secret"
            );
        }
    }
}
