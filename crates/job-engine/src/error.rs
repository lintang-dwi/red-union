use red_union_core::JobState;
use red_union_database_manager::DbManagerError;
use red_union_file_manager::FileError;
use red_union_operation_registry::RegistryError;
use red_union_package_manager::PackageError;
use red_union_php_manager::PhpError;
use red_union_provisioning::ProvisioningError;
use red_union_system_adapter::SystemAdapterError;
use red_union_webserver_manager::WebServerError;
use thiserror::Error;
use uuid::Uuid;

/// Errors raised during job scheduling, state transitions, or operation execution.
#[derive(Debug, Error)]
pub enum JobEngineError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("invalid operation: {0}")]
    Registry(#[from] RegistryError),

    #[error("package operation failed: {0}")]
    Package(#[from] PackageError),

    #[error("php operation failed: {0}")]
    Php(#[from] PhpError),

    #[error("webserver operation failed: {0}")]
    WebServer(#[from] WebServerError),

    #[error("database manager operation failed: {0}")]
    DbManager(#[from] DbManagerError),

    #[error("website provisioning failed: {0}")]
    Provisioning(#[from] ProvisioningError),

    #[error("system adapter error: {0}")]
    SystemAdapter(#[from] SystemAdapterError),

    #[error("file manager error: {0}")]
    File(#[from] FileError),

    #[error("application configuration validation failed: {0}")]
    ConfigValidationFailed(String),

    #[error("manifest '{0}' not found")]
    ManifestNotFound(String),

    #[error("job '{0}' not found")]
    JobNotFound(Uuid),

    #[error("invalid job transition from {from:?} to {to:?}")]
    InvalidTransition { from: JobState, to: JobState },
}
