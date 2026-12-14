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
    let spec = CommandSpec {
        binary: AllowedBinary::Mysql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let output = runner.run_with_stdin(&spec, &sql).await?;
    if output.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: output.exit_code,
            stderr: output.stderr,
        });
    }
    Ok(output)
}

/// Safely drops a local database after strict identifier validation.
pub async fn drop_database(
    runner: &dyn CommandRunner,
    database_name: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_db_identifier(database_name, "database_name")?;
    let sql = format!("DROP DATABASE IF EXISTS `{database_name}`;");
    let spec = CommandSpec {
        binary: AllowedBinary::Mysql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let output = runner.run_with_stdin(&spec, &sql).await?;
    if output.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: output.exit_code,
            stderr: output.stderr,
        });
    }
    Ok(output)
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

    let spec = CommandSpec {
        binary: AllowedBinary::Mysql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let output = runner.run_with_stdin(&spec, &sql).await?;
    if output.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: output.exit_code,
            stderr: output.stderr,
        });
    }
    Ok(output)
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
    let spec = CommandSpec {
        binary: AllowedBinary::Mysql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let output = runner.run_with_stdin(&spec, &sql).await?;
    if output.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: output.exit_code,
            stderr: output.stderr,
        });
    }
    Ok(output)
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

#[cfg(test)]
mod tests {
    use super::*;
    use red_union_operation_executor::{AllowedBinary, CommandOutput, ExecutorError};
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};

    type RecordedCall = (AllowedBinary, Vec<String>, Option<String>);

    #[derive(Default)]
    pub(super) struct RecordingRunner {
        pub(super) calls: Arc<Mutex<Vec<RecordedCall>>>,
    }

    impl CommandRunner for RecordingRunner {
        fn run<'a>(
            &'a self,
            spec: &'a CommandSpec,
        ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>>
        {
            let binary = spec.binary;
            let args = spec.args.clone();
            let calls = self.calls.clone();
            Box::pin(async move {
                calls.lock().expect("lock").push((binary, args, None));
                Ok(CommandOutput {
                    exit_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                })
            })
        }

        fn run_with_stdin<'a>(
            &'a self,
            spec: &'a CommandSpec,
            stdin_data: &'a str,
        ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>>
        {
            let binary = spec.binary;
            let args = spec.args.clone();
            let stdin = stdin_data.to_string();
            let calls = self.calls.clone();
            Box::pin(async move {
                calls
                    .lock()
                    .expect("lock")
                    .push((binary, args, Some(stdin)));
                Ok(CommandOutput {
                    exit_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                })
            })
        }
    }

    #[tokio::test]
    async fn create_user_pipes_password_via_stdin_never_in_args() {
        let runner = RecordingRunner::default();
        let sentinel = "S3cr3tP@ssw0rd!99";
        create_user(&runner, "appuser", "localhost", sentinel, None)
            .await
            .expect("create_user succeeds");

        let calls = runner.calls.lock().expect("lock");
        assert_eq!(calls.len(), 1);
        let (binary, args, stdin) = &calls[0];
        assert_eq!(*binary, AllowedBinary::Mysql);
        assert!(
            args.is_empty(),
            "mysql args must be empty so credentials never appear in process args: {args:?}"
        );
        let stdin_sql = stdin.as_deref().expect("SQL must be piped via stdin");
        assert!(stdin_sql.contains(sentinel));
        assert!(!args.iter().any(|a| a.contains(sentinel)));
    }
}

/// Read-only PostgreSQL runtime discovery snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostgresRuntimeStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub service_unit: &'static str,
    pub service_state: String,
    pub main_config_path: &'static str,
}

/// Parses `psql --version` output into a version string.
#[must_use]
pub fn parse_psql_version(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Performs read-only PostgreSQL runtime discovery using allowlisted `psql` and `systemctl`.
pub async fn discover_postgres_runtime(
    runner: &dyn CommandRunner,
) -> Result<PostgresRuntimeStatus, DbManagerError> {
    let ver_spec = CommandSpec {
        binary: AllowedBinary::Psql,
        args: vec!["--version".into()],
        timeout: Duration::from_secs(10),
    };
    let ver_out = match runner.run(&ver_spec).await {
        Ok(out) if out.exit_code == 0 => out,
        Ok(_) | Err(_) => {
            return Ok(PostgresRuntimeStatus {
                installed: false,
                version: None,
                service_unit: "postgresql.service",
                service_state: "not_installed".into(),
                main_config_path: "/etc/postgresql/16/main/postgresql.conf",
            });
        }
    };

    let svc_spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec!["is-active".into(), "postgresql".into()],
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

    Ok(PostgresRuntimeStatus {
        installed: true,
        version: parse_psql_version(&ver_out.stdout),
        service_unit: "postgresql.service",
        service_state,
        main_config_path: "/etc/postgresql/16/main/postgresql.conf",
    })
}

fn validate_pg_identifier(name: &str, field: &str) -> Result<(), DbManagerError> {
    validate_db_identifier(name, field)?;
    let lower = name.to_ascii_lowercase();
    if matches!(lower.as_str(), "postgres" | "template0" | "template1") || lower.starts_with("pg_")
    {
        return Err(DbManagerError::Validation(
            RegistryError::InvalidParameters(format!(
                "{field} '{name}' is a protected PostgreSQL system identifier"
            )),
        ));
    }
    Ok(())
}

/// Creates a PostgreSQL database after strict identifier validation.
pub async fn create_pg_database(
    runner: &dyn CommandRunner,
    database_name: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_pg_identifier(database_name, "database_name")?;
    let sql = format!("CREATE DATABASE \"{database_name}\";");
    let spec = CommandSpec {
        binary: AllowedBinary::Psql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let out = runner.run_with_stdin(&spec, &sql).await?;
    if out.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

/// Drops a PostgreSQL database after strict identifier validation.
pub async fn drop_pg_database(
    runner: &dyn CommandRunner,
    database_name: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_pg_identifier(database_name, "database_name")?;
    let sql = format!("DROP DATABASE IF EXISTS \"{database_name}\";");
    let spec = CommandSpec {
        binary: AllowedBinary::Psql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let out = runner.run_with_stdin(&spec, &sql).await?;
    if out.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

/// Creates a PostgreSQL role with password piped via `stdin` (never in `CommandSpec.args`).
pub async fn create_pg_role(
    runner: &dyn CommandRunner,
    role_name: &str,
    password: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_pg_identifier(role_name, "role_name")?;
    if password.len() < 8
        || password.contains('\'')
        || password.contains('\\')
        || password.contains('\0')
    {
        return Err(DbManagerError::Validation(
            RegistryError::InvalidParameters(
                "password must be >= 8 chars and free of quotes/escapes".into(),
            ),
        ));
    }
    let sql = format!("CREATE ROLE \"{role_name}\" WITH LOGIN PASSWORD '{password}';");
    let spec = CommandSpec {
        binary: AllowedBinary::Psql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let out = runner.run_with_stdin(&spec, &sql).await?;
    if out.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod pg_tests {
    use super::*;

    #[tokio::test]
    async fn postgres_rejects_system_dbs_and_pipes_password_via_stdin() {
        let runner = tests::RecordingRunner::default();
        assert!(create_pg_database(&runner, "postgres").await.is_err());
        assert!(create_pg_database(&runner, "template1").await.is_err());
        assert!(create_pg_role(&runner, "pg_monitor", "S3cr3tP@ss!")
            .await
            .is_err());

        let sentinel = "PgS3cr3tP@ssw0rd!";
        create_pg_role(&runner, "app_pg_user", sentinel)
            .await
            .expect("create_pg_role");

        let calls = runner.calls.lock().expect("lock");
        assert_eq!(calls.len(), 1);
        let (bin, args, stdin) = &calls[0];
        assert_eq!(*bin, AllowedBinary::Psql);
        assert!(args.is_empty(), "psql args must be empty: {args:?}");
        assert!(stdin.as_deref().unwrap_or("").contains(sentinel));
    }
}

/// Discovered PostgreSQL cluster from `pg_lsclusters -h`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostgresClusterInfo {
    pub version: String,
    pub cluster: String,
    pub port: u16,
    pub status: String,
    pub owner: String,
    pub data_dir: String,
    pub log_file: String,
}

/// Parses `pg_lsclusters -h` output into structured cluster records.
#[must_use]
pub fn parse_pg_lsclusters(stdout: &str) -> Vec<PostgresClusterInfo> {
    stdout
        .lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 7 {
                return None;
            }
            let port = cols[2].parse::<u16>().ok()?;
            Some(PostgresClusterInfo {
                version: cols[0].to_string(),
                cluster: cols[1].to_string(),
                port,
                status: cols[3].to_string(),
                owner: cols[4].to_string(),
                data_dir: cols[5].to_string(),
                log_file: cols[6].to_string(),
            })
        })
        .collect()
}

/// Updates a PostgreSQL role's password via `stdin` (never in `CommandSpec.args`).
pub async fn set_pg_role_password(
    runner: &dyn CommandRunner,
    role_name: &str,
    password: &str,
) -> Result<CommandOutput, DbManagerError> {
    validate_pg_identifier(role_name, "role_name")?;
    if password.len() < 8
        || password.contains('\'')
        || password.contains('\\')
        || password.contains('\0')
    {
        return Err(DbManagerError::Validation(
            RegistryError::InvalidParameters(
                "password must be >= 8 chars and free of quotes/escapes".into(),
            ),
        ));
    }
    let sql = format!("ALTER ROLE \"{role_name}\" WITH PASSWORD '{password}';");
    let spec = CommandSpec {
        binary: AllowedBinary::Psql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let out = runner.run_with_stdin(&spec, &sql).await?;
    if out.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

fn validate_pg_privileges(privileges: &[String]) -> Result<String, DbManagerError> {
    const ALLOWED: [&str; 8] = [
        "SELECT",
        "INSERT",
        "UPDATE",
        "DELETE",
        "CREATE",
        "CONNECT",
        "TEMPORARY",
        "ALL PRIVILEGES",
    ];
    if privileges.is_empty() {
        return Err(DbManagerError::Validation(
            RegistryError::InvalidParameters("at least one privilege is required".into()),
        ));
    }
    let mut normalized = Vec::with_capacity(privileges.len());
    for p in privileges {
        let up = p.trim().to_ascii_uppercase();
        if !ALLOWED.contains(&up.as_str()) {
            return Err(DbManagerError::Validation(
                RegistryError::InvalidParameters(format!("unsupported PostgreSQL privilege '{p}'")),
            ));
        }
        normalized.push(up);
    }
    Ok(normalized.join(", "))
}

/// Grants allowlisted PostgreSQL privileges on `database_name` to `role_name`.
pub async fn grant_pg_privileges(
    runner: &dyn CommandRunner,
    role_name: &str,
    database_name: &str,
    privileges: &[String],
) -> Result<CommandOutput, DbManagerError> {
    validate_pg_identifier(role_name, "role_name")?;
    validate_pg_identifier(database_name, "database_name")?;
    let priv_list = validate_pg_privileges(privileges)?;
    let sql = format!("GRANT {priv_list} ON DATABASE \"{database_name}\" TO \"{role_name}\";");
    let spec = CommandSpec {
        binary: AllowedBinary::Psql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let out = runner.run_with_stdin(&spec, &sql).await?;
    if out.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

/// Revokes allowlisted PostgreSQL privileges on `database_name` from `role_name`.
pub async fn revoke_pg_privileges(
    runner: &dyn CommandRunner,
    role_name: &str,
    database_name: &str,
    privileges: &[String],
) -> Result<CommandOutput, DbManagerError> {
    validate_pg_identifier(role_name, "role_name")?;
    validate_pg_identifier(database_name, "database_name")?;
    let priv_list = validate_pg_privileges(privileges)?;
    let sql = format!("REVOKE {priv_list} ON DATABASE \"{database_name}\" FROM \"{role_name}\";");
    let spec = CommandSpec {
        binary: AllowedBinary::Psql,
        args: vec![],
        timeout: Duration::from_secs(30),
    };
    let out = runner.run_with_stdin(&spec, &sql).await?;
    if out.exit_code != 0 {
        return Err(DbManagerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod pg_completion_tests {
    use super::*;

    #[test]
    fn parse_pg_lsclusters_parses_multiple_clusters() {
        let sample = "16 main 5432 online postgres /var/lib/postgresql/16/main /var/log/postgresql/postgresql-16-main.log\n15 analytics 5433 down postgres /var/lib/postgresql/15/analytics /var/log/postgresql/postgresql-15-analytics.log\n";
        let clusters = parse_pg_lsclusters(sample);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0].version, "16");
        assert_eq!(clusters[0].cluster, "main");
        assert_eq!(clusters[0].port, 5432);
        assert_eq!(clusters[1].status, "down");
    }

    #[tokio::test]
    async fn postgres_password_and_privileges_validate_and_pipe_stdin() {
        let runner = tests::RecordingRunner::default();
        let sentinel = "PgNewS3cr3t!99";
        set_pg_role_password(&runner, "app_pg_user", sentinel)
            .await
            .expect("set_pg_role_password");
        assert!(
            grant_pg_privileges(&runner, "app_pg_user", "postgres", &["CONNECT".into()])
                .await
                .is_err()
        );
        assert!(
            grant_pg_privileges(&runner, "app_pg_user", "appdb", &["SUPERUSER".into()])
                .await
                .is_err()
        );
        grant_pg_privileges(&runner, "app_pg_user", "appdb", &["CONNECT".into()])
            .await
            .expect("grant");
        revoke_pg_privileges(&runner, "app_pg_user", "appdb", &["CONNECT".into()])
            .await
            .expect("revoke");

        let calls = runner.calls.lock().expect("lock");
        assert_eq!(calls.len(), 3);
        assert!(calls[0].1.is_empty());
        assert!(calls[0].2.as_deref().unwrap_or("").contains(sentinel));
    }
}

/// Generates a secure `config.inc.php` for phpMyAdmin using cookie auth and a CSPRNG `blowfish_secret`.
pub fn generate_phpmyadmin_config(
    blowfish_secret: &str,
    db_host: &str,
) -> Result<String, DbManagerError> {
    if blowfish_secret.len() < 32
        || blowfish_secret.contains('\'')
        || blowfish_secret.contains('\\')
        || blowfish_secret.contains('\0')
    {
        return Err(DbManagerError::Validation(
            RegistryError::InvalidParameters(
                "blowfish_secret must be at least 32 characters without quotes/escapes".into(),
            ),
        ));
    }
    if db_host.is_empty()
        || db_host.contains('\'')
        || db_host.contains('\0')
        || db_host.contains('\n')
    {
        return Err(DbManagerError::Validation(
            RegistryError::InvalidParameters("invalid db_host".into()),
        ));
    }
    Ok(format!(
        "<?php\n// Managed by Red Union\n$cfg['blowfish_secret'] = '{blowfish_secret}';\n$i = 1;\n$cfg['Servers'][$i]['auth_type'] = 'cookie';\n$cfg['Servers'][$i]['host'] = '{db_host}';\n$cfg['Servers'][$i]['AllowNoPassword'] = false;\n"
    ))
}

#[cfg(test)]
mod phpmyadmin_tests {
    use super::generate_phpmyadmin_config;

    #[test]
    fn phpmyadmin_config_uses_cookie_auth_and_rejects_short_secret() {
        assert!(generate_phpmyadmin_config("short", "127.0.0.1").is_err());
        let secret = "0123456789abcdef0123456789abcdef";
        let conf = generate_phpmyadmin_config(secret, "127.0.0.1").expect("valid config");
        assert!(conf.contains("auth_type'] = 'cookie'"));
        assert!(conf.contains("AllowNoPassword'] = false"));
        assert!(conf.contains(secret));
        assert!(!conf.contains("password'"));
    }

    #[test]
    fn phpmyadmin_config_supports_explicit_node_db_host() {
        let secret = "0123456789abcdef0123456789abcdef";
        let conf = generate_phpmyadmin_config(secret, "10.0.0.42").expect("valid remote host");
        assert!(conf.contains("$cfg['Servers'][$i]['host'] = '10.0.0.42';"));
    }
}
