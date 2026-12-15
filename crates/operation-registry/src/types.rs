use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned when an operation name or its parameters are rejected.
#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("unknown or disallowed operation: {0}")]
    UnknownOperation(String),

    #[error("invalid operation parameters: {0}")]
    InvalidParameters(String),
}

/// Supported service lifecycle actions via `systemd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAction {
    Status,
    Start,
    Stop,
    Reload,
    Restart,
    Enable,
    Disable,
}

impl ServiceAction {
    #[must_use]
    pub const fn as_systemctl_arg(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Reload => "reload",
            Self::Restart => "restart",
            Self::Enable => "enable",
            Self::Disable => "disable",
        }
    }
}

/// Supported web server engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebServerEngine {
    Nginx,
    Apache,
}

/// Supported database engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatabaseEngine {
    Mysql,
    Mariadb,
    Postgresql,
}

/// Canonical allowlisted application identifiers for configuration/log management.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManagedAppId {
    #[serde(rename = "nginx")]
    Nginx,
    #[serde(rename = "apache2")]
    Apache2,
    #[serde(rename = "php-8.1")]
    Php81,
    #[serde(rename = "php-8.2")]
    Php82,
    #[serde(rename = "php-8.3")]
    Php83,
    #[serde(rename = "php-8.4")]
    Php84,
    #[serde(rename = "mysql-server")]
    MysqlServer,
    #[serde(rename = "mariadb-server")]
    MariadbServer,
    #[serde(rename = "postgresql")]
    Postgresql,
    #[serde(rename = "redis-server")]
    RedisServer,
    #[serde(rename = "memcached")]
    Memcached,
    #[serde(rename = "phpmyadmin")]
    PhpMyAdmin,
}

impl ManagedAppId {
    /// Alias for `from_str_id`.
    pub fn parse(raw: &str) -> Result<Self, RegistryError> {
        Self::from_str_id(raw)
    }

    /// Parses a validated application identifier from a URL path or parameter.
    pub fn from_str_id(raw: &str) -> Result<Self, RegistryError> {
        match raw {
            "nginx" => Ok(Self::Nginx),
            "apache2" => Ok(Self::Apache2),
            "php-8.1" => Ok(Self::Php81),
            "php-8.2" => Ok(Self::Php82),
            "php-8.3" => Ok(Self::Php83),
            "php-8.4" => Ok(Self::Php84),
            "mysql-server" => Ok(Self::MysqlServer),
            "mariadb-server" => Ok(Self::MariadbServer),
            "postgresql" => Ok(Self::Postgresql),
            "redis-server" => Ok(Self::RedisServer),
            "memcached" => Ok(Self::Memcached),
            "phpmyadmin" => Ok(Self::PhpMyAdmin),
            other => Err(RegistryError::InvalidParameters(format!(
                "unknown or unmanaged application id '{other}'"
            ))),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nginx => "nginx",
            Self::Apache2 => "apache2",
            Self::Php81 => "php-8.1",
            Self::Php82 => "php-8.2",
            Self::Php83 => "php-8.3",
            Self::Php84 => "php-8.4",
            Self::MysqlServer => "mysql-server",
            Self::MariadbServer => "mariadb-server",
            Self::Postgresql => "postgresql",
            Self::RedisServer => "redis-server",
            Self::Memcached => "memcached",
            Self::PhpMyAdmin => "phpmyadmin",
        }
    }

    /// Strict internal allowlist of primary configuration file paths.
    /// Never derived from user input.
    #[must_use]
    pub const fn config_path(self) -> &'static str {
        match self {
            Self::Nginx => "/etc/nginx/nginx.conf",
            Self::Apache2 => "/etc/apache2/apache2.conf",
            Self::Php81 => "/etc/php/8.1/fpm/php.ini",
            Self::Php82 => "/etc/php/8.2/fpm/php.ini",
            Self::Php83 => "/etc/php/8.3/fpm/php.ini",
            Self::Php84 => "/etc/php/8.4/fpm/php.ini",
            Self::MysqlServer => "/etc/mysql/mysql.conf.d/mysqld.cnf",
            Self::MariadbServer => "/etc/mysql/mariadb.conf.d/50-server.cnf",
            Self::Postgresql => "/etc/postgresql/16/main/postgresql.conf",
            Self::RedisServer => "/etc/redis/redis.conf",
            Self::Memcached => "/etc/memcached.conf",
            Self::PhpMyAdmin => "/etc/phpmyadmin/config.inc.php",
        }
    }
}
