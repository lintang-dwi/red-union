//! Nginx and Apache web-server adapters with config validation before reload
//! and automatic last-known-good rollback on validation failure.

use std::path::Path;
use std::time::Duration;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{ServiceAction, WebServerEngine};
use red_union_system_adapter::{restore_backup, write_with_backup, SystemAdapterError};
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

/// Installs Nginx or Apache via `apt-get`.
pub async fn install_webserver(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
) -> Result<CommandOutput, WebServerError> {
    let pkg = match engine {
        WebServerEngine::Nginx => "nginx",
        WebServerEngine::Apache => "apache2",
    };
    let spec = CommandSpec {
        binary: AllowedBinary::AptGet,
        args: vec![
            "install".into(),
            "-y".into(),
            "--no-install-recommends".into(),
            pkg.into(),
        ],
        timeout: Duration::from_secs(240),
    };
    run_checked(runner, &spec).await
}

/// Runs `nginx -t` or `apache2ctl configtest` without mutating running state.
pub async fn test_config(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
) -> Result<CommandOutput, WebServerError> {
    let spec = match engine {
        WebServerEngine::Nginx => CommandSpec {
            binary: AllowedBinary::Nginx,
            args: vec!["-t".into()],
            timeout: Duration::from_secs(15),
        },
        WebServerEngine::Apache => CommandSpec {
            binary: AllowedBinary::Apache2Ctl,
            args: vec!["configtest".into()],
            timeout: Duration::from_secs(15),
        },
    };
    let out = runner.run(&spec).await?;
    if out.exit_code != 0 {
        return Err(WebServerError::ConfigValidationFailed(out.stderr));
    }
    Ok(out)
}

/// Manages `nginx` or `apache2` via `systemctl`, validating configuration
/// before any `Reload` or `Restart`.
pub async fn manage_service(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
    action: ServiceAction,
) -> Result<CommandOutput, WebServerError> {
    if matches!(action, ServiceAction::Reload | ServiceAction::Restart) {
        test_config(runner, engine).await?;
    }

    let unit = match engine {
        WebServerEngine::Nginx => "nginx",
        WebServerEngine::Apache => "apache2",
    };

    let spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec![action.as_systemctl_arg().into(), unit.into()],
        timeout: Duration::from_secs(30),
    };
    run_checked(runner, &spec).await
}

/// Writes a configuration file, validates it with `test_config`, and reloads;
/// if validation fails, immediately restores the previous last-known-good file.
pub async fn apply_config_safely(
    runner: &dyn CommandRunner,
    engine: WebServerEngine,
    target_path: &Path,
    allowed_roots: &[&Path],
    new_content: &[u8],
) -> Result<CommandOutput, WebServerError> {
    let backup = write_with_backup(target_path, allowed_roots, new_content)?;

    if let Err(err) = test_config(runner, engine).await {
        if let Some(bak) = backup {
            restore_backup(target_path, &bak)?;
        }
        return Err(err);
    }

    manage_service(runner, engine, ServiceAction::Reload).await
}

async fn run_checked(
    runner: &dyn CommandRunner,
    spec: &CommandSpec,
) -> Result<CommandOutput, WebServerError> {
    let out = runner.run(spec).await?;
    if out.exit_code != 0 {
        return Err(WebServerError::CommandFailed {
            exit_code: out.exit_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

const RED_UNION_MANAGED_MARKER: &str = "# Managed by Red Union";

/// Ownership classification for an Nginx server block configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerBlockOwnership {
    ManagedByRedUnion,
    External,
    Unknown,
}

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
        if sock.contains("..")
            || sock.contains('\0')
            || !sock.starts_with("/run/php/")
            || !sock.ends_with(".sock")
        {
            return Err(WebServerError::ConfigValidationFailed(
                "php_fpm_socket must be a .sock path inside /run/php/".into(),
            ));
        }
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

/// Detects ownership of an existing Nginx config file without mutating it.
#[must_use]
pub fn detect_ownership(content: &str) -> ServerBlockOwnership {
    if content
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        ServerBlockOwnership::ManagedByRedUnion
    } else if content.contains("server {") || content.contains("server{") {
        ServerBlockOwnership::External
    } else {
        ServerBlockOwnership::Unknown
    }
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

/// Verification result for a PHP-FPM listener socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhpFpmListenerStatus {
    pub socket_path: String,
    pub path_valid: bool,
    pub socket_exists: bool,
}

/// Verifies that a PHP-FPM Unix socket path is safely contained inside `/run/php/`
/// and checks whether the socket currently exists on disk.
pub fn verify_php_fpm_listener(socket_path: &str) -> Result<PhpFpmListenerStatus, WebServerError> {
    if socket_path.is_empty()
        || socket_path.contains("..")
        || socket_path.contains('\0')
        || !socket_path.starts_with("/run/php/")
        || !socket_path.ends_with(".sock")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "php_fpm_socket must be a .sock path inside /run/php/".into(),
        ));
    }
    let p = Path::new(socket_path);
    let socket_exists = match std::fs::symlink_metadata(p) {
        Ok(meta) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::FileTypeExt;
                if !meta.file_type().is_socket() {
                    return Err(WebServerError::ConfigValidationFailed(
                        "php_fpm_socket exists but is not a Unix socket".into(),
                    ));
                }
            }
            let _ = meta;
            true
        }
        Err(_) => false,
    };
    Ok(PhpFpmListenerStatus {
        socket_path: socket_path.to_string(),
        path_valid: true,
        socket_exists,
    })
}

/// Validated input for creating or updating a Red Union-managed Apache Virtual Host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApacheVhostConfig {
    pub name: String,
    pub server_name: String,
    pub listen_port: u16,
    pub document_root: String,
    pub php_fpm_socket: Option<String>,
}

/// Validates an Apache Virtual Host configuration.
pub fn validate_apache_vhost_config(cfg: &ApacheVhostConfig) -> Result<(), WebServerError> {
    if cfg.name.is_empty()
        || cfg.name.len() > 64
        || !cfg
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        || cfg.name.contains("..")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    if cfg.server_name.is_empty()
        || cfg.server_name.contains('\0')
        || cfg.server_name.contains('\n')
        || cfg.server_name.contains(' ')
    {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid ServerName".into(),
        ));
    }
    if cfg.listen_port == 0 {
        return Err(WebServerError::ConfigValidationFailed(
            "listen_port must be 1..=65535".into(),
        ));
    }
    if cfg.document_root.contains("..")
        || cfg.document_root.contains('\0')
        || !cfg.document_root.starts_with("/var/www/")
    {
        return Err(WebServerError::ConfigValidationFailed(
            "document_root must be inside /var/www/".into(),
        ));
    }
    if let Some(sock) = &cfg.php_fpm_socket {
        verify_php_fpm_listener(sock)?;
    }
    Ok(())
}

/// Renders a Red Union-managed Apache Virtual Host configuration with ownership marker.
pub fn render_apache_vhost_conf(cfg: &ApacheVhostConfig) -> Result<String, WebServerError> {
    validate_apache_vhost_config(cfg)?;
    let php_handler = match &cfg.php_fpm_socket {
        Some(sock) => format!(
            "\n    <FilesMatch \\.php$>\n        SetHandler \"proxy:unix:{sock}|fcgi://localhost/\"\n    </FilesMatch>\n"
        ),
        None => String::new(),
    };
    Ok(format!(
        "{RED_UNION_MANAGED_MARKER}\n<VirtualHost *:{port}>\n    ServerName {domain}\n    DocumentRoot {root}\n    <Directory {root}>\n        AllowOverride All\n        Require all granted\n    </Directory>{php_handler}</VirtualHost>\n",
        port = cfg.listen_port,
        domain = cfg.server_name,
        root = cfg.document_root,
    ))
}

/// Creates or updates a Red Union-managed Apache Virtual Host; refuses to overwrite external configs.
pub async fn upsert_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    cfg: &ApacheVhostConfig,
) -> Result<CommandOutput, WebServerError> {
    let rendered = render_apache_vhost_conf(cfg)?;
    std::fs::create_dir_all(sites_available).map_err(SystemAdapterError::Io)?;
    let target_path = sites_available.join(format!("{}.conf", cfg.name));
    if target_path.exists() {
        let existing = std::fs::read_to_string(&target_path).map_err(SystemAdapterError::Io)?;
        if !existing
            .lines()
            .take(5)
            .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
        {
            return Err(WebServerError::ConfigValidationFailed(
                "refusing to overwrite external or unknown Apache configuration".into(),
            ));
        }
    }
    apply_config_safely(
        runner,
        WebServerEngine::Apache,
        &target_path,
        &[sites_available],
        rendered.as_bytes(),
    )
    .await
}

/// Deletes a Red Union-managed Apache Virtual Host without touching DocumentRoot.
pub async fn delete_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "vhost '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if !existing
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to delete external or unknown Apache configuration".into(),
        ));
    }
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if enabled_path.exists() {
        std::fs::remove_file(&enabled_path).map_err(SystemAdapterError::Io)?;
    }
    std::fs::remove_file(&avail_path).map_err(SystemAdapterError::Io)?;
    manage_service(runner, WebServerEngine::Apache, ServiceAction::Reload).await
}

/// Enables a Red Union-managed Apache Virtual Host by creating its `sites-enabled` link,
/// validating with `apache2ctl configtest`, and reloading `apache2` (rolling back on failure).
pub async fn enable_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "vhost '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if !existing
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to enable external or unknown Apache configuration".into(),
        ));
    }
    std::fs::create_dir_all(sites_enabled).map_err(SystemAdapterError::Io)?;
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if enabled_path.exists() {
        return test_config(runner, WebServerEngine::Apache).await;
    }

    #[cfg(unix)]
    std::os::unix::fs::symlink(&avail_path, &enabled_path).map_err(SystemAdapterError::Io)?;
    #[cfg(not(unix))]
    std::fs::copy(&avail_path, &enabled_path).map_err(SystemAdapterError::Io)?;

    if let Err(err) = test_config(runner, WebServerEngine::Apache).await {
        let _ = std::fs::remove_file(&enabled_path);
        return Err(err);
    }
    if let Err(err) = manage_service(runner, WebServerEngine::Apache, ServiceAction::Reload).await {
        let _ = std::fs::remove_file(&enabled_path);
        return Err(err);
    }
    Ok(CommandOutput {
        exit_code: 0,
        stdout: format!("Enabled Apache vhost '{name}'"),
        stderr: String::new(),
    })
}

/// Disables a Red Union-managed Apache Virtual Host by removing its `sites-enabled` link
/// without touching the source configuration, then validating and reloading `apache2`.
pub async fn disable_apache_vhost(
    runner: &dyn CommandRunner,
    sites_available: &Path,
    sites_enabled: &Path,
    name: &str,
) -> Result<CommandOutput, WebServerError> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(WebServerError::ConfigValidationFailed(
            "invalid vhost name".into(),
        ));
    }
    let avail_path = sites_available.join(format!("{name}.conf"));
    if !avail_path.is_file() {
        return Err(WebServerError::ConfigValidationFailed(format!(
            "vhost '{name}' not found"
        )));
    }
    let existing = std::fs::read_to_string(&avail_path).map_err(SystemAdapterError::Io)?;
    if !existing
        .lines()
        .take(5)
        .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
    {
        return Err(WebServerError::ConfigValidationFailed(
            "refusing to disable external or unknown Apache configuration".into(),
        ));
    }
    let enabled_path = sites_enabled.join(format!("{name}.conf"));
    if !enabled_path.exists() {
        return Ok(CommandOutput {
            exit_code: 0,
            stdout: format!("Apache vhost '{name}' already disabled"),
            stderr: String::new(),
        });
    }
    std::fs::remove_file(&enabled_path).map_err(SystemAdapterError::Io)?;
    if let Err(err) = manage_service(runner, WebServerEngine::Apache, ServiceAction::Reload).await {
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(&avail_path, &enabled_path);
        #[cfg(not(unix))]
        let _ = std::fs::copy(&avail_path, &enabled_path);
        return Err(err);
    }
    Ok(CommandOutput {
        exit_code: 0,
        stdout: format!("Disabled Apache vhost '{name}'"),
        stderr: String::new(),
    })
}

/// Discovered Apache Virtual Host metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredApacheVhost {
    pub name: String,
    pub source_file: String,
    pub server_name: Option<String>,
    pub listen_port: Option<u16>,
    pub document_root: Option<String>,
    pub php_fpm_socket: Option<String>,
    pub ssl_enabled: bool,
    pub enabled: bool,
    pub ownership: ServerBlockOwnership,
}

/// Discovers Apache Virtual Hosts in `sites_available` and checks `sites_enabled`.
pub fn discover_apache_vhosts(
    sites_available: &Path,
    sites_enabled: &Path,
) -> Result<Vec<DiscoveredApacheVhost>, WebServerError> {
    if !sites_available.exists() {
        return Ok(Vec::new());
    }
    let mut vhosts = Vec::new();
    for entry in std::fs::read_dir(sites_available).map_err(SystemAdapterError::Io)? {
        let entry = entry.map_err(SystemAdapterError::Io)?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let content = std::fs::read_to_string(&path).map_err(SystemAdapterError::Io)?;
        let ownership = if content
            .lines()
            .take(5)
            .any(|l| l.trim() == RED_UNION_MANAGED_MARKER)
        {
            ServerBlockOwnership::ManagedByRedUnion
        } else if content.contains("<VirtualHost") {
            ServerBlockOwnership::External
        } else {
            ServerBlockOwnership::Unknown
        };
        let enabled = sites_enabled.join(&name).exists();

        let mut server_name = None;
        let mut listen_port = None;
        let mut document_root = None;
        let mut php_fpm_socket = None;
        let mut ssl_enabled = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("ServerName ") {
                server_name = rest.split_whitespace().next().map(str::to_string);
            } else if let Some(rest) = trimmed.strip_prefix("DocumentRoot ") {
                document_root = rest.split_whitespace().next().map(str::to_string);
            } else if let Some(rest) = trimmed.strip_prefix("<VirtualHost ") {
                if let Some(p) = rest
                    .trim_end_matches('>')
                    .rsplit(':')
                    .next()
                    .and_then(|s| s.parse::<u16>().ok())
                {
                    listen_port = Some(p);
                }
            } else if trimmed.eq_ignore_ascii_case("SSLEngine on") {
                ssl_enabled = true;
            } else if let Some(idx) = trimmed.find("proxy:unix:") {
                let after = &trimmed[idx + "proxy:unix:".len()..];
                if let Some(end) = after.find('|') {
                    php_fpm_socket = Some(after[..end].to_string());
                }
            }
        }

        vhosts.push(DiscoveredApacheVhost {
            name,
            source_file: path.display().to_string(),
            server_name,
            listen_port,
            document_root,
            php_fpm_socket,
            ssl_enabled,
            enabled,
            ownership,
        });
    }
    Ok(vhosts)
}

/// Read-only Apache2 runtime discovery snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApacheRuntimeStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub service_unit: &'static str,
    pub service_state: String,
    pub enabled_modules: Vec<String>,
    pub main_config_path: &'static str,
    pub sites_available_dir: &'static str,
    pub sites_enabled_dir: &'static str,
    pub error_log_path: &'static str,
}

/// Parses `apache2ctl -v` output into a version string (e.g. `Apache/2.4.58`).
#[must_use]
pub fn parse_apache_version(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .find_map(|l| l.trim().strip_prefix("Server version:"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Parses `apache2ctl -M` output into a list of loaded module names.
#[must_use]
pub fn parse_apache_modules(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|l| {
            let trimmed = l.trim();
            if trimmed.starts_with("Loaded Modules:") || trimmed.is_empty() {
                None
            } else {
                trimmed.split_whitespace().next().map(str::to_string)
            }
        })
        .collect()
}

/// Performs read-only Apache2 runtime discovery using allowlisted `apache2ctl`.
pub async fn discover_apache_runtime(
    runner: &dyn CommandRunner,
) -> Result<ApacheRuntimeStatus, WebServerError> {
    let ver_spec = CommandSpec {
        binary: AllowedBinary::Apache2Ctl,
        args: vec!["-v".into()],
        timeout: Duration::from_secs(10),
    };
    let ver_out = match runner.run(&ver_spec).await {
        Ok(out) if out.exit_code == 0 => out,
        Ok(_) | Err(_) => {
            return Ok(ApacheRuntimeStatus {
                installed: false,
                version: None,
                service_unit: "apache2.service",
                service_state: "not_installed".into(),
                enabled_modules: Vec::new(),
                main_config_path: "/etc/apache2/apache2.conf",
                sites_available_dir: "/etc/apache2/sites-available",
                sites_enabled_dir: "/etc/apache2/sites-enabled",
                error_log_path: "/var/log/apache2/error.log",
            });
        }
    };

    let mod_spec = CommandSpec {
        binary: AllowedBinary::Apache2Ctl,
        args: vec!["-M".into()],
        timeout: Duration::from_secs(10),
    };
    let enabled_modules = match runner.run(&mod_spec).await {
        Ok(out) if out.exit_code == 0 => parse_apache_modules(&out.stdout),
        _ => Vec::new(),
    };

    let svc_spec = CommandSpec {
        binary: AllowedBinary::Systemctl,
        args: vec!["is-active".into(), "apache2".into()],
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

    Ok(ApacheRuntimeStatus {
        installed: true,
        version: parse_apache_version(&ver_out.stdout),
        service_unit: "apache2.service",
        service_state,
        enabled_modules,
        main_config_path: "/etc/apache2/apache2.conf",
        sites_available_dir: "/etc/apache2/sites-available",
        sites_enabled_dir: "/etc/apache2/sites-enabled",
        error_log_path: "/var/log/apache2/error.log",
    })
}

#[cfg(test)]
mod tests {
    use super::{
        delete_server_block, detect_ownership, discover_server_blocks, render_server_block_conf,
        upsert_server_block, NginxServerBlockConfig, ServerBlockOwnership, WebServerError,
    };
    use red_union_operation_executor::{CommandOutput, CommandRunner, CommandSpec, ExecutorError};
    use std::future::Future;
    use std::pin::Pin;

    struct OkRunner;
    impl CommandRunner for OkRunner {
        fn run<'a>(
            &'a self,
            _spec: &'a CommandSpec,
        ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>>
        {
            Box::pin(async {
                Ok(CommandOutput {
                    exit_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                })
            })
        }
    }

    #[tokio::test]
    async fn server_block_ownership_discovery_and_crud_work() {
        let base = std::env::temp_dir().join(format!("ru-nginx-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        let ext_path = avail.join("external.conf");
        std::fs::write(
            &ext_path,
            "server {\n    listen 80;\n    server_name ext.local;\n}\n",
        )
        .expect("write external");
        assert_eq!(
            detect_ownership(&std::fs::read_to_string(&ext_path).expect("read")),
            ServerBlockOwnership::External
        );

        let ext_cfg = NginxServerBlockConfig {
            name: "external".into(),
            server_name: "ext.local".into(),
            listen_port: 80,
            root_dir: "/var/www/ext".into(),
            php_fpm_socket: None,
            ssl_cert_path: None,
            ssl_key_path: None,
        };
        assert!(matches!(
            upsert_server_block(&OkRunner, &avail, &ext_cfg).await,
            Err(WebServerError::ConfigValidationFailed(_))
        ));
        assert!(matches!(
            delete_server_block(&OkRunner, &avail, &enabled, "external").await,
            Err(WebServerError::ConfigValidationFailed(_))
        ));

        let managed_cfg = NginxServerBlockConfig {
            name: "app".into(),
            server_name: "app.example.com".into(),
            listen_port: 80,
            root_dir: "/var/www/app".into(),
            php_fpm_socket: Some("/run/php/php8.3-fpm.sock".into()),
            ssl_cert_path: None,
            ssl_key_path: None,
        };
        let conf = render_server_block_conf(&managed_cfg).expect("render");
        assert!(conf.contains("fastcgi_pass unix:/run/php/php8.3-fpm.sock;"));

        upsert_server_block(&OkRunner, &avail, &managed_cfg)
            .await
            .expect("upsert managed");

        let blocks = discover_server_blocks(&avail, &enabled).expect("discover");
        assert_eq!(blocks.len(), 2);
        let app_block = blocks
            .iter()
            .find(|b| b.name == "app.conf")
            .expect("app.conf");
        assert_eq!(app_block.ownership, ServerBlockOwnership::ManagedByRedUnion);
        assert_eq!(app_block.server_name.as_deref(), Some("app.example.com"));
        assert_eq!(
            app_block.php_fpm_socket.as_deref(),
            Some("/run/php/php8.3-fpm.sock")
        );

        delete_server_block(&OkRunner, &avail, &enabled, "app")
            .await
            .expect("delete managed");
        assert!(!avail.join("app.conf").exists());
    }

    #[tokio::test]
    async fn enable_disable_and_stub_status_work() {
        use super::{disable_server_block, enable_server_block, parse_stub_status};

        let base = std::env::temp_dir().join(format!("ru-nginx-en-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        let cfg = NginxServerBlockConfig {
            name: "site1".into(),
            server_name: "site1.local".into(),
            listen_port: 80,
            root_dir: "/var/www/site1".into(),
            php_fpm_socket: None,
            ssl_cert_path: None,
            ssl_key_path: None,
        };
        upsert_server_block(&OkRunner, &avail, &cfg)
            .await
            .expect("upsert");

        enable_server_block(&OkRunner, &avail, &enabled, "site1")
            .await
            .expect("enable");
        assert!(enabled.join("site1.conf").exists());

        disable_server_block(&OkRunner, &avail, &enabled, "site1")
            .await
            .expect("disable");
        assert!(!enabled.join("site1.conf").exists());
        assert!(avail.join("site1.conf").exists());

        let stub = "Active connections: 42 \nserver accepts handled requests\n 100 100 250 \nReading: 1 Writing: 2 Waiting: 39 \n";
        let parsed = parse_stub_status(stub).expect("parse stub_status");
        assert_eq!(parsed.active_connections, 42);
        assert_eq!(parsed.requests, 250);
        assert_eq!(parsed.waiting, 39);
        assert!(parse_stub_status("invalid").is_err());
    }

    #[tokio::test]
    async fn discover_server_blocks_with_includes_distinguishes_active_vs_inactive() {
        use super::discover_server_blocks_with_includes;

        let base = std::env::temp_dir().join(format!("ru-nginx-inc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        let app_conf = avail.join("app.conf");
        std::fs::write(
            &app_conf,
            "# Managed by Red Union\nserver {\n    listen 80;\n    server_name app.local;\n}\n",
        )
        .expect("write app.conf");
        std::fs::copy(&app_conf, enabled.join("app.conf")).expect("copy to enabled");

        let main_conf = base.join("nginx.conf");
        // Main conf does NOT include sites-enabled/app.conf
        std::fs::write(&main_conf, "events {}\n").expect("write nginx.conf");
        let blocks = discover_server_blocks_with_includes(&main_conf, &base, &avail, &enabled)
            .expect("discover");
        assert!(!blocks[0].enabled, "must be inactive when not included");

        // Now include sites-enabled/app.conf
        std::fs::write(&main_conf, "events {}\ninclude sites-enabled/app.conf;\n")
            .expect("write nginx.conf with include");
        let blocks2 = discover_server_blocks_with_includes(&main_conf, &base, &avail, &enabled)
            .expect("discover");
        assert!(blocks2[0].enabled, "must be active when included");
    }

    #[tokio::test]
    async fn collect_stub_status_reads_loopback_http_and_rejects_public_addr() {
        use super::collect_stub_status;
        use tokio::io::AsyncWriteExt;

        assert!(collect_stub_status("10.0.0.5:80", "/stub_status")
            .await
            .is_err());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr").to_string();
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = [0u8; 256];
                let _ = sock.read(&mut req_buf).await;
                let resp = "HTTP/1.1 200 OK\r\nContent-Length: 92\r\n\r\nActive connections: 7 \nserver accepts handled requests\n 20 20 55 \nReading: 1 Writing: 2 Waiting: 4 \n";
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });

        let status = collect_stub_status(&addr, "/stub_status")
            .await
            .expect("collect");
        assert_eq!(status.active_connections, 7);
        assert_eq!(status.requests, 55);
    }

    #[test]
    fn verify_php_fpm_listener_rejects_traversal_and_checks_existence() {
        use super::verify_php_fpm_listener;

        assert!(verify_php_fpm_listener("/run/php/../etc/passwd.sock").is_err());
        assert!(verify_php_fpm_listener("/tmp/evil.sock").is_err());
        let ok = verify_php_fpm_listener("/run/php/php8.3-fpm.sock").expect("valid path");
        assert!(ok.path_valid);
        assert!(!ok.socket_exists);
    }

    #[tokio::test]
    async fn apache_vhost_ownership_crud_and_php_handler_work() {
        use super::{
            delete_apache_vhost, render_apache_vhost_conf, upsert_apache_vhost, ApacheVhostConfig,
        };

        let base = std::env::temp_dir().join(format!("ru-apache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        // External vhost must not be overwritten or deleted
        std::fs::write(
            avail.join("ext.conf"),
            "<VirtualHost *:80>\nServerName ext.local\n</VirtualHost>\n",
        )
        .expect("write ext");
        let ext_cfg = ApacheVhostConfig {
            name: "ext".into(),
            server_name: "ext.local".into(),
            listen_port: 80,
            document_root: "/var/www/ext".into(),
            php_fpm_socket: None,
        };
        assert!(upsert_apache_vhost(&OkRunner, &avail, &ext_cfg)
            .await
            .is_err());
        assert!(delete_apache_vhost(&OkRunner, &avail, &enabled, "ext")
            .await
            .is_err());

        // Managed vhost with PHP-FPM socket
        let managed = ApacheVhostConfig {
            name: "site_a".into(),
            server_name: "site-a.example.com".into(),
            listen_port: 80,
            document_root: "/var/www/site_a".into(),
            php_fpm_socket: Some("/run/php/php8.3-fpm.sock".into()),
        };
        let conf = render_apache_vhost_conf(&managed).expect("render");
        assert!(conf.contains("proxy:unix:/run/php/php8.3-fpm.sock|fcgi://localhost/"));

        upsert_apache_vhost(&OkRunner, &avail, &managed)
            .await
            .expect("upsert");
        assert!(avail.join("site_a.conf").exists());

        super::enable_apache_vhost(&OkRunner, &avail, &enabled, "site_a")
            .await
            .expect("enable");
        assert!(enabled.join("site_a.conf").exists());

        let discovered = super::discover_apache_vhosts(&avail, &enabled).expect("discover");
        assert_eq!(discovered.len(), 2);
        let site_a = discovered
            .iter()
            .find(|v| v.name == "site_a.conf")
            .expect("site_a");
        assert!(site_a.enabled);
        assert_eq!(site_a.ownership, ServerBlockOwnership::ManagedByRedUnion);
        assert_eq!(
            site_a.php_fpm_socket.as_deref(),
            Some("/run/php/php8.3-fpm.sock")
        );

        super::disable_apache_vhost(&OkRunner, &avail, &enabled, "site_a")
            .await
            .expect("disable");
        assert!(!enabled.join("site_a.conf").exists());

        delete_apache_vhost(&OkRunner, &avail, &enabled, "site_a")
            .await
            .expect("delete");
        assert!(!avail.join("site_a.conf").exists());
    }

    #[tokio::test]
    async fn apache_runtime_discovery_parses_version_modules_and_missing_binary() {
        use super::{discover_apache_runtime, parse_apache_modules, parse_apache_version};

        assert_eq!(
            parse_apache_version(
                "Server version: Apache/2.4.58 (Ubuntu)\nServer built: 2024-01-01\n"
            )
            .as_deref(),
            Some("Apache/2.4.58 (Ubuntu)")
        );
        let mods = parse_apache_modules(
            "Loaded Modules:\n core_module (static)\n proxy_fcgi_module (shared)\n",
        );
        assert_eq!(mods, vec!["core_module", "proxy_fcgi_module"]);

        let status = discover_apache_runtime(&OkRunner).await.expect("discover");
        assert!(status.installed);
        assert_eq!(status.service_unit, "apache2.service");
        assert_eq!(status.service_state, "active");
        assert_eq!(status.main_config_path, "/etc/apache2/apache2.conf");
    }
}
