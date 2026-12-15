use red_union_operation_executor::ExecutorError;
use red_union_system_adapter::SystemAdapterError;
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
