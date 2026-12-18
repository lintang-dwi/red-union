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

/// A single domain binding for a website (`domain` may be a wildcard like `*.example.com`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteDomainSpec {
    pub domain: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub wildcard: bool,
}

fn default_port() -> u16 {
    80
}

/// Path password-protection entry rendered as an Nginx `auth_basic` location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteLimitAccessSpec {
    pub name: String,
    pub path: String,
    pub auth_user: String,
    /// Pre-hashed `{SHA}<base64>` credential produced by the control plane; never plaintext.
    pub auth_hash: String,
}

/// Redirect rule for a site path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteRedirectSpec {
    pub source: String,
    pub target: String,
    #[serde(default = "default_redirect_type")]
    pub redirect_type: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_redirect_type() -> String {
    "301".to_string()
}

/// Reverse-proxy rule for a site path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteReverseProxySpec {
    pub name: String,
    pub proxy_dir: String,
    pub target_url: String,
    #[serde(default)]
    pub cache_enabled: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Hotlink protection settings rendered into the site vhost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteHotlinkSpec {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub suffixes: Vec<String>,
    #[serde(default = "default_true")]
    pub allow_empty_referer: bool,
    #[serde(default)]
    pub access_domains: Vec<String>,
    #[serde(default = "default_hotlink_response")]
    pub response: String,
}

impl Default for SiteHotlinkSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            suffixes: Vec::new(),
            allow_empty_referer: true,
            access_domains: Vec::new(),
            response: default_hotlink_response(),
        }
    }
}

fn default_hotlink_response() -> String {
    "404".to_string()
}

/// Maintenance-mode page settings rendered into a static page and vhost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteMaintenanceSpec {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_maintenance_template")]
    pub template: String,
    #[serde(default = "default_maintenance_title")]
    pub title: String,
    #[serde(default)]
    pub heading: String,
    #[serde(default)]
    pub text1: String,
    #[serde(default)]
    pub text2: String,
    #[serde(default)]
    pub social_links: Vec<String>,
    #[serde(default)]
    pub auto_recovery_minutes: u16,
}

impl Default for SiteMaintenanceSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            template: default_maintenance_template(),
            title: default_maintenance_title(),
            heading: String::new(),
            text1: String::new(),
            text2: String::new(),
            social_links: Vec::new(),
            auto_recovery_minutes: 0,
        }
    }
}

fn default_maintenance_template() -> String {
    "default".to_string()
}

fn default_maintenance_title() -> String {
    "Site under maintenance".to_string()
}

fn default_running_directory() -> String {
    "/".to_string()
}

fn default_index_files() -> Vec<String> {
    vec![
        "index.php".to_string(),
        "index.html".to_string(),
        "index.htm".to_string(),
    ]
}

/// Complete structured snapshot used to render and apply a site's vhost/pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteConfigPayload {
    pub primary_domain: String,
    pub site_slug: String,
    pub webserver: WebServerEngine,
    #[serde(default)]
    pub php_version: Option<String>,
    #[serde(default)]
    pub previous_php_version: Option<String>,
    #[serde(default)]
    pub previous_webserver: Option<WebServerEngine>,
    #[serde(default)]
    pub domains: Vec<SiteDomainSpec>,
    pub document_root: String,
    #[serde(default)]
    pub subdirectory: String,
    #[serde(default = "default_running_directory")]
    pub running_directory: String,
    #[serde(default)]
    pub anti_xss: bool,
    #[serde(default)]
    pub session_isolation: bool,
    #[serde(default = "default_true")]
    pub write_access_log: bool,
    #[serde(default = "default_index_files")]
    pub index_files: Vec<String>,
    #[serde(default)]
    pub rewrite_rules: String,
    #[serde(default)]
    pub limit_access: Vec<SiteLimitAccessSpec>,
    #[serde(default)]
    pub redirects: Vec<SiteRedirectSpec>,
    #[serde(default)]
    pub redirect_404: Option<String>,
    #[serde(default)]
    pub reverse_proxies: Vec<SiteReverseProxySpec>,
    #[serde(default)]
    pub hotlink: SiteHotlinkSpec,
    #[serde(default)]
    pub maintenance: SiteMaintenanceSpec,
    #[serde(default)]
    pub ssl_enabled: bool,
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
