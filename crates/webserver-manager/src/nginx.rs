use std::path::Path;

use red_union_operation_executor::{CommandOutput, CommandRunner};
use red_union_operation_registry::{ServiceAction, WebServerEngine};
use red_union_system_adapter::SystemAdapterError;

use crate::error::WebServerError;
use crate::shared::{
    apply_config_safely, detect_ownership, manage_service, test_config, verify_php_fpm_listener,
    ServerBlockOwnership, RED_UNION_MANAGED_MARKER,
};

/// Discovered Nginx server block metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredServerBlock {
    pub name: String,
    pub source_file: String,
    pub server_name: Option<String>,
    pub listen_port: Option<u16>,
    pub root_dir: Option<String>,
    pub php_fpm_socket: Option<String>,
    pub ssl_enabled: bool,
    pub enabled: bool,
    pub ownership: ServerBlockOwnership,
}

/// Validated input for creating or updating a Red Union-managed Nginx server block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NginxServerBlockConfig {
    pub name: String,
    pub server_name: String,
    pub listen_port: u16,
    pub root_dir: String,
    pub php_fpm_socket: Option<String>,
    pub ssl_cert_path: Option<String>,
    pub ssl_key_path: Option<String>,
}

/// Parsed Nginx `stub_status` metrics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NginxStubStatus {
    pub active_connections: u64,
    pub accepts: u64,
    pub handled: u64,
    pub requests: u64,
    pub reading: u64,
    pub writing: u64,
    pub waiting: u64,
}

/// Validates a Red Union-managed Nginx server block configuration.
pub fn validate_server_block_config(cfg: &NginxServerBlockConfig) -> Result<(), WebServerError> {
    if cfg.name.is_empty()
        || cfg.name.len() > 64
        || !cfg
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        || cfg.name.contains("..")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid server block name".into(),
        ));
    }
    if cfg.server_name.is_empty()
        || cfg.server_name.contains('\0')
        || cfg.server_name.contains('\n')
        || cfg.server_name.contains(';')
        || cfg.server_name.contains(' ')
    {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid server_name".into(),
        ));
    }
    if cfg.listen_port == 0 {
        return Err(WebServerError::ConfigValidationFailed(
            "listen_port must be 1..=65535".into(),
        ));
    }
    if cfg.root_dir.contains("..")
        || cfg.root_dir.contains('\0')
        || !cfg.root_dir.starts_with("/var/www/")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "root_dir must be inside /var/www/".into(),
        ));
    }
    if let Some(sock) = &cfg.php_fpm_socket {
        verify_php_fpm_listener(sock)?;
    }
    Ok(())
}

/// Renders a Red Union-managed Nginx server block with ownership marker.
pub fn render_server_block_conf(cfg: &NginxServerBlockConfig) -> Result<String, WebServerError> {
    validate_server_block_config(cfg)?;
    let php_block = match &cfg.php_fpm_socket {
        Some(sock) => format!(
            "\n    location ~ \\.php$ {{\n        include snippets/fastcgi-php.conf;\n        fastcgi_pass unix:{sock};\n    }}\n"
        ),
        None => String::new(),
    };
    Ok(format!(
        "{RED_UNION_MANAGED_MARKER}\nserver {{\n    listen {port};\n    server_name {domain};\n    root {root};\n    index index.php index.html index.htm;\n\n    location / {{\n        try_files $uri $uri/ /index.php?$query_string;\n    }}{php_block}}}\n",
        port = cfg.listen_port,
        domain = cfg.server_name,
        root = cfg.root_dir,
    ))
}

/// Discovers Nginx server blocks in `sites_available` and checks `sites_enabled`.
pub fn discover_server_blocks(
    sites_available: &Path,
    sites_enabled: &Path,
) -> Result<Vec<DiscoveredServerBlock>, WebServerError> {
    if !sites_available.exists() {
        return Ok(Vec::new());
    }
    let mut blocks = Vec::new();
    for entry in std::fs::read_dir(sites_available).map_err(SystemAdapterError::Io)? {
        let entry = entry.map_err(SystemAdapterError::Io)?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let content = std::fs::read_to_string(&path).map_err(SystemAdapterError::Io)?;
        let ownership = detect_ownership(&content);
        let enabled = sites_enabled.join(&name).exists();

        let mut server_name = None;
        let mut listen_port = None;
        let mut root_dir = None;
        let mut php_fpm_socket = None;
        let mut ssl_enabled = false;

        for line in content.lines() {
            let trimmed = line.trim().trim_end_matches(';');
            if let Some(rest) = trimmed.strip_prefix("server_name ") {
                server_name = rest.split_whitespace().next().map(str::to_string);
            } else if let Some(rest) = trimmed.strip_prefix("listen ") {
                let token = rest.split_whitespace().next().unwrap_or("");
                if let Some(p) = token.rsplit(':').next().and_then(|s| s.parse::<u16>().ok()) {
                    listen_port = Some(p);
                }
                if rest.contains("ssl") {
                    ssl_enabled = true;
                }
            } else if let Some(rest) = trimmed.strip_prefix("root ") {
                root_dir = rest.split_whitespace().next().map(str::to_string);
            } else if let Some(rest) = trimmed.strip_prefix("fastcgi_pass unix:") {
                php_fpm_socket = Some(rest.trim().to_string());
            }
        }

        blocks.push(DiscoveredServerBlock {
            name,
            source_file: path.display().to_string(),
            server_name,
            listen_port,
            root_dir,
            php_fpm_socket,
            ssl_enabled,
            enabled,
            ownership,
        });
    }
    Ok(blocks)
}

/// Recursively discovers active `include` files from `main_conf` within `allowed_root`,
/// enforcing `max_depth` and cycle detection.
pub fn discover_active_includes(
    main_conf: &Path,
    allowed_root: &Path,
    max_depth: usize,
) -> Result<Vec<std::path::PathBuf>, WebServerError> {
    let root_canon = std::fs::canonicalize(allowed_root).map_err(SystemAdapterError::Io)?;
    let mut visited = std::collections::HashSet::new();
    let mut out = Vec::new();
    collect_includes_rec(main_conf, &root_canon, max_depth, 0, &mut visited, &mut out)?;
    Ok(out)
}

fn collect_includes_rec(
    file: &Path,
    root_canon: &Path,
    max_depth: usize,
    depth: usize,
    visited: &mut std::collections::HashSet<std::path::PathBuf>,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<(), WebServerError> {
    if depth > max_depth || !file.exists() {
        return Ok(());
    }
    let canon = std::fs::canonicalize(file).map_err(SystemAdapterError::Io)?;
    if !canon.starts_with(root_canon) {
        return Err(WebServerError::ConfigValidationFailed(
            "include path escapes allowed Nginx configuration root".into(),
        ));
    }
    if !visited.insert(canon.clone()) {
        return Ok(());
    }
    out.push(canon);
    let content = std::fs::read_to_string(file).map_err(SystemAdapterError::Io)?;
    for line in content.lines() {
        let trimmed = line.trim().trim_end_matches(';');
        if let Some(rest) = trimmed.strip_prefix("include ") {
            let pattern = rest.trim();
            if pattern.contains("..") || pattern.contains('\0') {
                return Err(WebServerError::ConfigValidationFailed(
                    "unsafe include path".into(),
                ));
            }
            let target = if Path::new(pattern).is_absolute() {
                std::path::PathBuf::from(pattern)
            } else {
                root_canon.join(pattern)
            };
            if target.is_file() {
                collect_includes_rec(&target, root_canon, max_depth, depth + 1, visited, out)?;
            }
        }
    }
    Ok(())
}

/// Discovers Nginx server blocks and marks `enabled` based on actual active `include`s
/// resolved from `main_conf` (rather than merely checking `sites_enabled` existence).
pub fn discover_server_blocks_with_includes(
    main_conf: &Path,
    allowed_root: &Path,
    sites_available: &Path,
    sites_enabled: &Path,
) -> Result<Vec<DiscoveredServerBlock>, WebServerError> {
    let active_set: std::collections::HashSet<std::path::PathBuf> =
        discover_active_includes(main_conf, allowed_root, 8)?
            .into_iter()
            .collect();
    let mut blocks = discover_server_blocks(sites_available, sites_enabled)?;
    for block in &mut blocks {
        let avail_canon = std::fs::canonicalize(sites_available.join(&block.name)).ok();
        let enabled_canon = std::fs::canonicalize(sites_enabled.join(&block.name)).ok();
        block.enabled = avail_canon.is_some_and(|p| active_set.contains(&p))
            || enabled_canon.is_some_and(|p| active_set.contains(&p));
    }
    Ok(blocks)
}

/// Creates or updates a Red Union-managed Nginx server block; refuses to overwrite external configs.
pub async fn upsert_server_block(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    cfg: &NginxServerBlockConfig,
) -> Result<CommandOutput, WebServerError> {
    let rendered = render_server_block_conf(cfg)?;
    std::fs::create_dir_all(sites_available).map_err(SystemAdapterError::Io)?;
    let target_path = sites_available.join(format!("{}.conf", cfg.name));
    if target_path.exists() {
        let existing = std::fs::read_to_string(&target_path).map_err(SystemAdapterError::Io)?;
        if detect_ownership(&existing) != ServerBlockOwnership::ManagedByRedUnion {
            return Err(WebServerError::ConfigValidationFailed(
                "refusing to overwrite external or unknown Nginx configuration".into(),
            ));
        }
    }
    apply_config_safely(
        runner,
        WebServerEngine::Nginx,
        &target_path,
        &[sites_available],
        rendered.as_bytes(),
    )
    .await
}

/// Deletes a Red Union-managed Nginx server block without touching document root or SSL certs.
pub async fn delete_server_block(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid server block name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.exists() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "server block '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if detect_ownership(&existing) != ServerBlockOwnership::ManagedByRedUnion {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to delete external or unknown Nginx configuration".into(),
        ));
    }
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if enabled_path.exists() {
        std::fs::remove_file(&enabled_path).map_err(SystemAdapterError::Io)?;
    }
    std::fs::remove_file(&avail_path).map_err(SystemAdapterError::Io)?;
    manage_service(runner, WebServerEngine::Nginx, ServiceAction::Reload).await
}

/// Enables a Red Union-managed Nginx server block by creating a symlink in `sites_enabled`,
/// validating with `nginx -t`, and reloading (rolling back the symlink on failure).
pub async fn enable_server_block(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid server block name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "server block '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if detect_ownership(&existing) != ServerBlockOwnership::ManagedByRedUnion {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to enable external or unknown Nginx configuration".into(),
        ));
    }
    std::fs::create_dir_all(sites_enabled).map_err(SystemAdapterError::Io)?;
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if enabled_path.exists() {
        return test_config(runner, WebServerEngine::Nginx).await;
    }

    #[cfg(unix)]
    std::os::unix::fs::symlink(&avail_path, &enabled_path).map_err(SystemAdapterError::Io)?;
    #[cfg(not(unix))]
    std::fs::copy(&avail_path, &enabled_path).map_err(SystemAdapterError::Io)?;

    if let Err(err) = test_config(runner, WebServerEngine::Nginx).await {
        let _ = std::fs::remove_file(&enabled_path);
        return Err(err);
    }
    if let Err(err) = manage_service(runner, WebServerEngine::Nginx, ServiceAction::Reload).await {
        let _ = std::fs::remove_file(&enabled_path);
        return Err(err);
    }
    Ok(CommandOutput {
        exit_code: 0,
        stdout: format!("Enabled server block '{name}'"),
        stderr: String::new(),
    })
}

/// Disables a Red Union-managed Nginx server block by removing its `sites_enabled` entry
/// without touching the source configuration, then validating and reloading.
pub async fn disable_server_block(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid server block name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "server block '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if detect_ownership(&existing) != ServerBlockOwnership::ManagedByRedUnion {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to disable external or unknown Nginx configuration".into(),
        ));
    }
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if !enabled_path.exists() {
        return Ok(CommandOutput {
            exit_code: 0,
            stdout: format!("Server block '{name}' already disabled"),
            stderr: String::new(),
        });
    }
    std::fs::remove_file(&enabled_path).map_err(SystemAdapterError::Io)?;
    if let Err(err) = manage_service(runner, WebServerEngine::Nginx, ServiceAction::Reload).await {
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(&avail_path, &enabled_path);
        #[cfg(not(unix))]
        let _ = std::fs::copy(&avail_path, &enabled_path);
        return Err(err);
    }
    Ok(CommandOutput {
        exit_code: 0,
        stdout: format!("Disabled server block '{name}'"),
        stderr: String::new(),
    })
}

/// Parses Nginx `stub_status` plain-text output.
pub fn parse_stub_status(body: &str) -> Result<NginxStubStatus, WebServerError> {
    let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
    let active_line = lines.next().ok_or_else(|| {
        WebServerError::ConfigValidationFailed("empty stub_status response".into())
    })?;
    let active_connections = active_line
        .strip_prefix("Active connections:")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .ok_or_else(|| {
            WebServerError::ConfigValidationFailed("malformed Active connections line".into())
        })?;

    let _header = lines.next().ok_or_else(|| {
        WebServerError::ConfigValidationFailed("missing stub_status counters header".into())
    })?;
    let counts_line = lines.next().ok_or_else(|| {
        WebServerError::ConfigValidationFailed("missing stub_status counters".into())
    })?;
    let nums: Vec<u64> = counts_line
        .split_whitespace()
        .filter_map(|t| t.parse::<u64>().ok())
        .collect();
    if nums.len() != 3 {
        return Err(WebServerError::ConfigValidationFailed(
            "malformed stub_status counters".into(),
        ));
    }

    let rw_line = lines.next().ok_or_else(|| {
        WebServerError::ConfigValidationFailed("missing Reading/Writing/Waiting line".into())
    })?;
    let rw: Vec<u64> = rw_line
        .split_whitespace()
        .filter_map(|t| t.parse::<u64>().ok())
        .collect();
    if rw.len() != 3 {
        return Err(WebServerError::ConfigValidationFailed(
            "malformed Reading/Writing/Waiting line".into(),
        ));
    }

    Ok(NginxStubStatus {
        active_connections,
        accepts: nums[0],
        handled: nums[1],
        requests: nums[2],
        reading: rw[0],
        writing: rw[1],
        waiting: rw[2],
    })
}

/// Collects `stub_status` from a loopback-only HTTP endpoint (`127.0.0.1` or `localhost`)
/// and parses it with `parse_stub_status`.
pub async fn collect_stub_status(
    addr: &str,
    path: &str,
) -> Result<NginxStubStatus, WebServerError> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    if !(addr.starts_with("127.0.0.1:") || addr.starts_with("localhost:")) {
        return Err(WebServerError::ConfigValidationFailed(
            "stub_status collection is restricted to loopback addresses".into(),
        ));
    }
    let mut stream = tokio::net::TcpStream::connect(addr)
        .await
        .map_err(SystemAdapterError::Io)?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(SystemAdapterError::Io)?;
    let mut buf = Vec::new();
    stream
        .read_to_end(&mut buf)
        .await
        .map_err(SystemAdapterError::Io)?;
    let raw = String::from_utf8_lossy(&buf);
    let body = raw
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or(raw.as_ref());
    parse_stub_status(body)
}
