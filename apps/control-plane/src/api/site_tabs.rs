//! Site Modification tab endpoints matching aaPanel's "Site modification" dialog:
//! Domain Manager, Directory, Limit Access, URL Rewrite, Default Document,
//! Config preview, SSL, PHP version, Web Server, Redirect, Reverse Proxy,
//! Hotlink Protection, Maintenance Mode, Response Log, Git Manager, and Composer.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use axum::extract::{Path, Query, State};
use axum::Json;
use base64::Engine as _;
use chrono::Utc;
use red_union_audit::record_event;
use red_union_auth::Permission;
use red_union_core::{JobState, JobSummary, NodeRole};
use red_union_operation_registry::{
    validate_domain_name, validate_email, validate_php_version, validate_site_config_payload,
    validate_slug, SiteConfigPayload, SiteDomainSpec, SiteHotlinkSpec, SiteLimitAccessSpec,
    SiteMaintenanceSpec, SiteRedirectSpec, SiteReverseProxySpec, TypedOperation, WebServerEngine,
};
use red_union_provisioning::{
    inspect_live_certificate, letsencrypt_dir_from_env, render_site_vhost,
};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sqlx::Row;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::api::nodes::{resolve_target_node, NodeTarget};
use crate::api::op_runner::{run_typed_operation_sync, OperationResponse};
use crate::app::AppState;

const SUPPORTED_PHP_VERSIONS: [&str; 6] = ["7.4", "8.0", "8.1", "8.2", "8.3", "8.4"];
const MAX_LOG_TAIL_BYTES: u64 = 2 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Internal context & row types
// ---------------------------------------------------------------------------

struct SiteCtx {
    id: Uuid,
    node: NodeTarget,
    domain: String,
    site_slug: String,
    document_root: String,
    webserver: WebServerEngine,
    php_version: Option<String>,
    fpm_socket: Option<String>,
    ssl_enabled: bool,
}

#[derive(Debug, Clone)]
struct SiteSettings {
    subdirectory: String,
    running_directory: String,
    anti_xss: bool,
    write_access_log: bool,
    session_isolation: bool,
    default_documents: Vec<String>,
    rewrite_rules: String,
    rewrite_template: String,
    redirect_404: String,
    hotlink: SiteHotlinkSpec,
    maintenance: SiteMaintenanceSpec,
    git_repo_url: String,
    git_branch: String,
    git_run_composer: bool,
    composer_no_dev: bool,
}

impl Default for SiteSettings {
    fn default() -> Self {
        Self {
            subdirectory: String::new(),
            running_directory: "/".to_string(),
            anti_xss: false,
            write_access_log: true,
            session_isolation: false,
            default_documents: vec![
                "index.php".to_string(),
                "index.html".to_string(),
                "index.htm".to_string(),
            ],
            rewrite_rules: String::new(),
            rewrite_template: "0.Current".to_string(),
            redirect_404: String::new(),
            hotlink: SiteHotlinkSpec::default(),
            maintenance: SiteMaintenanceSpec::default(),
            git_repo_url: String::new(),
            git_branch: "main".to_string(),
            git_run_composer: false,
            composer_no_dev: true,
        }
    }
}

#[derive(Debug, Clone)]
struct DomainRow {
    id: Uuid,
    domain: String,
    port: u16,
    wildcard: bool,
    is_primary: bool,
    created_at: String,
}

#[derive(Debug, Clone)]
struct LimitAccessRow {
    id: Uuid,
    name: String,
    path: String,
    auth_user: String,
    auth_hash: String,
    created_at: String,
}

#[derive(Debug, Clone)]
struct RedirectRow {
    id: Uuid,
    source: String,
    target: String,
    redirect_type: String,
    enabled: bool,
    created_at: String,
}

#[derive(Debug, Clone)]
struct ReverseProxyRow {
    id: Uuid,
    name: String,
    proxy_dir: String,
    target_url: String,
    cache_enabled: bool,
    enabled: bool,
    created_at: String,
}

#[derive(Debug, Clone)]
struct SiteParts {
    settings: SiteSettings,
    domains: Vec<DomainRow>,
    limit_access: Vec<LimitAccessRow>,
    redirects: Vec<RedirectRow>,
    proxies: Vec<ReverseProxyRow>,
}

fn webserver_to_str(engine: WebServerEngine) -> &'static str {
    match engine {
        WebServerEngine::Nginx => "nginx",
        WebServerEngine::Apache => "apache",
    }
}

fn webserver_from_db(raw: &str) -> WebServerEngine {
    if raw == "apache" {
        WebServerEngine::Apache
    } else {
        WebServerEngine::Nginx
    }
}

fn parse_uuid_field(row: &sqlx::sqlite::SqliteRow, col: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(&row.try_get::<String, _>(col)?)
        .map_err(|_| ApiError::Internal(format!("corrupt {col} in database")))
}

fn normalize_optional_dir(raw: &str, empty_as: &str) -> String {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        empty_as.to_string()
    } else {
        trimmed.to_string()
    }
}

fn fpm_socket_for(slug: &str, php_version: Option<&str>) -> Option<String> {
    php_version.map(|v| format!("/run/php/php{v}-fpm-{slug}.sock"))
}

// ---------------------------------------------------------------------------
// Loaders & persistence
// ---------------------------------------------------------------------------

async fn fetch_site(state: &AppState, website_id: Uuid) -> Result<SiteCtx, ApiError> {
    let row = sqlx::query(
        "SELECT id, node_id, domain, site_slug, document_root, webserver, php_version, fpm_socket, ssl_enabled
         FROM websites WHERE id = ?1 LIMIT 1",
    )
    .bind(website_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::NotFound("Website not found.".to_string()))?;

    let node_id = parse_uuid_field(&row, "node_id")?;
    let node = resolve_target_node(&state.db, Some(node_id)).await?;
    let webserver_raw: String = row.try_get("webserver")?;

    Ok(SiteCtx {
        id: website_id,
        node,
        domain: row.try_get("domain")?,
        site_slug: row.try_get("site_slug")?,
        document_root: row.try_get("document_root")?,
        webserver: webserver_from_db(&webserver_raw),
        php_version: row.try_get("php_version")?,
        fpm_socket: row.try_get("fpm_socket")?,
        ssl_enabled: row.try_get::<i64, _>("ssl_enabled")? != 0,
    })
}

async fn load_settings(state: &AppState, website_id: Uuid) -> Result<SiteSettings, ApiError> {
    let now = Utc::now().to_rfc3339();
    sqlx::query("INSERT OR IGNORE INTO site_settings (website_id, updated_at) VALUES (?1, ?2)")
        .bind(website_id.to_string())
        .bind(&now)
        .execute(&state.db)
        .await?;

    let row = sqlx::query(
        "SELECT subdirectory, running_directory, anti_xss, write_access_log, session_isolation,
                default_documents_json, rewrite_rules, rewrite_template, redirect_404,
                hotlink_json, maintenance_json, git_repo_url, git_branch, git_run_composer,
                composer_no_dev
         FROM site_settings WHERE website_id = ?1 LIMIT 1",
    )
    .bind(website_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::Internal("site settings row missing".to_string()))?;

    let defaults = SiteSettings::default();
    let docs_json: String = row.try_get("default_documents_json")?;
    let default_documents: Vec<String> =
        serde_json::from_str(&docs_json).unwrap_or(defaults.default_documents);
    let hotlink_json: String = row.try_get("hotlink_json")?;
    let hotlink: SiteHotlinkSpec = serde_json::from_str(&hotlink_json).unwrap_or(defaults.hotlink);
    let maintenance_json: String = row.try_get("maintenance_json")?;
    let maintenance: SiteMaintenanceSpec =
        serde_json::from_str(&maintenance_json).unwrap_or(defaults.maintenance);

    Ok(SiteSettings {
        subdirectory: row.try_get("subdirectory")?,
        running_directory: row.try_get("running_directory")?,
        anti_xss: row.try_get::<i64, _>("anti_xss")? != 0,
        write_access_log: row.try_get::<i64, _>("write_access_log")? != 0,
        session_isolation: row.try_get::<i64, _>("session_isolation")? != 0,
        default_documents,
        rewrite_rules: row.try_get("rewrite_rules")?,
        rewrite_template: row.try_get("rewrite_template")?,
        redirect_404: row.try_get("redirect_404")?,
        hotlink,
        maintenance,
        git_repo_url: row.try_get("git_repo_url")?,
        git_branch: row.try_get("git_branch")?,
        git_run_composer: row.try_get::<i64, _>("git_run_composer")? != 0,
        composer_no_dev: row.try_get::<i64, _>("composer_no_dev")? != 0,
    })
}

async fn persist_settings(
    state: &AppState,
    website_id: Uuid,
    s: &SiteSettings,
) -> Result<(), ApiError> {
    let docs_json = serde_json::to_string(&s.default_documents)
        .map_err(|e| ApiError::Internal(format!("encode default documents: {e}")))?;
    let hotlink_json = serde_json::to_string(&s.hotlink)
        .map_err(|e| ApiError::Internal(format!("encode hotlink settings: {e}")))?;
    let maintenance_json = serde_json::to_string(&s.maintenance)
        .map_err(|e| ApiError::Internal(format!("encode maintenance settings: {e}")))?;
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "UPDATE site_settings SET
            subdirectory = ?2,
            running_directory = ?3,
            anti_xss = ?4,
            write_access_log = ?5,
            session_isolation = ?6,
            default_documents_json = ?7,
            rewrite_rules = ?8,
            rewrite_template = ?9,
            redirect_404 = ?10,
            hotlink_json = ?11,
            maintenance_json = ?12,
            git_repo_url = ?13,
            git_branch = ?14,
            git_run_composer = ?15,
            composer_no_dev = ?16,
            updated_at = ?17
         WHERE website_id = ?1",
    )
    .bind(website_id.to_string())
    .bind(&s.subdirectory)
    .bind(&s.running_directory)
    .bind(i64::from(s.anti_xss))
    .bind(i64::from(s.write_access_log))
    .bind(i64::from(s.session_isolation))
    .bind(&docs_json)
    .bind(&s.rewrite_rules)
    .bind(&s.rewrite_template)
    .bind(&s.redirect_404)
    .bind(&hotlink_json)
    .bind(&maintenance_json)
    .bind(&s.git_repo_url)
    .bind(&s.git_branch)
    .bind(i64::from(s.git_run_composer))
    .bind(i64::from(s.composer_no_dev))
    .bind(&now)
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn fetch_domains(state: &AppState, website_id: Uuid) -> Result<Vec<DomainRow>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, domain, port, wildcard, is_primary, created_at
         FROM site_domains WHERE website_id = ?1
         ORDER BY is_primary DESC, created_at ASC",
    )
    .bind(website_id.to_string())
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(DomainRow {
            id: parse_uuid_field(&row, "id")?,
            domain: row.try_get("domain")?,
            port: row.try_get::<i64, _>("port")?.clamp(0, u16::MAX as i64) as u16,
            wildcard: row.try_get::<i64, _>("wildcard")? != 0,
            is_primary: row.try_get::<i64, _>("is_primary")? != 0,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(out)
}

async fn load_domains(state: &AppState, site: &SiteCtx) -> Result<Vec<DomainRow>, ApiError> {
    let mut rows = fetch_domains(state, site.id).await?;
    let now = Utc::now().to_rfc3339();

    if rows.is_empty() {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO site_domains (id, website_id, domain, port, wildcard, is_primary, created_at)
             VALUES (?1, ?2, ?3, 80, 0, 1, ?4)",
        )
        .bind(id.to_string())
        .bind(site.id.to_string())
        .bind(&site.domain)
        .bind(&now)
        .execute(&state.db)
        .await?;
        return fetch_domains(state, site.id).await;
    }

    if !rows.iter().any(|d| d.is_primary) {
        if let Some(existing) = rows.iter().find(|d| d.domain == site.domain) {
            sqlx::query("UPDATE site_domains SET is_primary = 1 WHERE id = ?1")
                .bind(existing.id.to_string())
                .execute(&state.db)
                .await?;
        } else {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO site_domains (id, website_id, domain, port, wildcard, is_primary, created_at)
                 VALUES (?1, ?2, ?3, 80, 0, 1, ?4)",
            )
            .bind(id.to_string())
            .bind(site.id.to_string())
            .bind(&site.domain)
            .bind(&now)
            .execute(&state.db)
            .await?;
        }
        rows = fetch_domains(state, site.id).await?;
    }
    Ok(rows)
}

async fn fetch_limit_access(
    state: &AppState,
    website_id: Uuid,
) -> Result<Vec<LimitAccessRow>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, name, path, auth_user, auth_hash, created_at
         FROM site_limit_access WHERE website_id = ?1 ORDER BY created_at ASC",
    )
    .bind(website_id.to_string())
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(LimitAccessRow {
            id: parse_uuid_field(&row, "id")?,
            name: row.try_get("name")?,
            path: row.try_get("path")?,
            auth_user: row.try_get("auth_user")?,
            auth_hash: row.try_get("auth_hash")?,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(out)
}

async fn fetch_redirects(state: &AppState, website_id: Uuid) -> Result<Vec<RedirectRow>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, source, target, redirect_type, enabled, created_at
         FROM site_redirects WHERE website_id = ?1 ORDER BY created_at ASC",
    )
    .bind(website_id.to_string())
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(RedirectRow {
            id: parse_uuid_field(&row, "id")?,
            source: row.try_get("source")?,
            target: row.try_get("target")?,
            redirect_type: row.try_get("redirect_type")?,
            enabled: row.try_get::<i64, _>("enabled")? != 0,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(out)
}

async fn fetch_reverse_proxies(
    state: &AppState,
    website_id: Uuid,
) -> Result<Vec<ReverseProxyRow>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, name, proxy_dir, target_url, cache_enabled, enabled, created_at
         FROM site_reverse_proxies WHERE website_id = ?1 ORDER BY created_at ASC",
    )
    .bind(website_id.to_string())
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(ReverseProxyRow {
            id: parse_uuid_field(&row, "id")?,
            name: row.try_get("name")?,
            proxy_dir: row.try_get("proxy_dir")?,
            target_url: row.try_get("target_url")?,
            cache_enabled: row.try_get::<i64, _>("cache_enabled")? != 0,
            enabled: row.try_get::<i64, _>("enabled")? != 0,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(out)
}

async fn load_parts(state: &AppState, site: &SiteCtx) -> Result<SiteParts, ApiError> {
    Ok(SiteParts {
        settings: load_settings(state, site.id).await?,
        domains: load_domains(state, site).await?,
        limit_access: fetch_limit_access(state, site.id).await?,
        redirects: fetch_redirects(state, site.id).await?,
        proxies: fetch_reverse_proxies(state, site.id).await?,
    })
}

fn payload_from_parts(site: &SiteCtx, parts: &SiteParts) -> SiteConfigPayload {
    SiteConfigPayload {
        primary_domain: site.domain.clone(),
        site_slug: site.site_slug.clone(),
        webserver: site.webserver,
        php_version: site.php_version.clone(),
        previous_php_version: None,
        previous_webserver: None,
        domains: parts
            .domains
            .iter()
            .map(|d| SiteDomainSpec {
                domain: d.domain.clone(),
                port: d.port,
                wildcard: d.wildcard,
            })
            .collect(),
        document_root: site.document_root.clone(),
        subdirectory: parts.settings.subdirectory.clone(),
        running_directory: parts.settings.running_directory.clone(),
        anti_xss: parts.settings.anti_xss,
        session_isolation: parts.settings.session_isolation,
        write_access_log: parts.settings.write_access_log,
        index_files: parts.settings.default_documents.clone(),
        rewrite_rules: parts.settings.rewrite_rules.clone(),
        limit_access: parts
            .limit_access
            .iter()
            .map(|e| SiteLimitAccessSpec {
                name: e.name.clone(),
                path: e.path.clone(),
                auth_user: e.auth_user.clone(),
                auth_hash: e.auth_hash.clone(),
            })
            .collect(),
        redirects: parts
            .redirects
            .iter()
            .map(|r| SiteRedirectSpec {
                source: r.source.clone(),
                target: r.target.clone(),
                redirect_type: r.redirect_type.clone(),
                enabled: r.enabled,
            })
            .collect(),
        redirect_404: if parts.settings.redirect_404.is_empty() {
            None
        } else {
            Some(parts.settings.redirect_404.clone())
        },
        reverse_proxies: parts
            .proxies
            .iter()
            .map(|p| SiteReverseProxySpec {
                name: p.name.clone(),
                proxy_dir: p.proxy_dir.clone(),
                target_url: p.target_url.clone(),
                cache_enabled: p.cache_enabled,
                enabled: p.enabled,
            })
            .collect(),
        hotlink: parts.settings.hotlink.clone(),
        maintenance: parts.settings.maintenance.clone(),
        ssl_enabled: site.ssl_enabled,
    }
}

async fn apply_site_parts(
    state: &AppState,
    site: &SiteCtx,
    actor: &str,
    parts: &SiteParts,
    previous_webserver: Option<WebServerEngine>,
    previous_php_version: Option<String>,
) -> Result<OperationResponse, ApiError> {
    let mut payload = payload_from_parts(site, parts);
    payload.previous_webserver = previous_webserver;
    payload.previous_php_version = previous_php_version;
    let op = TypedOperation::WebsiteSyncConfig {
        config: Box::new(payload),
    };
    run_typed_operation_sync(state, &site.node, actor, op, 180).await
}

// ---------------------------------------------------------------------------
// Response types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct DomainRecord {
    pub id: Uuid,
    pub domain: String,
    pub port: u16,
    pub wildcard: bool,
    pub is_primary: bool,
    pub operable: bool,
    pub created_at: String,
}

fn domain_records(rows: &[DomainRow]) -> Vec<DomainRecord> {
    rows.iter()
        .map(|d| DomainRecord {
            id: d.id,
            domain: d.domain.clone(),
            port: d.port,
            wildcard: d.wildcard,
            is_primary: d.is_primary,
            operable: !d.is_primary,
            created_at: d.created_at.clone(),
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct DomainsResponse {
    pub website_id: Uuid,
    pub primary_domain: String,
    pub domains: Vec<DomainRecord>,
}

#[derive(Debug, Serialize)]
pub struct DomainMutationResponse {
    pub operation: OperationResponse,
    pub domains: DomainsResponse,
}

#[derive(Debug, Serialize)]
pub struct DirectoryResponse {
    pub website_id: Uuid,
    pub site_directory: String,
    pub subdirectory: String,
    pub running_directory: String,
    pub effective_document_root: String,
    pub anti_xss: bool,
    pub write_access_log: bool,
    pub session_isolation: bool,
}

#[derive(Debug, Serialize)]
pub struct DirectoryMutationResponse {
    pub operation: OperationResponse,
    pub directory: DirectoryResponse,
}

#[derive(Debug, Serialize)]
pub struct LimitAccessRecord {
    pub id: Uuid,
    pub name: String,
    pub path: String,
    pub auth_user: String,
    pub created_at: String,
}

fn limit_access_records(rows: &[LimitAccessRow]) -> Vec<LimitAccessRecord> {
    rows.iter()
        .map(|e| LimitAccessRecord {
            id: e.id,
            name: e.name.clone(),
            path: e.path.clone(),
            auth_user: e.auth_user.clone(),
            created_at: e.created_at.clone(),
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct LimitAccessListResponse {
    pub website_id: Uuid,
    pub entries: Vec<LimitAccessRecord>,
}

#[derive(Debug, Serialize)]
pub struct LimitAccessMutationResponse {
    pub operation: OperationResponse,
    pub entries: Vec<LimitAccessRecord>,
}

#[derive(Debug, Serialize)]
pub struct RewriteTemplateRecord {
    pub name: String,
    pub content: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct RewriteResponse {
    pub website_id: Uuid,
    pub template: String,
    pub rules: String,
    pub templates: Vec<RewriteTemplateRecord>,
}

#[derive(Debug, Serialize)]
pub struct RewriteMutationResponse {
    pub operation: OperationResponse,
    pub rewrite: RewriteResponse,
}

#[derive(Debug, Serialize)]
pub struct DefaultDocumentsResponse {
    pub website_id: Uuid,
    pub documents: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct DefaultDocumentsMutationResponse {
    pub operation: OperationResponse,
    pub documents: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SiteConfigPreviewResponse {
    pub website_id: Uuid,
    pub webserver: &'static str,
    pub config_path: String,
    pub content: String,
    pub managed_by_red_union: bool,
    pub read_only: bool,
    pub note: &'static str,
}

#[derive(Debug, Serialize)]
pub struct SslStatusResponse {
    pub website_id: Uuid,
    pub enabled: bool,
    /// One of `issued`, `expired`, `pending`, `disabled`.
    pub status: &'static str,
    pub certificate_path: Option<String>,
    pub key_path: Option<String>,
    pub issuer: Option<&'static str>,
    pub note: String,
    /// Additive Let's Encrypt facts (disk-backed on Master, honest minimal data on Agents).
    pub certificate_present: bool,
    pub not_before: Option<String>,
    pub not_after: Option<String>,
    pub days_remaining: Option<i64>,
    pub covered_domains: Vec<String>,
    pub renewable: bool,
}

#[derive(Debug, Serialize)]
pub struct SslMutationResponse {
    pub operation: OperationResponse,
    pub ssl: SslStatusResponse,
}

#[derive(Debug, Deserialize)]
pub struct IssueSiteSslRequest {
    pub email: String,
    #[serde(default)]
    pub domains: Option<Vec<String>>,
}

/// `POST /websites/{id}/ssl` response: flattened `JobSummary` (frontend-compatible)
/// plus the resolved SAN list and any wildcard entries skipped from the default set.
#[derive(Debug, Serialize)]
pub struct SslIssueResponse {
    #[serde(flatten)]
    pub job: JobSummary,
    pub domains: Vec<String>,
    pub skipped_wildcards: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct RenewSiteSslRequest {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub domains: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct PhpStatusResponse {
    pub website_id: Uuid,
    pub php_version: Option<String>,
    pub fpm_socket: Option<String>,
    pub session_isolation: bool,
    pub available_versions: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct PhpMutationResponse {
    pub operation: OperationResponse,
    pub php: PhpStatusResponse,
}

#[derive(Debug, Serialize)]
pub struct WebServerStatusResponse {
    pub website_id: Uuid,
    pub webserver: &'static str,
    pub available_webservers: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct WebServerMutationResponse {
    pub operation: OperationResponse,
    pub webserver: WebServerStatusResponse,
}

#[derive(Debug, Serialize)]
pub struct GitConfigResponse {
    pub website_id: Uuid,
    pub repo_url: String,
    pub branch: String,
    pub run_composer: bool,
    pub supports_branch_listing: bool,
    pub note: &'static str,
}

#[derive(Debug, Serialize)]
pub struct GitConfigMutationResponse {
    pub git: GitConfigResponse,
}

#[derive(Debug, Serialize)]
pub struct GitDeployResponse {
    pub operation: OperationResponse,
    pub git: GitConfigResponse,
}

#[derive(Debug, Serialize)]
pub struct ComposerConfigResponse {
    pub website_id: Uuid,
    pub php_version: Option<String>,
    pub document_root: String,
    pub no_dev: bool,
    pub supports_execute: bool,
    pub note: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ComposerMutationResponse {
    pub operation: Option<OperationResponse>,
    pub composer: ComposerConfigResponse,
}

#[derive(Debug, Serialize)]
pub struct RedirectRecord {
    pub id: Uuid,
    pub source: String,
    pub target: String,
    pub redirect_type: String,
    pub enabled: bool,
    pub created_at: String,
}

fn redirect_records(rows: &[RedirectRow]) -> Vec<RedirectRecord> {
    rows.iter()
        .map(|r| RedirectRecord {
            id: r.id,
            source: r.source.clone(),
            target: r.target.clone(),
            redirect_type: r.redirect_type.clone(),
            enabled: r.enabled,
            created_at: r.created_at.clone(),
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct RedirectsResponse {
    pub website_id: Uuid,
    pub redirects: Vec<RedirectRecord>,
    pub redirect_404: String,
}

#[derive(Debug, Serialize)]
pub struct RedirectMutationResponse {
    pub operation: OperationResponse,
    pub redirects: RedirectsResponse,
}

#[derive(Debug, Serialize)]
pub struct ReverseProxyRecord {
    pub id: Uuid,
    pub name: String,
    pub proxy_dir: String,
    pub target_url: String,
    pub cache_enabled: bool,
    pub enabled: bool,
    pub created_at: String,
}

fn reverse_proxy_records(rows: &[ReverseProxyRow]) -> Vec<ReverseProxyRecord> {
    rows.iter()
        .map(|p| ReverseProxyRecord {
            id: p.id,
            name: p.name.clone(),
            proxy_dir: p.proxy_dir.clone(),
            target_url: p.target_url.clone(),
            cache_enabled: p.cache_enabled,
            enabled: p.enabled,
            created_at: p.created_at.clone(),
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct ReverseProxiesResponse {
    pub website_id: Uuid,
    pub proxies: Vec<ReverseProxyRecord>,
}

#[derive(Debug, Serialize)]
pub struct ReverseProxyMutationResponse {
    pub operation: OperationResponse,
    pub proxies: ReverseProxiesResponse,
}

#[derive(Debug, Serialize)]
pub struct HotlinkResponse {
    pub website_id: Uuid,
    pub hotlink: SiteHotlinkSpec,
}

#[derive(Debug, Serialize)]
pub struct HotlinkMutationResponse {
    pub operation: OperationResponse,
    pub hotlink: HotlinkResponse,
}

#[derive(Debug, Serialize)]
pub struct MaintenanceResponse {
    pub website_id: Uuid,
    pub maintenance: SiteMaintenanceSpec,
}

#[derive(Debug, Serialize)]
pub struct MaintenanceMutationResponse {
    pub operation: OperationResponse,
    pub maintenance: MaintenanceResponse,
}

#[derive(Debug, Serialize)]
pub struct SiteLogsResponse {
    pub website_id: Uuid,
    pub log_type: &'static str,
    pub path: String,
    pub exists: bool,
    pub lines: Vec<String>,
    pub returned_lines: usize,
}

// ---------------------------------------------------------------------------
// Request types
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct AddDomainRequest {
    pub domain: String,
    pub port: Option<u16>,
    pub wildcard: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDirectoryRequest {
    pub subdirectory: Option<String>,
    pub running_directory: Option<String>,
    pub anti_xss: Option<bool>,
    pub write_access_log: Option<bool>,
    pub session_isolation: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLimitAccessRequest {
    pub name: String,
    pub path: String,
    pub auth_user: String,
    /// Plaintext credential from the dialog; converted to `{SHA}<base64>` before
    /// entering job parameters and never stored or audited raw.
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct DeleteIdsRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRewriteRequest {
    pub rules: String,
    pub template: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SaveRewriteTemplateRequest {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDefaultDocumentsRequest {
    pub documents: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSslRequest {
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePhpRequest {
    /// `Some("")` / `Some("none")` disables PHP; `None` keeps the current version.
    pub php_version: Option<String>,
    pub session_isolation: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateWebServerRequest {
    pub webserver: WebServerEngine,
}

#[derive(Debug, Deserialize)]
pub struct UpdateGitRequest {
    pub repo_url: String,
    pub branch: Option<String>,
    pub run_composer: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct GitDeployRequest {
    pub repo_url: Option<String>,
    pub branch: Option<String>,
    pub run_composer: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateComposerRequest {
    pub no_dev: bool,
}

#[derive(Debug, Deserialize)]
pub struct ComposerInstallRequest {
    pub no_dev: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateRedirectRequest {
    pub source: String,
    pub target: String,
    pub redirect_type: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRedirectRequest {
    pub source: Option<String>,
    pub target: Option<String>,
    pub redirect_type: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRedirect404Request {
    pub target: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateReverseProxyRequest {
    pub name: String,
    pub proxy_dir: String,
    pub target_url: String,
    pub cache_enabled: Option<bool>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateReverseProxyRequest {
    pub name: Option<String>,
    pub proxy_dir: Option<String>,
    pub target_url: Option<String>,
    pub cache_enabled: Option<bool>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct SiteLogsQuery {
    #[serde(rename = "type")]
    pub log_type: Option<String>,
    pub lines: Option<usize>,
}

// ---------------------------------------------------------------------------
// Domain Manager
// ---------------------------------------------------------------------------

/// `GET /api/v1/websites/{website_id}/domains`
pub async fn list_domains(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<DomainsResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    let domains = load_domains(&state, &site).await?;
    Ok(Json(DomainsResponse {
        website_id,
        primary_domain: site.domain.clone(),
        domains: domain_records(&domains),
    }))
}

/// `POST /api/v1/websites/{website_id}/domains`
pub async fn add_domain(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<AddDomainRequest>,
) -> Result<Json<DomainMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let raw = req.domain.trim().trim_end_matches('.').to_ascii_lowercase();
    let wildcard = req.wildcard.unwrap_or(false) || raw.starts_with("*.");
    let port = req.port.unwrap_or(80);
    if parts
        .domains
        .iter()
        .any(|d| d.domain == raw && d.port == port)
    {
        return Err(ApiError::Conflict(format!(
            "Domain '{raw}:{port}' is already bound to this site."
        )));
    }

    let new_row = DomainRow {
        id: Uuid::new_v4(),
        domain: raw,
        port,
        wildcard,
        is_primary: false,
        created_at: Utc::now().to_rfc3339(),
    };
    parts.domains.push(new_row.clone());

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query(
        "INSERT INTO site_domains (id, website_id, domain, port, wildcard, is_primary, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
    )
    .bind(new_row.id.to_string())
    .bind(website_id.to_string())
    .bind(&new_row.domain)
    .bind(i64::from(new_row.port))
    .bind(i64::from(new_row.wildcard))
    .bind(&new_row.created_at)
    .execute(&state.db)
    .await?;

    let domains = load_domains(&state, &site).await?;
    Ok(Json(DomainMutationResponse {
        operation,
        domains: DomainsResponse {
            website_id,
            primary_domain: site.domain,
            domains: domain_records(&domains),
        },
    }))
}

/// `DELETE /api/v1/websites/{website_id}/domains/{domain_id}`
pub async fn delete_domain(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((website_id, domain_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<DomainMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let existing = parts
        .domains
        .iter()
        .find(|d| d.id == domain_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound("Domain not found for this site.".to_string()))?;
    if existing.is_primary {
        return Err(ApiError::BadRequest(
            "The primary domain is inoperable and cannot be removed.".to_string(),
        ));
    }
    parts.domains.retain(|d| d.id != domain_id);

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query("DELETE FROM site_domains WHERE id = ?1 AND website_id = ?2")
        .bind(domain_id.to_string())
        .bind(website_id.to_string())
        .execute(&state.db)
        .await?;

    let domains = load_domains(&state, &site).await?;
    Ok(Json(DomainMutationResponse {
        operation,
        domains: DomainsResponse {
            website_id,
            primary_domain: site.domain,
            domains: domain_records(&domains),
        },
    }))
}

// ---------------------------------------------------------------------------
// Directory
// ---------------------------------------------------------------------------

fn directory_response(site: &SiteCtx, settings: &SiteSettings) -> DirectoryResponse {
    let effective_document_root =
        if settings.subdirectory.is_empty() || settings.subdirectory == "/" {
            site.document_root.clone()
        } else {
            format!(
                "{}/{}",
                site.document_root.trim_end_matches('/'),
                settings.subdirectory
            )
        };
    DirectoryResponse {
        website_id: site.id,
        site_directory: site.document_root.clone(),
        subdirectory: settings.subdirectory.clone(),
        running_directory: settings.running_directory.clone(),
        effective_document_root,
        anti_xss: settings.anti_xss,
        write_access_log: settings.write_access_log,
        session_isolation: settings.session_isolation,
    }
}

/// `GET /api/v1/websites/{website_id}/directory`
pub async fn get_directory(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<DirectoryResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    let settings = load_settings(&state, website_id).await?;
    Ok(Json(directory_response(&site, &settings)))
}

/// `PUT /api/v1/websites/{website_id}/directory`
pub async fn update_directory(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateDirectoryRequest>,
) -> Result<Json<DirectoryMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    if let Some(sub) = req.subdirectory {
        parts.settings.subdirectory = normalize_optional_dir(&sub, "");
    }
    if let Some(run_dir) = req.running_directory {
        parts.settings.running_directory = normalize_optional_dir(&run_dir, "/");
    }
    if let Some(flag) = req.anti_xss {
        parts.settings.anti_xss = flag;
    }
    if let Some(flag) = req.write_access_log {
        parts.settings.write_access_log = flag;
    }
    if let Some(flag) = req.session_isolation {
        parts.settings.session_isolation = flag;
    }

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;
    persist_settings(&state, website_id, &parts.settings).await?;

    Ok(Json(DirectoryMutationResponse {
        operation,
        directory: directory_response(&site, &parts.settings),
    }))
}

// ---------------------------------------------------------------------------
// Limit Access
// ---------------------------------------------------------------------------

/// `GET /api/v1/websites/{website_id}/limit-access`
pub async fn list_limit_access(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<LimitAccessListResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    fetch_site(&state, website_id).await?;
    let entries = fetch_limit_access(&state, website_id).await?;
    Ok(Json(LimitAccessListResponse {
        website_id,
        entries: limit_access_records(&entries),
    }))
}

/// `POST /api/v1/websites/{website_id}/limit-access`
pub async fn create_limit_access(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<CreateLimitAccessRequest>,
) -> Result<Json<LimitAccessMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let name = req.name.trim().to_string();
    let password = req.password;
    if password.len() < 4 || password.len() > 128 {
        return Err(ApiError::BadRequest(
            "password must be 4..=128 characters.".to_string(),
        ));
    }
    if parts.limit_access.iter().any(|e| e.name == name) {
        return Err(ApiError::Conflict(format!(
            "A limit-access entry named '{name}' already exists."
        )));
    }

    let digest = Sha1::digest(password.as_bytes());
    let auth_hash = base64::engine::general_purpose::STANDARD.encode(digest);

    let new_row = LimitAccessRow {
        id: Uuid::new_v4(),
        name,
        path: req.path.trim().to_string(),
        auth_user: req.auth_user.trim().to_string(),
        auth_hash,
        created_at: Utc::now().to_rfc3339(),
    };
    parts.limit_access.push(new_row.clone());

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query(
        "INSERT INTO site_limit_access (id, website_id, name, path, auth_user, auth_hash, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(new_row.id.to_string())
    .bind(website_id.to_string())
    .bind(&new_row.name)
    .bind(&new_row.path)
    .bind(&new_row.auth_user)
    .bind(&new_row.auth_hash)
    .bind(&new_row.created_at)
    .execute(&state.db)
    .await?;

    let entries = fetch_limit_access(&state, website_id).await?;
    Ok(Json(LimitAccessMutationResponse {
        operation,
        entries: limit_access_records(&entries),
    }))
}

/// `DELETE /api/v1/websites/{website_id}/limit-access/{entry_id}`
pub async fn delete_limit_access(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((website_id, entry_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<LimitAccessMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    if !parts.limit_access.iter().any(|e| e.id == entry_id) {
        return Err(ApiError::NotFound(
            "Limit-access entry not found for this site.".to_string(),
        ));
    }
    parts.limit_access.retain(|e| e.id != entry_id);

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query("DELETE FROM site_limit_access WHERE id = ?1 AND website_id = ?2")
        .bind(entry_id.to_string())
        .bind(website_id.to_string())
        .execute(&state.db)
        .await?;

    let entries = fetch_limit_access(&state, website_id).await?;
    Ok(Json(LimitAccessMutationResponse {
        operation,
        entries: limit_access_records(&entries),
    }))
}

/// `POST /api/v1/websites/{website_id}/limit-access/delete`
pub async fn bulk_delete_limit_access(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<DeleteIdsRequest>,
) -> Result<Json<LimitAccessMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    if req.ids.is_empty() {
        return Err(ApiError::BadRequest(
            "Provide at least one entry id to delete.".to_string(),
        ));
    }
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;
    let before = parts.limit_access.len();
    parts.limit_access.retain(|e| !req.ids.contains(&e.id));
    if parts.limit_access.len() == before {
        return Err(ApiError::NotFound(
            "None of the provided limit-access entries exist for this site.".to_string(),
        ));
    }

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    for id in &req.ids {
        sqlx::query("DELETE FROM site_limit_access WHERE id = ?1 AND website_id = ?2")
            .bind(id.to_string())
            .bind(website_id.to_string())
            .execute(&state.db)
            .await?;
    }

    let entries = fetch_limit_access(&state, website_id).await?;
    Ok(Json(LimitAccessMutationResponse {
        operation,
        entries: limit_access_records(&entries),
    }))
}

// ---------------------------------------------------------------------------
// URL Rewrite
// ---------------------------------------------------------------------------

async fn load_rewrite_templates(state: &AppState) -> Result<Vec<RewriteTemplateRecord>, ApiError> {
    let rows = sqlx::query(
        "SELECT name, content, updated_at FROM site_rewrite_templates ORDER BY name ASC",
    )
    .fetch_all(&state.db)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(RewriteTemplateRecord {
            name: row.try_get("name")?,
            content: row.try_get("content")?,
            updated_at: row.try_get("updated_at")?,
        });
    }
    Ok(out)
}

async fn rewrite_response(state: &AppState, site: &SiteCtx) -> Result<RewriteResponse, ApiError> {
    let settings = load_settings(state, site.id).await?;
    let templates = load_rewrite_templates(state).await?;
    Ok(RewriteResponse {
        website_id: site.id,
        template: settings.rewrite_template,
        rules: settings.rewrite_rules,
        templates,
    })
}

/// `GET /api/v1/websites/{website_id}/rewrite`
pub async fn get_rewrite(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<RewriteResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    Ok(Json(rewrite_response(&state, &site).await?))
}

/// `PUT /api/v1/websites/{website_id}/rewrite`
pub async fn update_rewrite(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateRewriteRequest>,
) -> Result<Json<RewriteMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    parts.settings.rewrite_rules = req.rules;
    if let Some(tpl) = req.template {
        let trimmed = tpl.trim();
        if !trimmed.is_empty() {
            parts.settings.rewrite_template = trimmed.to_string();
        }
    }

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;
    persist_settings(&state, website_id, &parts.settings).await?;

    Ok(Json(RewriteMutationResponse {
        operation,
        rewrite: rewrite_response(&state, &site).await?,
    }))
}

/// `POST /api/v1/websites/{website_id}/rewrite/templates`
pub async fn save_rewrite_template(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<SaveRewriteTemplateRequest>,
) -> Result<Json<RewriteTemplateRecord>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let name = req.name.trim().to_string();
    validate_slug(&name, "template.name")?;

    let mut parts = load_parts(&state, &site).await?;
    parts.settings.rewrite_rules = req.content.clone();
    let probe = payload_from_parts(&site, &parts);
    validate_site_config_payload(&probe)?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO site_rewrite_templates (name, content, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(name) DO UPDATE SET content = excluded.content, updated_at = excluded.updated_at",
    )
    .bind(&name)
    .bind(&req.content)
    .bind(&now)
    .execute(&state.db)
    .await?;

    record_event(
        &state.db,
        &principal.username,
        Some(site.node.id),
        "website.rewrite_template.save",
        &serde_json::json!({ "website_id": website_id.to_string(), "name": name }),
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(RewriteTemplateRecord {
        name,
        content: req.content,
        updated_at: now,
    }))
}

// ---------------------------------------------------------------------------
// Default Document
// ---------------------------------------------------------------------------

/// `GET /api/v1/websites/{website_id}/default-documents`
pub async fn get_default_documents(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<DefaultDocumentsResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    fetch_site(&state, website_id).await?;
    let settings = load_settings(&state, website_id).await?;
    Ok(Json(DefaultDocumentsResponse {
        website_id,
        documents: settings.default_documents,
    }))
}

/// `PUT /api/v1/websites/{website_id}/default-documents`
pub async fn update_default_documents(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateDefaultDocumentsRequest>,
) -> Result<Json<DefaultDocumentsMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let documents: Vec<String> = req
        .documents
        .into_iter()
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .collect();
    parts.settings.default_documents = documents;

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;
    persist_settings(&state, website_id, &parts.settings).await?;

    Ok(Json(DefaultDocumentsMutationResponse {
        operation,
        documents: parts.settings.default_documents,
    }))
}

// ---------------------------------------------------------------------------
// Config preview
// ---------------------------------------------------------------------------

/// `GET /api/v1/websites/{website_id}/config`
pub async fn get_site_config(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<SiteConfigPreviewResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    let parts = load_parts(&state, &site).await?;
    let payload = payload_from_parts(&site, &parts);
    let content = render_site_vhost(site.webserver, &payload)
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    let config_path = match site.webserver {
        WebServerEngine::Nginx => format!("/etc/nginx/sites-enabled/{}.conf", site.domain),
        WebServerEngine::Apache => format!("/etc/apache2/sites-enabled/{}.conf", site.domain),
    };

    Ok(Json(SiteConfigPreviewResponse {
        website_id,
        webserver: webserver_to_str(site.webserver),
        config_path,
        content,
        managed_by_red_union: true,
        read_only: true,
        note: "Generated from the structured site tabs; edit domains, directory, rewrite, redirects, or proxies instead of raw config.",
    }))
}

// ---------------------------------------------------------------------------
// SSL (Let's Encrypt / ACME via certbot certonly)
// ---------------------------------------------------------------------------

/// Let's Encrypt certificates are renewable inside this window (days remaining).
const SSL_RENEWAL_WINDOW_DAYS: i64 = 30;

fn ssl_logical_paths(domain: &str) -> (String, String) {
    (
        format!("/etc/letsencrypt/live/{domain}/fullchain.pem"),
        format!("/etc/letsencrypt/live/{domain}/privkey.pem"),
    )
}

async fn set_site_ssl_flag(
    state: &AppState,
    website_id: Uuid,
    enabled: bool,
) -> Result<(), ApiError> {
    sqlx::query("UPDATE websites SET ssl_enabled = ?2 WHERE id = ?1")
        .bind(website_id.to_string())
        .bind(i64::from(enabled))
        .execute(&state.db)
        .await?;
    Ok(())
}

async fn fetch_job_summary(state: &AppState, job_id: Uuid) -> Result<JobSummary, ApiError> {
    let row = sqlx::query(
        "SELECT id, idempotency_key, node_id, operation, state, actor, created_at, completed_at, error_summary
         FROM jobs WHERE id = ?1 LIMIT 1",
    )
    .bind(job_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::Internal(format!("job '{job_id}' missing after dispatch")))?;

    let state_raw: String = row.try_get("state")?;
    let job_state = match state_raw.as_str() {
        "queued" => JobState::Queued,
        "dispatched" => JobState::Dispatched,
        "running" => JobState::Running,
        "succeeded" => JobState::Succeeded,
        "failed" => JobState::Failed,
        "waiting_retry" => JobState::WaitingRetry,
        "cancelled" => JobState::Cancelled,
        other => return Err(ApiError::Internal(format!("corrupt job state '{other}'"))),
    };
    let created_raw: String = row.try_get("created_at")?;
    let created_at = chrono::DateTime::parse_from_rfc3339(&created_raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|_| ApiError::Internal("corrupt job created_at in database".into()))?;
    let completed_at = match row.try_get::<Option<String>, _>("completed_at")? {
        Some(raw) => Some(
            chrono::DateTime::parse_from_rfc3339(&raw)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|_| ApiError::Internal("corrupt job completed_at in database".into()))?,
        ),
        None => None,
    };

    Ok(JobSummary {
        id: parse_uuid_field(&row, "id")?,
        idempotency_key: row.try_get("idempotency_key")?,
        node_id: parse_uuid_field(&row, "node_id")?,
        operation: row.try_get("operation")?,
        state: job_state,
        actor: row.try_get("actor")?,
        created_at,
        completed_at,
        error_summary: row.try_get("error_summary")?,
    })
}

fn ssl_status(site: &SiteCtx) -> SslStatusResponse {
    let (logical_cert, logical_key) = ssl_logical_paths(&site.domain);
    let enabled = site.ssl_enabled;

    if site.node.role == NodeRole::Master {
        let inspected = inspect_live_certificate(&letsencrypt_dir_from_env(), &site.domain);
        let present = inspected.is_usable();
        let now = Utc::now();
        let (not_before, not_after, days_remaining, covered_domains, expired) =
            match &inspected.info {
                Some(info) => {
                    let days = (info.not_after - now).num_days();
                    (
                        Some(info.not_before.to_rfc3339()),
                        Some(info.not_after.to_rfc3339()),
                        Some(days),
                        info.covered_domains.clone(),
                        info.not_after <= now,
                    )
                }
                None => (None, None, None, Vec::new(), false),
            };

        let status = if !enabled {
            "disabled"
        } else if !present {
            "pending"
        } else if expired {
            "expired"
        } else {
            "issued"
        };
        let renewable =
            present && (expired || days_remaining.unwrap_or(0) <= SSL_RENEWAL_WINDOW_DAYS);
        let note = match status {
            "issued" => {
                "Let's Encrypt certificate is present on this Master node and served over TLS."
                    .to_string()
            }
            "expired" => {
                "The Let's Encrypt certificate on this Master node has expired; renew it to restore trusted HTTPS."
                    .to_string()
            }
            "pending" => {
                if let Some(err) = &inspected.parse_error {
                    format!("SSL is enabled but the certificate file could not be parsed: {err}")
                } else if inspected.cert_file_present && !inspected.key_file_present {
                    "SSL is enabled but privkey.pem is missing next to fullchain.pem; issue or renew the certificate."
                        .to_string()
                } else {
                    "SSL is enabled but no Let's Encrypt certificate is on disk yet; issue one via POST /api/v1/websites/{website_id}/ssl."
                        .to_string()
                }
            }
            _ => {
                if present {
                    "SSL is disabled, but a certificate exists on disk; enable SSL via PUT /api/v1/websites/{website_id}/ssl {\"enabled\":true} to serve HTTPS."
                        .to_string()
                } else {
                    "No Let's Encrypt certificate is present. Request a free certificate via POST /api/v1/websites/{website_id}/ssl with an email."
                        .to_string()
                }
            }
        };
        let show_paths = enabled || present;
        SslStatusResponse {
            website_id: site.id,
            enabled,
            status,
            certificate_path: show_paths.then(|| logical_cert.clone()),
            key_path: show_paths.then(|| logical_key.clone()),
            issuer: (enabled || present).then_some("letsencrypt"),
            note,
            certificate_present: present,
            not_before,
            not_after,
            days_remaining,
            covered_domains,
            renewable,
        }
    } else {
        let status = if enabled { "pending" } else { "disabled" };
        let note = if enabled {
            format!(
                "Site is hosted on remote Worker '{}'; certificate disk state is not inspectable from the Master. Enablement is confirmed after the Worker reports website.issue_ssl succeeded.",
                site.node.hostname
            )
        } else {
            format!(
                "SSL is disabled. Certificate disk state on remote Worker '{}' is not inspectable from the Master.",
                site.node.hostname
            )
        };
        SslStatusResponse {
            website_id: site.id,
            enabled,
            status,
            certificate_path: enabled.then(|| logical_cert.clone()),
            key_path: enabled.then(|| logical_key.clone()),
            issuer: enabled.then_some("letsencrypt"),
            note,
            certificate_present: false,
            not_before: None,
            not_after: None,
            days_remaining: None,
            covered_domains: Vec::new(),
            renewable: enabled,
        }
    }
}

struct ResolvedCertDomains {
    domains: Vec<String>,
    skipped_wildcards: Vec<String>,
}

fn normalize_domain_input(raw: &str) -> String {
    raw.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// Resolves the SAN domain list for issuance/renewal.
///
/// - `None` (default): primary domain + all non-wildcard domains bound to the
///   primary domain's port. Wildcards are filtered out and reported.
/// - `Some(list)`: every entry must validate, must not be a wildcard (HTTP-01
///   cannot validate wildcards), and must already be bound to this site. The
///   primary domain is always included first (and used as Certbot `--cert-name`).
fn resolve_cert_domains(
    site: &SiteCtx,
    parts: &SiteParts,
    requested: Option<&[String]>,
) -> Result<ResolvedCertDomains, ApiError> {
    let primary = normalize_domain_input(&site.domain);
    let primary_port = parts
        .domains
        .iter()
        .find(|d| d.is_primary)
        .map(|d| d.port)
        .unwrap_or(80);

    let mut allowed: Vec<String> = vec![primary.clone()];
    let mut wildcards: Vec<String> = Vec::new();
    for row in &parts.domains {
        if row.is_primary {
            continue;
        }
        let normalized = normalize_domain_input(&row.domain);
        if row.wildcard || normalized.starts_with("*.") {
            if !wildcards.contains(&normalized) {
                wildcards.push(normalized);
            }
            continue;
        }
        if row.port != primary_port {
            continue;
        }
        if !allowed.contains(&normalized) {
            allowed.push(normalized);
        }
    }

    match requested {
        Some(list) => {
            if list.is_empty() {
                return Err(ApiError::BadRequest(
                    "domains must contain at least the primary domain".to_string(),
                ));
            }
            let mut domains: Vec<String> = Vec::new();
            for raw in list {
                let normalized = normalize_domain_input(raw);
                if normalized.starts_with("*.") {
                    return Err(ApiError::BadRequest(format!(
                        "Wildcard domain '{raw}' cannot be issued with Let's Encrypt HTTP-01 validation; wildcard certificates require DNS-01, which is not supported."
                    )));
                }
                validate_domain_name(&normalized)?;
                if !allowed.contains(&normalized) {
                    return Err(ApiError::BadRequest(format!(
                        "Domain '{normalized}' is not bound to this site on port {primary_port}; add it in Domain Manager first."
                    )));
                }
                if !domains.contains(&normalized) {
                    domains.push(normalized);
                }
            }
            if !domains.contains(&primary) {
                domains.insert(0, primary);
            }
            Ok(ResolvedCertDomains {
                domains,
                skipped_wildcards: Vec::new(),
            })
        }
        None => Ok(ResolvedCertDomains {
            domains: allowed,
            skipped_wildcards: wildcards,
        }),
    }
}

/// `GET /api/v1/websites/{website_id}/ssl`
pub async fn get_site_ssl(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<SslStatusResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    Ok(Json(ssl_status(&site)))
}

/// `POST /api/v1/websites/{website_id}/ssl` — Requests a free Let's Encrypt
/// certificate (multi-domain SAN via `certbot certonly`), then renders/reloads
/// the TLS virtual host and only marks SSL enabled after success.
pub async fn issue_site_ssl(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<IssueSiteSslRequest>,
) -> Result<Json<SslIssueResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let parts = load_parts(&state, &site).await?;

    let email = req.email.trim().to_string();
    validate_email(&email)?;
    let resolved = resolve_cert_domains(&site, &parts, req.domains.as_deref())?;

    let mut payload = payload_from_parts(&site, &parts);
    payload.ssl_enabled = true;
    let op = TypedOperation::WebsiteIssueSsl {
        domain: site.domain.clone(),
        domains: resolved.domains.clone(),
        email,
        webserver: site.webserver,
        config: Some(Box::new(payload)),
    };

    let response =
        run_typed_operation_sync(&state, &site.node, &principal.username, op, 300).await?;
    // Master-local: only enable the TLS flag after certbot + vhost reload succeeded.
    // Remote Agent: the stored job carries the TLS config; the flag is flipped when
    // the Worker reports `website.issue_ssl` succeeded (see agent::report_agent_job).
    if !response.queued {
        set_site_ssl_flag(&state, website_id, true).await?;
    }

    let job = fetch_job_summary(&state, response.job_id).await?;
    Ok(Json(SslIssueResponse {
        job,
        domains: resolved.domains,
        skipped_wildcards: resolved.skipped_wildcards,
    }))
}

/// `POST /api/v1/websites/{website_id}/ssl/renew` — Renews the site's Let's Encrypt
/// certificate (same lineage name = primary domain, current SAN list with
/// `--expand --force-renewal`) and re-renders/reloads the virtual host.
pub async fn renew_site_ssl(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<RenewSiteSslRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let parts = load_parts(&state, &site).await?;

    let email = match req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty())
    {
        Some(email) => {
            validate_email(email)?;
            Some(email.to_string())
        }
        None => None,
    };
    let resolved = resolve_cert_domains(&site, &parts, req.domains.as_deref())?;

    let mut payload = payload_from_parts(&site, &parts);
    payload.ssl_enabled = site.ssl_enabled;
    let op = TypedOperation::WebsiteRenewSsl {
        domain: site.domain.clone(),
        domains: resolved.domains,
        email,
        webserver: Some(site.webserver),
        config: Some(Box::new(payload)),
    };

    let response =
        run_typed_operation_sync(&state, &site.node, &principal.username, op, 300).await?;
    Ok(Json(response))
}

/// `PUT /api/v1/websites/{website_id}/ssl` — Toggles whether the rendered vhost
/// serves TLS. `enabled:true` requires a valid non-expired certificate on disk
/// (Master-local); `enabled:false` re-renders without TLS and keeps the cert files.
pub async fn update_site_ssl(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateSslRequest>,
) -> Result<Json<SslMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let parts = load_parts(&state, &site).await?;

    if req.enabled {
        match site.node.role {
            NodeRole::Master => {
                let inspected = inspect_live_certificate(&letsencrypt_dir_from_env(), &site.domain);
                if !inspected.is_usable() {
                    let reason = inspected.parse_error.as_deref().unwrap_or(
                        "fullchain.pem and privkey.pem were not found under /etc/letsencrypt/live/",
                    );
                    return Err(ApiError::Conflict(format!(
                        "No valid Let's Encrypt certificate is present for '{}' ({reason}). Issue a free certificate first via POST /api/v1/websites/{website_id}/ssl.",
                        site.domain
                    )));
                }
                if let Some(info) = &inspected.info {
                    if info.not_after <= Utc::now() {
                        return Err(ApiError::Conflict(format!(
                            "The Let's Encrypt certificate for '{}' expired at {}. Renew it first via POST /api/v1/websites/{website_id}/ssl/renew.",
                            site.domain,
                            info.not_after.to_rfc3339()
                        )));
                    }
                }
            }
            NodeRole::Agent => {
                if !site.ssl_enabled {
                    return Err(ApiError::Conflict(format!(
                        "Certificate presence cannot be verified on remote Worker '{}'. Issue a free certificate via POST /api/v1/websites/{website_id}/ssl; SSL is enabled automatically once the Worker reports success.",
                        site.node.hostname
                    )));
                }
            }
        }
    }

    let mut payload = payload_from_parts(&site, &parts);
    payload.ssl_enabled = req.enabled;
    let op = TypedOperation::WebsiteSyncConfig {
        config: Box::new(payload),
    };
    let operation =
        run_typed_operation_sync(&state, &site.node, &principal.username, op, 180).await?;
    set_site_ssl_flag(&state, website_id, req.enabled).await?;

    let updated_site = SiteCtx {
        ssl_enabled: req.enabled,
        ..site
    };
    Ok(Json(SslMutationResponse {
        operation,
        ssl: ssl_status(&updated_site),
    }))
}

// ---------------------------------------------------------------------------
// PHP version
// ---------------------------------------------------------------------------

fn php_status(site: &SiteCtx, session_isolation: bool) -> PhpStatusResponse {
    PhpStatusResponse {
        website_id: site.id,
        php_version: site.php_version.clone(),
        fpm_socket: site.fpm_socket.clone(),
        session_isolation,
        available_versions: SUPPORTED_PHP_VERSIONS.to_vec(),
    }
}

/// `GET /api/v1/websites/{website_id}/php`
pub async fn get_site_php(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<PhpStatusResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    let settings = load_settings(&state, website_id).await?;
    Ok(Json(php_status(&site, settings.session_isolation)))
}

/// `PUT /api/v1/websites/{website_id}/php`
pub async fn update_site_php(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdatePhpRequest>,
) -> Result<Json<PhpMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let mut new_php = site.php_version.clone();
    if let Some(raw) = req.php_version {
        let trimmed = raw.trim().to_ascii_lowercase();
        if trimmed.is_empty() || trimmed == "none" || trimmed == "static" {
            new_php = None;
        } else {
            validate_php_version(&trimmed)?;
            new_php = Some(trimmed);
        }
    }
    if let Some(flag) = req.session_isolation {
        parts.settings.session_isolation = flag;
    }

    let previous_php = site.php_version.clone();
    let new_socket = fpm_socket_for(&site.site_slug, new_php.as_deref());
    let mut payload = payload_from_parts(&site, &parts);
    payload.php_version = new_php.clone();
    payload.previous_php_version = previous_php.clone();
    let op = TypedOperation::WebsiteSyncConfig {
        config: Box::new(payload),
    };
    let operation =
        run_typed_operation_sync(&state, &site.node, &principal.username, op, 180).await?;

    sqlx::query("UPDATE websites SET php_version = ?2, fpm_socket = ?3 WHERE id = ?1")
        .bind(website_id.to_string())
        .bind(&new_php)
        .bind(&new_socket)
        .execute(&state.db)
        .await?;
    persist_settings(&state, website_id, &parts.settings).await?;

    let updated_site = SiteCtx {
        php_version: new_php,
        fpm_socket: new_socket,
        ..site
    };
    Ok(Json(PhpMutationResponse {
        operation,
        php: php_status(&updated_site, parts.settings.session_isolation),
    }))
}

// ---------------------------------------------------------------------------
// Web Server
// ---------------------------------------------------------------------------

fn webserver_status(site: &SiteCtx) -> WebServerStatusResponse {
    WebServerStatusResponse {
        website_id: site.id,
        webserver: webserver_to_str(site.webserver),
        available_webservers: vec!["nginx", "apache"],
    }
}

/// `GET /api/v1/websites/{website_id}/webserver`
pub async fn get_site_webserver(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<WebServerStatusResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    Ok(Json(webserver_status(&site)))
}

/// `PUT /api/v1/websites/{website_id}/webserver`
pub async fn update_site_webserver(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateWebServerRequest>,
) -> Result<Json<WebServerMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let parts = load_parts(&state, &site).await?;

    let previous = site.webserver;
    let mut payload = payload_from_parts(&site, &parts);
    payload.webserver = req.webserver;
    payload.previous_webserver = Some(previous);
    let op = TypedOperation::WebsiteSyncConfig {
        config: Box::new(payload),
    };
    let operation =
        run_typed_operation_sync(&state, &site.node, &principal.username, op, 180).await?;

    sqlx::query("UPDATE websites SET webserver = ?2 WHERE id = ?1")
        .bind(website_id.to_string())
        .bind(webserver_to_str(req.webserver))
        .execute(&state.db)
        .await?;

    let updated_site = SiteCtx {
        webserver: req.webserver,
        ..site
    };
    Ok(Json(WebServerMutationResponse {
        operation,
        webserver: webserver_status(&updated_site),
    }))
}

// ---------------------------------------------------------------------------
// Git Manager
// ---------------------------------------------------------------------------

fn git_config_response(site: &SiteCtx, settings: &SiteSettings) -> GitConfigResponse {
    GitConfigResponse {
        website_id: site.id,
        repo_url: settings.git_repo_url.clone(),
        branch: settings.git_branch.clone(),
        run_composer: settings.git_run_composer,
        supports_branch_listing: false,
        note: "Stores deployment config and runs allowlisted `git.deploy`. GitHub OAuth and remote branch listing are not implemented; provide branch name manually.",
    }
}

/// `GET /api/v1/websites/{website_id}/git`
pub async fn get_site_git(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<GitConfigResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    let settings = load_settings(&state, website_id).await?;
    Ok(Json(git_config_response(&site, &settings)))
}

/// `PUT /api/v1/websites/{website_id}/git`
pub async fn update_site_git(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateGitRequest>,
) -> Result<Json<GitConfigMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut settings = load_settings(&state, website_id).await?;

    let repo_url = req.repo_url.trim().to_string();
    let branch = req
        .branch
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| settings.git_branch.clone());
    let run_composer = req.run_composer.unwrap_or(settings.git_run_composer);

    let op = TypedOperation::GitDeploy {
        site_slug: site.site_slug.clone(),
        repo_url: repo_url.clone(),
        branch: branch.clone(),
        run_composer,
    };
    op.validate()?;

    settings.git_repo_url = repo_url;
    settings.git_branch = branch;
    settings.git_run_composer = run_composer;
    persist_settings(&state, website_id, &settings).await?;

    record_event(
        &state.db,
        &principal.username,
        Some(site.node.id),
        "website.git_config.save",
        &serde_json::json!({ "website_id": website_id.to_string() }),
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(GitConfigMutationResponse {
        git: git_config_response(&site, &settings),
    }))
}

/// `POST /api/v1/websites/{website_id}/git/deploy`
pub async fn deploy_site_git(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<GitDeployRequest>,
) -> Result<Json<GitDeployResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut settings = load_settings(&state, website_id).await?;

    let repo_url = req
        .repo_url
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| settings.git_repo_url.clone());
    if repo_url.is_empty() {
        return Err(ApiError::BadRequest(
            "Git repository URL is not configured for this site.".to_string(),
        ));
    }
    let branch = req
        .branch
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| settings.git_branch.clone());
    let run_composer = req.run_composer.unwrap_or(settings.git_run_composer);

    let op = TypedOperation::GitDeploy {
        site_slug: site.site_slug.clone(),
        repo_url: repo_url.clone(),
        branch: branch.clone(),
        run_composer,
    };
    let operation =
        run_typed_operation_sync(&state, &site.node, &principal.username, op, 300).await?;

    settings.git_repo_url = repo_url;
    settings.git_branch = branch;
    settings.git_run_composer = run_composer;
    persist_settings(&state, website_id, &settings).await?;

    Ok(Json(GitDeployResponse {
        operation,
        git: git_config_response(&site, &settings),
    }))
}

// ---------------------------------------------------------------------------
// Composer
// ---------------------------------------------------------------------------

fn composer_config(site: &SiteCtx, no_dev: bool) -> ComposerConfigResponse {
    ComposerConfigResponse {
        website_id: site.id,
        php_version: site.php_version.clone(),
        document_root: site.document_root.clone(),
        no_dev,
        supports_execute: true,
        note: "Executes allowlisted `composer install --no-interaction` in the site document root. Composer must already be installed on the target node.",
    }
}

/// `GET /api/v1/websites/{website_id}/composer`
pub async fn get_site_composer(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<ComposerConfigResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    let settings = load_settings(&state, website_id).await?;
    Ok(Json(composer_config(&site, settings.composer_no_dev)))
}

/// `PUT /api/v1/websites/{website_id}/composer`
pub async fn update_site_composer(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateComposerRequest>,
) -> Result<Json<ComposerMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut settings = load_settings(&state, website_id).await?;
    settings.composer_no_dev = req.no_dev;
    persist_settings(&state, website_id, &settings).await?;
    Ok(Json(ComposerMutationResponse {
        operation: None,
        composer: composer_config(&site, settings.composer_no_dev),
    }))
}

/// `POST /api/v1/websites/{website_id}/composer/install`
pub async fn install_site_composer(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<ComposerInstallRequest>,
) -> Result<Json<ComposerMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut settings = load_settings(&state, website_id).await?;
    let no_dev = req.no_dev.unwrap_or(settings.composer_no_dev);

    let op = TypedOperation::WebsiteComposerInstall {
        site_slug: site.site_slug.clone(),
        no_dev,
    };
    let operation =
        run_typed_operation_sync(&state, &site.node, &principal.username, op, 300).await?;

    settings.composer_no_dev = no_dev;
    persist_settings(&state, website_id, &settings).await?;

    Ok(Json(ComposerMutationResponse {
        operation: Some(operation),
        composer: composer_config(&site, no_dev),
    }))
}

// ---------------------------------------------------------------------------
// Redirect
// ---------------------------------------------------------------------------

async fn redirects_response(
    state: &AppState,
    site: &SiteCtx,
) -> Result<RedirectsResponse, ApiError> {
    let settings = load_settings(state, site.id).await?;
    let rows = fetch_redirects(state, site.id).await?;
    Ok(RedirectsResponse {
        website_id: site.id,
        redirects: redirect_records(&rows),
        redirect_404: settings.redirect_404,
    })
}

/// `GET /api/v1/websites/{website_id}/redirects`
pub async fn list_redirects(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<RedirectsResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    Ok(Json(redirects_response(&state, &site).await?))
}

/// `POST /api/v1/websites/{website_id}/redirects`
pub async fn create_redirect(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<CreateRedirectRequest>,
) -> Result<Json<RedirectMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let new_row = RedirectRow {
        id: Uuid::new_v4(),
        source: req.source.trim().to_string(),
        target: req.target.trim().to_string(),
        redirect_type: req.redirect_type.unwrap_or_else(|| "301".to_string()),
        enabled: req.enabled.unwrap_or(true),
        created_at: Utc::now().to_rfc3339(),
    };
    parts.redirects.push(new_row.clone());

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query(
        "INSERT INTO site_redirects (id, website_id, source, target, redirect_type, enabled, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(new_row.id.to_string())
    .bind(website_id.to_string())
    .bind(&new_row.source)
    .bind(&new_row.target)
    .bind(&new_row.redirect_type)
    .bind(i64::from(new_row.enabled))
    .bind(&new_row.created_at)
    .execute(&state.db)
    .await?;

    Ok(Json(RedirectMutationResponse {
        operation,
        redirects: redirects_response(&state, &site).await?,
    }))
}

/// `PUT /api/v1/websites/{website_id}/redirects/404`
pub async fn update_redirect_404(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<UpdateRedirect404Request>,
) -> Result<Json<RedirectMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;
    parts.settings.redirect_404 = req.target.trim().to_string();

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;
    persist_settings(&state, website_id, &parts.settings).await?;

    Ok(Json(RedirectMutationResponse {
        operation,
        redirects: redirects_response(&state, &site).await?,
    }))
}

/// `PUT /api/v1/websites/{website_id}/redirects/{redirect_id}`
pub async fn update_redirect(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((website_id, redirect_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateRedirectRequest>,
) -> Result<Json<RedirectMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let existing = parts
        .redirects
        .iter_mut()
        .find(|r| r.id == redirect_id)
        .ok_or_else(|| ApiError::NotFound("Redirect not found for this site.".to_string()))?;
    if let Some(source) = req.source {
        existing.source = source.trim().to_string();
    }
    if let Some(target) = req.target {
        existing.target = target.trim().to_string();
    }
    if let Some(kind) = req.redirect_type {
        existing.redirect_type = kind;
    }
    if let Some(enabled) = req.enabled {
        existing.enabled = enabled;
    }
    let updated = existing.clone();

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query(
        "UPDATE site_redirects SET source = ?3, target = ?4, redirect_type = ?5, enabled = ?6
         WHERE id = ?1 AND website_id = ?2",
    )
    .bind(redirect_id.to_string())
    .bind(website_id.to_string())
    .bind(&updated.source)
    .bind(&updated.target)
    .bind(&updated.redirect_type)
    .bind(i64::from(updated.enabled))
    .execute(&state.db)
    .await?;

    Ok(Json(RedirectMutationResponse {
        operation,
        redirects: redirects_response(&state, &site).await?,
    }))
}

/// `DELETE /api/v1/websites/{website_id}/redirects/{redirect_id}`
pub async fn delete_redirect(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((website_id, redirect_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<RedirectMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    if !parts.redirects.iter().any(|r| r.id == redirect_id) {
        return Err(ApiError::NotFound(
            "Redirect not found for this site.".to_string(),
        ));
    }
    parts.redirects.retain(|r| r.id != redirect_id);

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query("DELETE FROM site_redirects WHERE id = ?1 AND website_id = ?2")
        .bind(redirect_id.to_string())
        .bind(website_id.to_string())
        .execute(&state.db)
        .await?;

    Ok(Json(RedirectMutationResponse {
        operation,
        redirects: redirects_response(&state, &site).await?,
    }))
}

// ---------------------------------------------------------------------------
// Reverse Proxy
// ---------------------------------------------------------------------------

async fn proxies_response(
    state: &AppState,
    site: &SiteCtx,
) -> Result<ReverseProxiesResponse, ApiError> {
    let rows = fetch_reverse_proxies(state, site.id).await?;
    Ok(ReverseProxiesResponse {
        website_id: site.id,
        proxies: reverse_proxy_records(&rows),
    })
}

/// `GET /api/v1/websites/{website_id}/reverse-proxies`
pub async fn list_reverse_proxies(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<ReverseProxiesResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let site = fetch_site(&state, website_id).await?;
    Ok(Json(proxies_response(&state, &site).await?))
}

/// `POST /api/v1/websites/{website_id}/reverse-proxies`
pub async fn create_reverse_proxy(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<CreateReverseProxyRequest>,
) -> Result<Json<ReverseProxyMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let name = req.name.trim().to_string();
    if parts.proxies.iter().any(|p| p.name == name) {
        return Err(ApiError::Conflict(format!(
            "A reverse proxy named '{name}' already exists."
        )));
    }
    let new_row = ReverseProxyRow {
        id: Uuid::new_v4(),
        name,
        proxy_dir: req.proxy_dir.trim().to_string(),
        target_url: req.target_url.trim().to_string(),
        cache_enabled: req.cache_enabled.unwrap_or(false),
        enabled: req.enabled.unwrap_or(true),
        created_at: Utc::now().to_rfc3339(),
    };
    parts.proxies.push(new_row.clone());

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query(
        "INSERT INTO site_reverse_proxies (id, website_id, name, proxy_dir, target_url, cache_enabled, enabled, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(new_row.id.to_string())
    .bind(website_id.to_string())
    .bind(&new_row.name)
    .bind(&new_row.proxy_dir)
    .bind(&new_row.target_url)
    .bind(i64::from(new_row.cache_enabled))
    .bind(i64::from(new_row.enabled))
    .bind(&new_row.created_at)
    .execute(&state.db)
    .await?;

    Ok(Json(ReverseProxyMutationResponse {
        operation,
        proxies: proxies_response(&state, &site).await?,
    }))
}

/// `PUT /api/v1/websites/{website_id}/reverse-proxies/{proxy_id}`
pub async fn update_reverse_proxy(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((website_id, proxy_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateReverseProxyRequest>,
) -> Result<Json<ReverseProxyMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    if let Some(name) = req.name.as_ref() {
        let trimmed = name.trim();
        if parts
            .proxies
            .iter()
            .any(|p| p.id != proxy_id && p.name == trimmed)
        {
            return Err(ApiError::Conflict(format!(
                "A reverse proxy named '{trimmed}' already exists."
            )));
        }
    }

    let existing = parts
        .proxies
        .iter_mut()
        .find(|p| p.id == proxy_id)
        .ok_or_else(|| ApiError::NotFound("Reverse proxy not found for this site.".to_string()))?;
    if let Some(name) = req.name {
        existing.name = name.trim().to_string();
    }
    if let Some(dir) = req.proxy_dir {
        existing.proxy_dir = dir.trim().to_string();
    }
    if let Some(target) = req.target_url {
        existing.target_url = target.trim().to_string();
    }
    if let Some(cache) = req.cache_enabled {
        existing.cache_enabled = cache;
    }
    if let Some(enabled) = req.enabled {
        existing.enabled = enabled;
    }
    let updated = existing.clone();

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query(
        "UPDATE site_reverse_proxies
         SET name = ?3, proxy_dir = ?4, target_url = ?5, cache_enabled = ?6, enabled = ?7
         WHERE id = ?1 AND website_id = ?2",
    )
    .bind(proxy_id.to_string())
    .bind(website_id.to_string())
    .bind(&updated.name)
    .bind(&updated.proxy_dir)
    .bind(&updated.target_url)
    .bind(i64::from(updated.cache_enabled))
    .bind(i64::from(updated.enabled))
    .execute(&state.db)
    .await?;

    Ok(Json(ReverseProxyMutationResponse {
        operation,
        proxies: proxies_response(&state, &site).await?,
    }))
}

/// `DELETE /api/v1/websites/{website_id}/reverse-proxies/{proxy_id}`
pub async fn delete_reverse_proxy(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((website_id, proxy_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<ReverseProxyMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    if !parts.proxies.iter().any(|p| p.id == proxy_id) {
        return Err(ApiError::NotFound(
            "Reverse proxy not found for this site.".to_string(),
        ));
    }
    parts.proxies.retain(|p| p.id != proxy_id);

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;

    sqlx::query("DELETE FROM site_reverse_proxies WHERE id = ?1 AND website_id = ?2")
        .bind(proxy_id.to_string())
        .bind(website_id.to_string())
        .execute(&state.db)
        .await?;

    Ok(Json(ReverseProxyMutationResponse {
        operation,
        proxies: proxies_response(&state, &site).await?,
    }))
}

// ---------------------------------------------------------------------------
// Hotlink Protection
// ---------------------------------------------------------------------------

/// `GET /api/v1/websites/{website_id}/hotlink`
pub async fn get_hotlink(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<HotlinkResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    fetch_site(&state, website_id).await?;
    let settings = load_settings(&state, website_id).await?;
    Ok(Json(HotlinkResponse {
        website_id,
        hotlink: settings.hotlink,
    }))
}

/// `PUT /api/v1/websites/{website_id}/hotlink`
pub async fn update_hotlink(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<SiteHotlinkSpec>,
) -> Result<Json<HotlinkMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;

    let mut suffixes: Vec<String> = Vec::new();
    for raw in req.suffixes {
        let cleaned = raw.trim().trim_start_matches('.').to_ascii_lowercase();
        if !cleaned.is_empty() && !suffixes.contains(&cleaned) {
            suffixes.push(cleaned);
        }
    }
    let access_domains: Vec<String> = req
        .access_domains
        .into_iter()
        .map(|d| d.trim().trim_end_matches('.').to_ascii_lowercase())
        .filter(|d| !d.is_empty())
        .collect();

    parts.settings.hotlink = SiteHotlinkSpec {
        enabled: req.enabled,
        suffixes,
        allow_empty_referer: req.allow_empty_referer,
        access_domains,
        response: req.response,
    };

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;
    persist_settings(&state, website_id, &parts.settings).await?;

    Ok(Json(HotlinkMutationResponse {
        operation,
        hotlink: HotlinkResponse {
            website_id,
            hotlink: parts.settings.hotlink,
        },
    }))
}

// ---------------------------------------------------------------------------
// Maintenance Mode
// ---------------------------------------------------------------------------

/// `GET /api/v1/websites/{website_id}/maintenance`
pub async fn get_maintenance(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<MaintenanceResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    fetch_site(&state, website_id).await?;
    let settings = load_settings(&state, website_id).await?;
    Ok(Json(MaintenanceResponse {
        website_id,
        maintenance: settings.maintenance,
    }))
}

/// `PUT /api/v1/websites/{website_id}/maintenance`
pub async fn update_maintenance(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<SiteMaintenanceSpec>,
) -> Result<Json<MaintenanceMutationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_site(&state, website_id).await?;
    let mut parts = load_parts(&state, &site).await?;
    parts.settings.maintenance = req;

    let operation =
        apply_site_parts(&state, &site, &principal.username, &parts, None, None).await?;
    persist_settings(&state, website_id, &parts.settings).await?;

    Ok(Json(MaintenanceMutationResponse {
        operation,
        maintenance: MaintenanceResponse {
            website_id,
            maintenance: parts.settings.maintenance,
        },
    }))
}

// ---------------------------------------------------------------------------
// Response Log
// ---------------------------------------------------------------------------

fn www_root() -> PathBuf {
    std::env::var("RED_UNION_WWW_ROOT")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/var/www/red-union"))
}

fn read_tail_lines(
    path: &std::path::Path,
    max_lines: usize,
) -> Result<(bool, Vec<String>), ApiError> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok((false, Vec::new())),
        Err(err) => {
            tracing::error!(error = %err, "failed to stat log file");
            return Err(ApiError::Internal(
                "Failed to read the requested log file.".to_string(),
            ));
        }
    };
    if !meta.is_file() {
        return Ok((false, Vec::new()));
    }

    let file_len = meta.len();
    let mut file = File::open(path).map_err(|err| {
        tracing::error!(error = %err, "failed to open log file");
        ApiError::Internal("Failed to read the requested log file.".to_string())
    })?;

    let truncated_head = file_len > MAX_LOG_TAIL_BYTES;
    if truncated_head {
        let seek_to = file_len - MAX_LOG_TAIL_BYTES;
        file.seek(SeekFrom::Start(seek_to)).map_err(|err| {
            tracing::error!(error = %err, "failed to seek log file");
            ApiError::Internal("Failed to read the requested log file.".to_string())
        })?;
    }

    let mut buf = Vec::new();
    file.read_to_end(&mut buf).map_err(|err| {
        tracing::error!(error = %err, "failed to read log file");
        ApiError::Internal("Failed to read the requested log file.".to_string())
    })?;

    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if truncated_head && !lines.is_empty() {
        lines.remove(0);
    }
    if lines.len() > max_lines {
        let skip = lines.len() - max_lines;
        lines.drain(0..skip);
    }
    Ok((true, lines))
}

/// `GET /api/v1/websites/{website_id}/logs?type=access|error&lines=100`
pub async fn get_site_logs(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Query(query): Query<SiteLogsQuery>,
) -> Result<Json<SiteLogsResponse>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let site = fetch_site(&state, website_id).await?;
    if !matches!(site.node.role, NodeRole::Master) {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Live log tailing is only available on the Master node; site '{}' runs on Worker '{}'.",
            site.site_slug, site.node.hostname
        )));
    }

    let log_type = match query.log_type.as_deref().unwrap_or("access") {
        "access" => "access",
        "error" => "error",
        other => {
            return Err(ApiError::BadRequest(format!(
                "Unsupported log type '{other}'; expected 'access' or 'error'."
            )))
        }
    };
    let max_lines = query.lines.unwrap_or(100).clamp(1, 2000);

    let log_dir = www_root().join(&site.site_slug).join("logs");
    let file_name = if log_type == "access" {
        format!("{}.log", site.domain)
    } else {
        format!("{}.error.log", site.domain)
    };
    let log_path = log_dir.join(file_name);

    let (exists, lines) = read_tail_lines(&log_path, max_lines)?;
    let returned_lines = lines.len();

    record_event(
        &state.db,
        &principal.username,
        Some(site.node.id),
        "website.logs.read",
        &serde_json::json!({
            "website_id": website_id.to_string(),
            "log_type": log_type,
            "lines": max_lines,
        }),
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(SiteLogsResponse {
        website_id,
        log_type,
        path: log_path.to_string_lossy().replace('\\', "/"),
        exists,
        lines,
        returned_lines,
    }))
}
