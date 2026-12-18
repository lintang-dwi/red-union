//! Structured site-modification rendering and safe application (domain manager,
//! directory settings, limit access, rewrites, redirects, reverse proxy, hotlink,
//! maintenance mode, PHP version and web-server switching).

use std::path::{Path, PathBuf};

use red_union_operation_executor::CommandRunner;
use red_union_operation_registry::{
    validate_site_config_payload, RegistryError, ServiceAction, SiteConfigPayload,
    SiteMaintenanceSpec, WebServerEngine,
};
use red_union_php_manager::manage_php_fpm_service;
use red_union_system_adapter::{restore_backup, write_with_backup, SystemAdapterError};
use red_union_webserver_manager::{
    apply_config_safely, detect_ownership, manage_service, ServerBlockOwnership, WebServerError,
};

use crate::{render_php_fpm_pool, ProvisioningError, ProvisioningRoots, SiteIsolationSpec};

fn io_err(err: std::io::Error) -> ProvisioningError {
    ProvisioningError::System(SystemAdapterError::Io(err))
}

/// Allowlisted directory holding generated `htpasswd` files for limit-access entries.
pub const RED_UNION_AUTH_DIR: &str = "/etc/nginx/red-union-auth";

/// Returns the htpasswd auth directory, overridable via `RED_UNION_AUTH_DIR`.
#[must_use]
pub fn auth_dir_from_env() -> std::path::PathBuf {
    std::env::var("RED_UNION_AUTH_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(RED_UNION_AUTH_DIR))
}

fn effective_document_root(cfg: &SiteConfigPayload) -> String {
    let base = cfg.document_root.trim_end_matches('/');
    let sub = cfg.subdirectory.trim().trim_matches('/');
    if sub.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{sub}")
    }
}

fn validate_docroot_ownership(cfg: &SiteConfigPayload) -> Result<(), ProvisioningError> {
    let expected = format!("/var/www/red-union/{}/", cfg.site_slug);
    if !cfg.document_root.starts_with(&expected) || cfg.document_root.contains("..") {
        return Err(ProvisioningError::Validation(
            RegistryError::InvalidParameters(
                "document_root must live inside the site's own directory".into(),
            ),
        ));
    }
    Ok(())
}

fn php_socket(cfg: &SiteConfigPayload) -> Option<String> {
    cfg.php_version
        .as_deref()
        .map(|ver| format!("/run/php/php{ver}-fpm-{}.sock", cfg.site_slug))
}

fn htpasswd_file(auth_dir: &str, cfg: &SiteConfigPayload, entry_name: &str) -> String {
    format!(
        "{}/{}-{}.htpasswd",
        auth_dir.trim_end_matches('/'),
        cfg.site_slug,
        entry_name
    )
}

/// Renders the read-only Nginx/Apache preview of a site configuration using production paths.
pub fn render_site_vhost(
    engine: WebServerEngine,
    cfg: &SiteConfigPayload,
) -> Result<String, ProvisioningError> {
    let site_root = format!("/var/www/red-union/{}", cfg.site_slug);
    render_site_vhost_with_paths(engine, cfg, &site_root, RED_UNION_AUTH_DIR)
}

/// Renders a site vhost using explicit `site_root` and `auth_dir` paths.
pub fn render_site_vhost_with_paths(
    engine: WebServerEngine,
    cfg: &SiteConfigPayload,
    site_root: &str,
    auth_dir: &str,
) -> Result<String, ProvisioningError> {
    validate_site_config_payload(cfg)?;
    validate_docroot_ownership(cfg)?;
    match engine {
        WebServerEngine::Nginx => Ok(render_site_nginx_vhost(cfg, site_root, auth_dir)),
        WebServerEngine::Apache => Ok(render_site_apache_vhost(cfg, site_root, auth_dir)),
    }
}

fn render_site_nginx_vhost(cfg: &SiteConfigPayload, site_root: &str, auth_dir: &str) -> String {
    let root = effective_document_root(cfg);
    let primary_port = cfg
        .domains
        .iter()
        .find(|d| d.domain == cfg.primary_domain && !d.wildcard)
        .map(|d| d.port)
        .unwrap_or(80);

    let mut server_names: Vec<String> = cfg
        .domains
        .iter()
        .filter(|d| d.port == primary_port)
        .map(|d| d.domain.clone())
        .collect();
    if server_names.is_empty() {
        server_names.push(cfg.primary_domain.clone());
    }

    let mut out = String::new();
    out.push_str("# Managed by Red Union\n");
    out.push_str(&format!(
        "# Site: {} ({})\n\n",
        cfg.primary_domain, cfg.site_slug
    ));

    // Extra domains bound to non-primary ports redirect to the primary host.
    let mut extra_ports: Vec<u16> = cfg
        .domains
        .iter()
        .filter(|d| d.port != primary_port)
        .map(|d| d.port)
        .collect();
    extra_ports.sort_unstable();
    extra_ports.dedup();
    for port in extra_ports {
        let names: Vec<&str> = cfg
            .domains
            .iter()
            .filter(|d| d.port == port)
            .map(|d| d.domain.as_str())
            .collect();
        out.push_str(&format!(
            "server {{\n    listen {port};\n    listen [::]:{port};\n    server_name {};\n    return 301 $scheme://{} $request_uri;\n}}\n\n",
            names.join(" "),
            cfg.primary_domain
        ));
    }

    out.push_str("server {\n");
    if primary_port != 443 {
        out.push_str(&format!(
            "    listen {primary_port};\n    listen [::]:{primary_port};\n"
        ));
    }
    if cfg.ssl_enabled {
        out.push_str("    listen 443 ssl;\n    listen [::]:443 ssl;\n");
        out.push_str(&format!(
            "    ssl_certificate /etc/letsencrypt/live/{}/fullchain.pem;\n    ssl_certificate_key /etc/letsencrypt/live/{}/privkey.pem;\n",
            cfg.primary_domain, cfg.primary_domain
        ));
    }
    out.push_str(&format!("    server_name {};\n", server_names.join(" ")));
    out.push_str(&format!("    root {root};\n"));
    if !cfg.index_files.is_empty() {
        out.push_str(&format!("    index {};\n", cfg.index_files.join(" ")));
    }
    out.push('\n');

    let logs_dir = format!("{}/logs", site_root.trim_end_matches('/'));
    if cfg.write_access_log {
        out.push_str(&format!(
            "    access_log {logs_dir}/{}.log;\n",
            cfg.primary_domain
        ));
    } else {
        out.push_str("    access_log off;\n");
    }
    out.push_str(&format!(
        "    error_log {logs_dir}/{}.error.log;\n\n",
        cfg.primary_domain
    ));

    if cfg.maintenance.enabled {
        out.push_str("    error_page 503 /maintenance.html;\n");
        out.push_str(&format!(
            "    location = /maintenance.html {{\n        root {}/maintenance;\n        internal;\n    }}\n",
            site_root.trim_end_matches('/')
        ));
        out.push_str("    location / {\n        return 503;\n    }\n");
        out.push_str("}\n");
        return out;
    }

    for entry in &cfg.limit_access {
        out.push_str(&format!(
            "    location ^~ {} {{\n        auth_basic \"Restricted\";\n        auth_basic_user_file {};\n        try_files $uri $uri/ /index.php?$query_string;\n    }}\n",
            entry.path,
            htpasswd_file(auth_dir, cfg, &entry.name)
        ));
    }
    if !cfg.limit_access.is_empty() {
        out.push('\n');
    }

    for redirect in cfg.redirects.iter().filter(|r| r.enabled) {
        out.push_str(&format!(
            "    location = {} {{\n        return {} {};\n    }}\n",
            redirect.source, redirect.redirect_type, redirect.target
        ));
    }
    let has_enabled_redirect = cfg.redirects.iter().any(|r| r.enabled);
    if let Some(target) = cfg.redirect_404.as_deref().filter(|t| !t.is_empty()) {
        if !has_enabled_redirect {
            out.push_str(&format!("    error_page 404 {target};\n"));
        }
    }
    if !cfg.redirects.is_empty() {
        out.push('\n');
    }

    for proxy in cfg.reverse_proxies.iter().filter(|p| p.enabled) {
        out.push_str(&format!(
            "    location {} {{\n        proxy_pass {};\n        proxy_http_version 1.1;\n        proxy_set_header Host $host;\n        proxy_set_header X-Real-IP $remote_addr;\n        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n        proxy_set_header X-Forwarded-Proto $scheme;\n        proxy_set_header Upgrade $http_upgrade;\n        proxy_set_header Connection \"upgrade\";\n    }}\n",
            proxy.proxy_dir, proxy.target_url
        ));
    }
    if !cfg.reverse_proxies.is_empty() {
        out.push('\n');
    }

    if cfg.hotlink.enabled && !cfg.hotlink.suffixes.is_empty() {
        let suffixes = cfg.hotlink.suffixes.join("|");
        let mut valid_referers = vec!["server_names"];
        if cfg.hotlink.allow_empty_referer {
            valid_referers.insert(0, "none");
            valid_referers.insert(1, "blocked");
        }
        for d in &cfg.hotlink.access_domains {
            valid_referers.push(d.as_str());
        }
        out.push_str(&format!(
            "    location ~* \\.({suffixes})$ {{\n        valid_referers {};\n        if ($invalid_referer) {{\n            return {};\n        }}\n    }}\n\n",
            valid_referers.join(" "),
            cfg.hotlink.response
        ));
    }

    if !cfg.rewrite_rules.trim().is_empty() {
        out.push_str("    # Custom rewrite rules\n");
        for line in cfg.rewrite_rules.lines() {
            out.push_str("    ");
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out.push('\n');
    }

    if let Some(socket) = php_socket(cfg) {
        out.push_str("    location ~ \\.php$ {\n");
        out.push_str("        include snippets/fastcgi-php.conf;\n");
        out.push_str(&format!("        fastcgi_pass unix:{socket};\n"));
        out.push_str("        fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;\n");
        if cfg.anti_xss {
            let session_dir = format!("{}/sessions", site_root.trim_end_matches('/'));
            let open_basedir = if cfg.session_isolation {
                format!("{root}:/tmp/:{session_dir}/")
            } else {
                format!("{root}:/tmp/")
            };
            out.push_str(&format!(
                "        fastcgi_param PHP_ADMIN_VALUE \"open_basedir={open_basedir}\";\n"
            ));
        }
        if cfg.session_isolation {
            let session_dir = format!("{}/sessions", site_root.trim_end_matches('/'));
            out.push_str(&format!(
                "        fastcgi_param PHP_VALUE \"session.save_path={session_dir}\";\n"
            ));
        }
        out.push_str("    }\n\n");
    }

    let first_index = cfg.index_files.first().map(String::as_str).unwrap_or("");
    out.push_str("    location / {\n");
    if first_index.ends_with(".php") {
        out.push_str("        try_files $uri $uri/ /index.php?$query_string;\n");
    } else {
        out.push_str("        try_files $uri $uri/ =404;\n");
    }
    out.push_str("    }\n}\n");
    out
}

fn render_site_apache_vhost(cfg: &SiteConfigPayload, site_root: &str, auth_dir: &str) -> String {
    let root = effective_document_root(cfg);
    let primary_port = cfg
        .domains
        .iter()
        .find(|d| d.domain == cfg.primary_domain && !d.wildcard)
        .map(|d| d.port)
        .unwrap_or(80);
    let aliases: Vec<&str> = cfg
        .domains
        .iter()
        .filter(|d| d.domain != cfg.primary_domain && d.port == primary_port)
        .map(|d| d.domain.as_str())
        .collect();
    let logs_dir = format!("{}/logs", site_root.trim_end_matches('/'));

    let mut out = String::new();
    out.push_str("# Managed by Red Union\n");
    out.push_str(&format!(
        "# Site: {} ({})\n",
        cfg.primary_domain, cfg.site_slug
    ));
    if cfg.ssl_enabled {
        out.push_str(&format!(
            "<VirtualHost *:{primary_port} *:443>\n    SSLEngine on\n    SSLCertificateFile /etc/letsencrypt/live/{d}/fullchain.pem\n    SSLCertificateKeyFile /etc/letsencrypt/live/{d}/privkey.pem\n",
            d = cfg.primary_domain
        ));
    } else {
        out.push_str(&format!("<VirtualHost *:{primary_port}>\n"));
    }
    out.push_str(&format!("    ServerName {}\n", cfg.primary_domain));
    if !aliases.is_empty() {
        out.push_str(&format!("    ServerAlias {}\n", aliases.join(" ")));
    }
    out.push_str(&format!("    DocumentRoot {root}\n"));
    if !cfg.index_files.is_empty() {
        out.push_str(&format!(
            "    DirectoryIndex {}\n",
            cfg.index_files.join(" ")
        ));
    }
    out.push_str(&format!(
        "    ErrorLog {logs_dir}/{}.error.log\n",
        cfg.primary_domain
    ));
    if cfg.write_access_log {
        out.push_str(&format!(
            "    CustomLog {logs_dir}/{}.log combined\n",
            cfg.primary_domain
        ));
    }
    out.push_str(&format!(
        "\n    <Directory {root}>\n        AllowOverride All\n        Require all granted\n    </Directory>\n"
    ));

    if cfg.maintenance.enabled {
        out.push_str(&format!(
            "    Alias /maintenance.html {}/maintenance/maintenance.html\n    ErrorDocument 503 /maintenance.html\n    RewriteEngine On\n    RewriteCond %{{REQUEST_URI}} !=/maintenance.html\n    RewriteRule ^ - [R=503,L]\n",
            site_root.trim_end_matches('/')
        ));
        out.push_str("</VirtualHost>\n");
        return out;
    }

    for entry in &cfg.limit_access {
        out.push_str(&format!(
            "    <Location \"{}\">\n        AuthType Basic\n        AuthName \"Restricted\"\n        AuthUserFile \"{}\"\n        Require valid-user\n    </Location>\n",
            entry.path,
            htpasswd_file(auth_dir, cfg, &entry.name)
        ));
    }
    for redirect in cfg.redirects.iter().filter(|r| r.enabled) {
        out.push_str(&format!(
            "    Redirect {} {} {}\n",
            redirect.redirect_type, redirect.source, redirect.target
        ));
    }
    let has_enabled_redirect = cfg.redirects.iter().any(|r| r.enabled);
    if let Some(target) = cfg.redirect_404.as_deref().filter(|t| !t.is_empty()) {
        if !has_enabled_redirect {
            out.push_str(&format!("    ErrorDocument 404 {target}\n"));
        }
    }
    for proxy in cfg.reverse_proxies.iter().filter(|p| p.enabled) {
        out.push_str(&format!(
            "    ProxyPass {} {}\n    ProxyPassReverse {} {}\n",
            proxy.proxy_dir, proxy.target_url, proxy.proxy_dir, proxy.target_url
        ));
    }
    if let Some(socket) = php_socket(cfg) {
        out.push_str(&format!(
            "    <FilesMatch \\.php$>\n        SetHandler \"proxy:unix:{socket}|fcgi://localhost\"\n    </FilesMatch>\n"
        ));
    }
    out.push_str("</VirtualHost>\n");
    out
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Renders the static maintenance page served while maintenance mode is enabled.
#[must_use]
pub fn render_maintenance_html(cfg: &SiteMaintenanceSpec) -> String {
    let heading = if cfg.heading.trim().is_empty() {
        cfg.title.as_str()
    } else {
        cfg.heading.as_str()
    };
    let mut socials = String::new();
    if !cfg.social_links.is_empty() {
        socials.push_str("    <ul class=\"social\">\n");
        for link in &cfg.social_links {
            let safe = escape_html(link);
            socials.push_str(&format!(
                "      <li><a href=\"{safe}\" rel=\"noopener noreferrer\">{safe}</a></li>\n"
            ));
        }
        socials.push_str("    </ul>\n");
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n  <title>{title}</title>\n  <style>body{{margin:0;font-family:system-ui,-apple-system,Segoe UI,sans-serif;background:#111214;color:#f4f4f5;display:flex;min-height:100vh;align-items:center;justify-content:center}}.card{{max-width:640px;padding:2rem;border-top:4px solid #c8102e;background:#1b1d21}}h1{{margin-top:0}}p{{line-height:1.6;color:#d4d4d8}}.social{{padding-left:1.2rem}}</style>\n</head>\n<body>\n  <main class=\"card\">\n    <h1>{heading}</h1>\n    <p>{text1}</p>\n    <p>{text2}</p>\n{socials}  </main>\n</body>\n</html>\n",
        title = escape_html(&cfg.title),
        heading = escape_html(heading),
        text1 = escape_html(&cfg.text1),
        text2 = escape_html(&cfg.text2),
        socials = socials,
    )
}

/// Applies a site configuration snapshot: writes maintenance page, htpasswd files,
/// PHP-FPM pool (with rollback) and the rendered virtual host (validated + reloaded).
pub async fn apply_site_config(
    runner: &dyn CommandRunner,
    roots: &ProvisioningRoots,
    auth_dir: &Path,
    cfg: &SiteConfigPayload,
) -> Result<String, ProvisioningError> {
    validate_site_config_payload(cfg)?;
    validate_docroot_ownership(cfg)?;

    let engine = cfg.webserver;
    let site_dir = roots.www_root.join(&cfg.site_slug);
    std::fs::create_dir_all(&site_dir).map_err(io_err)?;
    std::fs::create_dir_all(site_dir.join("logs")).map_err(io_err)?;

    if cfg.maintenance.enabled {
        let maint_dir = site_dir.join("maintenance");
        std::fs::create_dir_all(&maint_dir).map_err(io_err)?;
        let html = render_maintenance_html(&cfg.maintenance);
        let target = maint_dir.join("maintenance.html");
        write_with_backup(&target, &[roots.www_root.as_path()], html.as_bytes())?;
    }
    if cfg.session_isolation {
        std::fs::create_dir_all(site_dir.join("sessions")).map_err(io_err)?;
    }

    std::fs::create_dir_all(auth_dir).map_err(io_err)?;
    let mut expected_htpasswd: Vec<String> = Vec::new();
    for entry in &cfg.limit_access {
        let file_name = format!("{}-{}.htpasswd", cfg.site_slug, entry.name);
        let target = auth_dir.join(&file_name);
        let content = format!("{}:{{SHA}}{}\n", entry.auth_user, entry.auth_hash);
        write_with_backup(&target, &[auth_dir], content.as_bytes())?;
        expected_htpasswd.push(file_name);
    }
    if let Ok(dir) = std::fs::read_dir(auth_dir) {
        for item in dir.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with(&format!("{}-", cfg.site_slug))
                && name.ends_with(".htpasswd")
                && !expected_htpasswd.contains(&name)
            {
                let _ = std::fs::remove_file(item.path());
            }
        }
    }

    // Optional PHP-FPM pool with rollback tracking.
    let mut pool_state: Option<(PathBuf, Option<PathBuf>)> = None;
    if let Some(ver) = cfg.php_version.as_deref() {
        let spec = SiteIsolationSpec::new(&cfg.primary_domain, &cfg.site_slug, Some(ver))?;
        if let Some(pool_cfg) = render_php_fpm_pool(&spec) {
            let pool_dir = roots.php_etc_root.join(ver).join("fpm").join("pool.d");
            std::fs::create_dir_all(&pool_dir).map_err(io_err)?;
            let pool_path = pool_dir.join(format!("{}.conf", cfg.site_slug));
            let backup = write_with_backup(
                &pool_path,
                &[roots.php_etc_root.as_path()],
                pool_cfg.as_bytes(),
            )?;
            if let Err(err) = manage_php_fpm_service(runner, ver, ServiceAction::Reload).await {
                if let Some(bak) = backup {
                    let _ = restore_backup(&pool_path, &bak);
                } else {
                    let _ = std::fs::remove_file(&pool_path);
                }
                return Err(err.into());
            }
            pool_state = Some((pool_path, backup));
        }
    }

    let site_root_str = site_dir.to_string_lossy().into_owned();
    let auth_dir_str = auth_dir.to_string_lossy().into_owned();
    let body = render_site_vhost_with_paths(engine, cfg, &site_root_str, &auth_dir_str)?;

    let (sites_dir, vhost_path) = match engine {
        WebServerEngine::Nginx => (
            roots.nginx_sites_dir.clone(),
            roots
                .nginx_sites_dir
                .join(format!("{}.conf", cfg.primary_domain)),
        ),
        WebServerEngine::Apache => (
            roots.apache_sites_dir.clone(),
            roots
                .apache_sites_dir
                .join(format!("{}.conf", cfg.primary_domain)),
        ),
    };
    std::fs::create_dir_all(&sites_dir).map_err(io_err)?;
    if vhost_path.exists() {
        if let Ok(existing) = std::fs::read_to_string(&vhost_path) {
            if detect_ownership(&existing) == ServerBlockOwnership::External {
                if let Some((pool_path, backup)) = pool_state {
                    if let Some(bak) = backup {
                        let _ = restore_backup(&pool_path, &bak);
                    } else {
                        let _ = std::fs::remove_file(&pool_path);
                    }
                }
                return Err(ProvisioningError::WebServer(
                    WebServerError::ConfigValidationFailed(format!(
                        "refusing to overwrite externally managed vhost '{}'",
                        vhost_path.display()
                    )),
                ));
            }
        }
    }

    if let Err(err) = apply_config_safely(
        runner,
        engine,
        &vhost_path,
        &[sites_dir.as_path()],
        body.as_bytes(),
    )
    .await
    {
        if let Some((pool_path, backup)) = pool_state {
            if let Some(bak) = backup {
                let _ = restore_backup(&pool_path, &bak);
            } else {
                let _ = std::fs::remove_file(&pool_path);
            }
            if let Some(ver) = cfg.php_version.as_deref() {
                let _ = manage_php_fpm_service(runner, ver, ServiceAction::Reload).await;
            }
        }
        return Err(err.into());
    }

    // Best-effort cleanup of a previous PHP version pool.
    if let Some(prev) = cfg.previous_php_version.as_deref() {
        if cfg.php_version.as_deref() != Some(prev) {
            let old_pool = roots
                .php_etc_root
                .join(prev)
                .join("fpm")
                .join("pool.d")
                .join(format!("{}.conf", cfg.site_slug));
            if old_pool.exists() && std::fs::remove_file(&old_pool).is_ok() {
                let _ = manage_php_fpm_service(runner, prev, ServiceAction::Reload).await;
            }
        }
    }
    // Best-effort cleanup of a previous web-server vhost.
    if let Some(prev_engine) = cfg.previous_webserver {
        if prev_engine != engine {
            let old_dir = match prev_engine {
                WebServerEngine::Nginx => roots.nginx_sites_dir.clone(),
                WebServerEngine::Apache => roots.apache_sites_dir.clone(),
            };
            let old_vhost = old_dir.join(format!("{}.conf", cfg.primary_domain));
            if old_vhost.exists() {
                let managed = std::fs::read_to_string(&old_vhost)
                    .map(|c| detect_ownership(&c) == ServerBlockOwnership::ManagedByRedUnion)
                    .unwrap_or(false);
                if managed && std::fs::remove_file(&old_vhost).is_ok() {
                    let _ = manage_service(runner, prev_engine, ServiceAction::Reload).await;
                }
            }
        }
    }

    Ok(format!(
        "Applied site configuration for '{}' ({} domains, {} limit-access entries, {} redirects, {} reverse proxies)",
        cfg.primary_domain,
        cfg.domains.len(),
        cfg.limit_access.len(),
        cfg.redirects.len(),
        cfg.reverse_proxies.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::apply_site_config;
    use super::{render_maintenance_html, render_site_vhost};
    use crate::{ProvisioningError, ProvisioningRoots};
    use red_union_operation_executor::{CommandOutput, CommandRunner, CommandSpec, ExecutorError};
    use red_union_operation_registry::{SiteConfigPayload, WebServerEngine};
    use serde_json::json;
    use std::future::Future;
    use std::pin::Pin;

    fn sample_cfg() -> SiteConfigPayload {
        serde_json::from_value(json!({
            "primary_domain": "example.com",
            "site_slug": "example",
            "webserver": "nginx",
            "php_version": "8.3",
            "domains": [
                {"domain": "example.com", "port": 80, "wildcard": false},
                {"domain": "*.example.com", "port": 80, "wildcard": true},
                {"domain": "example.org", "port": 8080, "wildcard": false}
            ],
            "document_root": "/var/www/red-union/example/public_html",
            "subdirectory": "public",
            "running_directory": "/",
            "anti_xss": true,
            "session_isolation": true,
            "write_access_log": true,
            "index_files": ["index.php", "index.html"],
            "rewrite_rules": "location /blog {\n    try_files $uri $uri/ /index.php?$query_string;\n}",
            "limit_access": [{"name": "admin", "path": "/admin", "auth_user": "admin", "auth_hash": "2jmj7l5rSw0yVb/vlWAYkK/YBwk="}],
            "redirects": [{"source": "/old", "target": "/new", "redirect_type": "301", "enabled": true}],
            "redirect_404": "/",
            "reverse_proxies": [{"name": "api", "proxy_dir": "/api", "target_url": "http://127.0.0.1:9000", "cache_enabled": false, "enabled": true}],
            "hotlink": {"enabled": true, "suffixes": ["jpg", "png"], "allow_empty_referer": true, "access_domains": ["cdn.example.com"], "response": "404"},
            "maintenance": {"enabled": false, "template": "default", "title": "Down", "heading": "", "text1": "", "text2": "", "social_links": [], "auto_recovery_minutes": 0},
            "ssl_enabled": false
        }))
        .expect("sample payload")
    }

    struct RecordingRunner {
        fail_nginx_test: bool,
        calls: std::sync::Mutex<Vec<String>>,
    }

    impl RecordingRunner {
        fn new(fail_nginx_test: bool) -> Self {
            Self {
                fail_nginx_test,
                calls: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    impl CommandRunner for RecordingRunner {
        fn run<'a>(
            &'a self,
            spec: &'a CommandSpec,
        ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>>
        {
            let binary = format!("{:?}", spec.binary);
            let args = spec.args.join(" ");
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(format!("{binary} {args}"));
            }
            let fail = self.fail_nginx_test && spec.args.iter().any(|a| a == "-t");
            Box::pin(async move {
                Ok(CommandOutput {
                    exit_code: if fail { 1 } else { 0 },
                    stdout: String::new(),
                    stderr: if fail {
                        "nginx: configuration file test failed".into()
                    } else {
                        String::new()
                    },
                })
            })
        }
    }

    #[test]
    fn renders_all_site_tab_features_in_nginx_vhost() {
        let cfg = sample_cfg();
        let vhost = render_site_vhost(WebServerEngine::Nginx, &cfg).expect("render preview");
        assert!(vhost.starts_with("# Managed by Red Union"));
        assert!(vhost.contains("server_name example.com *.example.com;"));
        assert!(vhost.contains("listen 8080;"));
        assert!(vhost.contains("return 301 $scheme://example.com $request_uri;"));
        assert!(vhost.contains("root /var/www/red-union/example/public_html/public;"));
        assert!(vhost.contains("index index.php index.html;"));
        assert!(vhost
            .contains("auth_basic_user_file /etc/nginx/red-union-auth/example-admin.htpasswd;"));
        assert!(vhost.contains("location = /old {\n        return 301 /new;"));
        // aaPanel behavior: 404 redirect is suppressed while a domain redirect is active.
        assert!(!vhost.contains("error_page 404"));
        assert!(vhost.contains("proxy_pass http://127.0.0.1:9000;"));
        assert!(vhost.contains("valid_referers none blocked server_names cdn.example.com;"));
        assert!(vhost.contains("return 404;"));
        assert!(vhost.contains("# Custom rewrite rules"));
        assert!(vhost.contains("fastcgi_pass unix:/run/php/php8.3-fpm-example.sock;"));
        assert!(vhost.contains("open_basedir=/var/www/red-union/example/public_html/public:/tmp/:"));
        assert!(vhost.contains("session.save_path="));
        assert!(vhost.contains("access_log /var/www/red-union/example/logs/example.com.log;"));

        let mut no_redirects = sample_cfg();
        no_redirects.redirects.clear();
        let vhost_404 = render_site_vhost(WebServerEngine::Nginx, &no_redirects)
            .expect("render preview without redirects");
        assert!(vhost_404.contains("error_page 404 /;"));
    }

    #[test]
    fn renders_apache_vhost_and_maintenance_mode() {
        let mut cfg = sample_cfg();
        cfg.webserver = WebServerEngine::Apache;
        let apache = render_site_vhost(WebServerEngine::Apache, &cfg).expect("apache render");
        assert!(apache.contains("ServerAlias *.example.com"));
        assert!(apache.contains("Redirect 301 /old /new"));
        assert!(apache.contains("ProxyPass /api http://127.0.0.1:9000"));
        assert!(
            apache.contains("AuthUserFile \"/etc/nginx/red-union-auth/example-admin.htpasswd\"")
        );

        cfg.webserver = WebServerEngine::Nginx;
        cfg.maintenance.enabled = true;
        cfg.maintenance.heading = "<script>alert(1)</script>".into();
        cfg.maintenance.text1 = "Back & soon".into();
        let vhost = render_site_vhost(WebServerEngine::Nginx, &cfg).expect("maintenance vhost");
        assert!(vhost.contains("error_page 503 /maintenance.html;"));
        assert!(vhost.contains("return 503;"));
        assert!(!vhost.contains("proxy_pass"));
        let html = render_maintenance_html(&cfg.maintenance);
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("Back &amp; soon"));
        assert!(!html.contains("<script>"));
    }

    #[test]
    fn rejects_document_root_outside_site_directory() {
        let mut cfg = sample_cfg();
        cfg.document_root = "/var/www/red-union/other/public_html".into();
        assert!(matches!(
            render_site_vhost(WebServerEngine::Nginx, &cfg),
            Err(ProvisioningError::Validation(_))
        ));
    }

    #[tokio::test]
    async fn apply_site_config_writes_files_and_refuses_external_vhost() {
        let base = std::env::temp_dir().join(format!("ru-sitecfg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).expect("mkdir base");
        let roots = ProvisioningRoots {
            www_root: base.join("www"),
            nginx_sites_dir: base.join("nginx"),
            apache_sites_dir: base.join("apache"),
            php_etc_root: base.join("php"),
        };
        let auth_dir = base.join("auth");
        let cfg = sample_cfg();
        let runner = RecordingRunner::new(false);
        let summary = apply_site_config(&runner, &roots, &auth_dir, &cfg)
            .await
            .expect("apply config");
        assert!(summary.contains("Applied site configuration"));

        let vhost_path = roots.nginx_sites_dir.join("example.com.conf");
        let vhost = std::fs::read_to_string(&vhost_path).expect("vhost written");
        assert!(vhost.contains("# Managed by Red Union"));
        assert!(base.join("www/example/public_html").exists() || base.join("www/example").exists());
        let htpasswd =
            std::fs::read_to_string(auth_dir.join("example-admin.htpasswd")).expect("htpasswd");
        assert!(htpasswd.contains("admin:{SHA}2jmj7l5rSw0yVb/vlWAYkK/YBwk="));
        let pool = std::fs::read_to_string(roots.php_etc_root.join("8.3/fpm/pool.d/example.conf"))
            .expect("pool written");
        assert!(pool.contains("user = ru_example"));
        let calls = runner.calls.lock().expect("lock").clone();
        assert!(calls.iter().any(|c| c.contains("Nginx -t")));
        assert!(calls.iter().any(|c| c.contains("Systemctl reload nginx")));
        assert!(calls.iter().any(|c| c.contains("PhpFpm83 -t")));

        // External vhost is never overwritten.
        std::fs::write(
            &vhost_path,
            "server {\n    listen 80;\n    server_name external.test;\n}\n",
        )
        .expect("external vhost");
        let err = apply_site_config(&runner, &roots, &auth_dir, &cfg)
            .await
            .expect_err("external vhost must be rejected");
        assert!(err.to_string().contains("externally managed"));
        let unchanged = std::fs::read_to_string(&vhost_path).expect("unchanged");
        assert!(unchanged.contains("external.test"));

        // Rollback when nginx -t fails.
        std::fs::write(&vhost_path, "# Managed by Red Union\n# previous-good\n").expect("managed");
        let failing = RecordingRunner::new(true);
        let err = apply_site_config(&failing, &roots, &auth_dir, &cfg)
            .await
            .expect_err("test failure");
        assert!(err.to_string().to_lowercase().contains("config"));
        let restored = std::fs::read_to_string(&vhost_path).expect("restored");
        assert!(restored.contains("previous-good"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
