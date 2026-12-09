//! Node-local MySQL and MariaDB service, database, and user lifecycle manager.
//!
//! Customer database contents remain on the hosting node where the engine runs;
//! Control Plane stores only metadata and references.

use std::time::Duration;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{
    validate_db_host, validate_db_identifier, DatabaseEngine, RegistryError, ServiceAction,
};
use thiserror::Error;

/// Errors raised by node-local database operations.
#[derive(Debug, Error)]
pub enum DbManagerError {
    #[error("validation error: {0}")]
    Validation(#[from] RegistryError),

    #[error("executor error: {0}")]
    Executor(#[from] ExecutorError),

    #[error("database command failed (exit {exit_code}): {stderr}")]
    CommandFailed { exit_code: i32, stderr: String },
}

/// Installs `mysql-server` or `mariadb-server` via `apt-get`.
pub async fn install_engine(
    runner: &dyn CommandRunner,
    engine: DatabaseEngine,
) -> Result<CommandOutput, DbManagerError> {
    let packages = match engine {
        DatabaseEngine::Mysql => vec!["mysql-server".into(), "mysql-client".into()],
        DatabaseEngine::Mariadb => vec!["mariadb-server".into(), "mariadb-client".into()],
        DatabaseEngine::Postgresql => vec!["postgresql".into(), "postgresql-client".into()],
    };
    let mut args = vec![
        "install".into(),
        "-y".into(),
        "--no-install-recommends".into(),
    ];
    args.extend(packages);

    let spec = CommandSpec {
        binary: AllowedBinary::AptGet,
        args,
        timeout: Duration::from_secs(300),
    };
    run_checked(runner, &spec).await
}

/// Manages `mysql` or `mariadb` `systemd` service lifecycle.
pub async fn manage_service(
    runner: &dyn CommandRunner,
    engine: DatabaseEngine,
    action: ServiceAction,
) -> Result<CommandOutput, DbManagerError> {
    let unit = match engine {
        DatabaseEngine::Mysql => "mysql",
        DatabaseEngine::Mariadb => "mariadb",
        DatabaseEngine::Postgresql => "postgresql",
    };
    let spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec![action.as_systemctl_arg().into(), unit.into()],
        timeout: Duration::from_secs(30),
    };
    run_checked(runner, &spec).await
}

/// Safely creates a local database after strict identifier validation.
pub async fn create_database(
    runner: &dyn CommandRunner,
    database_name: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_db_identifier(database_name, "database_name")?;
    let sql = format!(
        "CREATE DATABASE IF NOT EXISTS `{database_name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;"
    );
    exec_mysql_statement(runner, &sql).await
}

/// Safely drops a local database after strict identifier validation.
pub async fn drop_database(
    runner: &dyn CommandRunner,
    database_name: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_db_identifier(database_name, "database_name")?;
    let sql = format!("DROP DATABASE IF EXISTS `{database_name}`;");
    exec_mysql_statement(runner, &sql).await
}

/// Creates a local database user and optionally grants privileges on a validated database.
pub async fn create_user(
    runner: &dyn CommandRunner,
    username: &str,
    host: &str,
    password: &str,
    database_name: Option<&str>,
) -> Result<CommandOutput, DbManagerError> {
    validate_db_identifier(username, "username")?;
    validate_db_host(host)?;
    if password.contains('\'') || password.contains('\\') || password.contains('\0') {
        return Err(DbManagerError::Validation(
            RegistryError::InvalidParameters(
                "password contains disallowed quote or escape characters".into(),
            ),
        ));
    }

    let mut sql =
        format!("CREATE USER IF NOT EXISTS '{username}'@'{host}' IDENTIFIED BY '{password}';");
    if let Some(db) = database_name {
        validate_db_identifier(db, "database_name")?;
        sql.push_str(&format!(
            " GRANT ALL PRIVILEGES ON `{db}`.* TO '{username}'@'{host}'; FLUSH PRIVILEGES;"
        ));
    }

    exec_mysql_statement(runner, &sql).await
}

/// Drops a local database user after strict identifier and host validation.
pub async fn drop_user(
    runner: &dyn CommandRunner,
    username: &str,
    host: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_db_identifier(username, "username")?;
    validate_db_host(host)?;
    let sql = format!("DROP USER IF EXISTS '{username}'@'{host}'; FLUSH PRIVILEGES;");
    exec_mysql_statement(runner, &sql).await
}

async fn exec_mysql_statement(
    runner: &dyn CommandRunner,
    sql: &str,
) -> Result<CommandOutput, DbManagerError> {
    let spec = CommandSpec {
        binary: AllowedBinary::Mysql,
        args: vec!["--batch".into(), "--execute".into(), sql.to_string()],
        timeout: Duration::from_secs(30),
    };
    run_checked(runner, &spec).await
}

async fn run_checked(
    runner: &dyn CommandRunner,
    spec: &CommandSpec,
) -> Result<CommandOutput, DbManagerError> {
    let out = runner.run(spec).await?;
    if out.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}
