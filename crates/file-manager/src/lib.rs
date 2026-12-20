//! Confined server file-manager primitives for Red Union.
//!
//! Every path accepted by this crate is validated to live inside one of the
//! configured allowlisted roots. Parent-directory traversal (`..`) and symlink
//! escapes are rejected by canonicalizing the nearest existing ancestor before
//! checking containment. No shell is involved: all mutations are direct,
//! bounded filesystem operations.

#[cfg(unix)]
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Maximum bytes returned by a text preview read.
pub const MAX_TEXT_PREVIEW_BYTES: u64 = 256 * 1024;
/// Maximum bytes accepted by a text write operation.
pub const MAX_WRITE_BYTES: usize = 2 * 1024 * 1024;
/// Maximum decoded bytes accepted by an upload operation.
pub const MAX_UPLOAD_BYTES: usize = 32 * 1024 * 1024;
/// Maximum entries walked by recursive operations.
pub const MAX_WALK_ENTRIES: usize = 20_000;
/// Maximum results returned by content or name search.
pub const MAX_SEARCH_RESULTS: usize = 200;
/// Panel-managed recycle bin directory name created inside each allowed root.
pub const RECYCLE_DIR_NAME: &str = ".Recycle_bin";
/// Default Ubuntu filesystem roots exposed by Red Union (full `/` plus quick-jump shortcuts).
pub const DEFAULT_UBUNTU_FILE_ROOTS: &[&str] = &[
    "/",
    "/www",
    "/www/wwwroot",
    "/www/wwwlogs",
    "/www/backup",
    "/www/conf",
    "/redunion",
    "/etc",
    "/home",
    "/root",
    "/var/log",
    "/tmp",
];

/// Errors returned by file-manager operations.
#[derive(Debug, Error)]
pub enum FileError {
    #[error("invalid path: {0}")]
    InvalidPath(String),

    #[error("path is outside allowed roots or contains forbidden traversal")]
    DisallowedPath,

    #[error("path is protected (read-only): {0}")]
    Protected(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("unsupported: {0}")]
    Unsupported(String),

    #[error("resource limit exceeded: {0}")]
    LimitExceeded(String),

    #[error("filesystem I/O error: {0}")]
    Io(#[from] io::Error),
}

/// Allowlisted filesystem roots that bound every file-manager operation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileRoots {
    pub roots: Vec<PathBuf>,
}

impl FileRoots {
    #[must_use]
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self { roots }
    }

    /// Returns full Ubuntu filesystem access (`/`) plus existing standard Ubuntu shortcut roots.
    #[must_use]
    pub fn default_ubuntu_roots() -> Self {
        #[cfg(unix)]
        {
            let mut roots = vec![PathBuf::from("/")];
            for raw in DEFAULT_UBUNTU_FILE_ROOTS.iter().skip(1) {
                let path = PathBuf::from(raw);
                if path.exists() {
                    roots.push(path);
                }
            }
            Self::new(roots)
        }
        #[cfg(not(unix))]
        {
            Self::new(vec![PathBuf::from("/www/wwwroot")])
        }
    }

    /// Loads allowed roots from `RED_UNION_FILE_ROOTS` (`;` or `,` separated).
    /// Defaults to full Ubuntu filesystem access (`/` + standard Ubuntu shortcut roots) when unset.
    #[must_use]
    pub fn from_env() -> Self {
        let raw = std::env::var("RED_UNION_FILE_ROOTS").unwrap_or_default();
        let roots: Vec<PathBuf> = raw
            .split([';', ','])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        if roots.is_empty() {
            Self::default_ubuntu_roots()
        } else {
            Self::new(roots)
        }
    }

    /// Resolves and validates `candidate` as an absolute path contained in an allowed root.
    pub fn confine(&self, candidate: &Path) -> Result<PathBuf, FileError> {
        if candidate.as_os_str().is_empty() {
            return Err(FileError::InvalidPath("path must not be empty".into()));
        }
        let raw = candidate.to_string_lossy();
        if raw.contains('\0') {
            return Err(FileError::InvalidPath("path contains NUL byte".into()));
        }
        if !candidate.is_absolute() {
            return Err(FileError::InvalidPath("path must be absolute".into()));
        }
        for comp in candidate.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(FileError::DisallowedPath);
            }
        }
        if self.roots.is_empty() {
            return Err(FileError::DisallowedPath);
        }

        let normalized = canonicalize_nearest(candidate)?;
        let contained = self.roots.iter().any(|root| {
            let root_norm = canonicalize_nearest(root).unwrap_or_else(|_| root.clone());
            normalized.starts_with(&root_norm)
        });
        if !contained {
            return Err(FileError::DisallowedPath);
        }
        Ok(normalized)
    }

    /// Returns the most specific allowed root that contains `normalized`.
    #[must_use]
    pub fn root_for(&self, normalized: &Path) -> Option<PathBuf> {
        let mut best: Option<(usize, PathBuf)> = None;
        for root in &self.roots {
            let root_norm = canonicalize_nearest(root).unwrap_or_else(|_| root.clone());
            if normalized.starts_with(&root_norm) {
                let depth = root_norm.components().count();
                if best.as_ref().map(|(d, _)| depth > *d).unwrap_or(true) {
                    best = Some((depth, root_norm));
                }
            }
        }
        best.map(|(_, path)| path)
    }

    /// Returns deduplicated display paths for all configured roots in order.
    #[must_use]
    pub fn display_roots(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.roots.len());
        for r in &self.roots {
            let norm = if r.exists() {
                r.canonicalize().unwrap_or_else(|_| r.clone())
            } else {
                r.clone()
            };
            let display = display_path(&norm);
            if !out.contains(&display) {
                out.push(display);
            }
        }
        out
    }

    fn is_root_itself(&self, normalized: &Path) -> bool {
        self.roots.iter().any(|root| {
            let root_norm = canonicalize_nearest(root).unwrap_or_else(|_| root.clone());
            root_norm == normalized
        })
    }
}

fn is_pseudo_kernel_fs(path: &Path) -> bool {
    #[cfg(unix)]
    {
        path.starts_with("/proc") || path.starts_with("/sys") || path.starts_with("/dev")
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

fn is_walk_excluded_fs(path: &Path) -> bool {
    #[cfg(unix)]
    {
        is_pseudo_kernel_fs(path) || path.starts_with("/run")
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

fn is_protected_system_root(path: &Path) -> bool {
    #[cfg(unix)]
    {
        matches!(
            path.to_str(),
            Some(
                "/" | "/bin"
                    | "/sbin"
                    | "/lib"
                    | "/lib32"
                    | "/lib64"
                    | "/libx32"
                    | "/usr"
                    | "/usr/bin"
                    | "/usr/sbin"
                    | "/usr/lib"
                    | "/usr/lib64"
                    | "/boot"
                    | "/proc"
                    | "/sys"
                    | "/dev"
                    | "/run"
                    | "/etc"
                    | "/var"
                    | "/var/www"
                    | "/var/log"
                    | "/opt"
                    | "/home"
                    | "/root"
                    | "/tmp"
                    | "/srv"
                    | "/mnt"
            )
        )
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

fn ensure_not_system_root(path: &Path) -> Result<(), FileError> {
    if is_pseudo_kernel_fs(path) {
        return Err(FileError::Unsupported(
            "modifying pseudo-files in /proc, /sys, or /dev is not supported".into(),
        ));
    }
    if is_protected_system_root(path) {
        return Err(FileError::InvalidInput(format!(
            "cannot modify or delete critical Ubuntu system root directory '{}'",
            display_path(path)
        )));
    }
    Ok(())
}

fn recycle_dir_for_root(roots: &FileRoots, root: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        if matches!(root.to_str(), Some("/" | "/etc" | "/var/log")) {
            let system_recycle_parent = Path::new("/redunion");
            if roots.confine(system_recycle_parent).is_ok() {
                return system_recycle_parent.join("recycle_bin");
            }
        }
    }
    let _ = roots;
    root.join(RECYCLE_DIR_NAME)
}

fn recycle_dirs_for_roots(roots: &FileRoots) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for root in &roots.roots {
        let root_norm = canonicalize_nearest(root).unwrap_or_else(|_| root.clone());
        let recycle = recycle_dir_for_root(roots, &root_norm);
        if !dirs.contains(&recycle) {
            dirs.push(recycle);
        }
    }
    dirs
}

fn move_entry_across_fs(roots: &FileRoots, from: &Path, to: &Path) -> Result<(), FileError> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            let mut budget = WalkBudget::new();
            copy_recursive(roots, from, to, 0, &mut budget)?;
            remove_any(from)?;
            Ok(())
        }
    }
}

/// Converts a path to a clean display string (strips Windows verbatim prefixes).
#[must_use]
pub fn display_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    #[cfg(windows)]
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        if let Some(unc) = rest.strip_prefix(r"UNC\") {
            return format!(r"\\{unc}");
        }
        return rest.replace('\\', "/");
    }
    s.into_owned()
}

fn canonicalize_nearest(path: &Path) -> Result<PathBuf, FileError> {
    let mut missing: Vec<OsString> = Vec::new();
    let mut cur = path.to_path_buf();
    loop {
        if cur.exists() {
            let mut base = cur.canonicalize().map_err(FileError::Io)?;
            for seg in missing.iter().rev() {
                base.push(seg);
            }
            return Ok(base);
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_os_string());
                cur = parent.to_path_buf();
            }
            _ => {
                return Err(FileError::NotFound(format!(
                    "cannot resolve '{}'",
                    path.display()
                )))
            }
        }
    }
}

/// Directory entry metadata returned by `list_directory` and name search.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub protected: bool,
    pub permissions: String,
    pub owner: String,
    pub group: String,
    pub size: Option<u64>,
    pub modified: Option<String>,
}

/// Paged directory listing with totals for the current directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirListing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<FileEntry>,
    pub total_dirs: usize,
    pub total_files: usize,
    pub page: usize,
    pub per_page: usize,
    pub total: usize,
}

/// Result of a bounded directory size calculation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirSize {
    pub path: String,
    pub size: u64,
    pub files: usize,
    pub dirs: usize,
    pub truncated: bool,
}

/// Text/binary preview of a file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilePreview {
    pub path: String,
    pub size: u64,
    pub content: Option<String>,
    pub is_binary: bool,
    pub truncated: bool,
}

/// Content search match.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchMatch {
    pub path: String,
    pub line_number: usize,
    pub line: String,
}

/// Bounded content search outcome.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentSearchResult {
    pub matches: Vec<SearchMatch>,
    pub scanned_files: usize,
    pub truncated: bool,
}

/// Bounded file-name search outcome.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NameSearchResult {
    pub entries: Vec<FileEntry>,
    pub scanned_entries: usize,
    pub truncated: bool,
}

/// Recycle-bin item metadata persisted as `<id>.meta.json` inside `.Recycle_bin`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecycleItem {
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub root: String,
    pub size: u64,
    pub is_dir: bool,
    pub deleted_at: String,
}

/// Outcome of a delete operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteOutcome {
    pub recycled: bool,
    pub recycle_id: Option<String>,
    pub summary: String,
}

/// Outcome of a protection toggle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtectOutcome {
    pub path: String,
    pub protected: bool,
    pub permissions: String,
}

#[cfg(unix)]
fn mode_of(meta: &fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn mode_of(_meta: &fs::Metadata) -> Option<u32> {
    None
}

fn is_protected_meta(meta: &fs::Metadata) -> bool {
    mode_of(meta).map(|m| m & 0o200 == 0).unwrap_or(false)
}

fn format_mode(meta: &fs::Metadata) -> String {
    match mode_of(meta) {
        Some(m) => format!("{:o}", m & 0o777),
        None => "-".to_string(),
    }
}

fn format_modified(meta: &fs::Metadata) -> Option<String> {
    meta.modified().ok().map(|t| {
        let dt: DateTime<Utc> = t.into();
        dt.to_rfc3339_opts(SecondsFormat::Secs, true)
    })
}

#[derive(Debug, Default)]
struct OwnerTables {
    #[cfg(unix)]
    users: HashMap<u32, String>,
    #[cfg(unix)]
    groups: HashMap<u32, String>,
}

impl OwnerTables {
    fn load() -> Self {
        #[allow(unused_mut)]
        let mut tables = Self::default();
        #[cfg(unix)]
        {
            if let Ok(content) = fs::read_to_string("/etc/passwd") {
                for line in content.lines() {
                    let parts: Vec<&str> = line.split(':').collect();
                    if parts.len() >= 3 {
                        if let Ok(uid) = parts[2].parse::<u32>() {
                            tables
                                .users
                                .entry(uid)
                                .or_insert_with(|| parts[0].to_string());
                        }
                    }
                }
            }
            if let Ok(content) = fs::read_to_string("/etc/group") {
                for line in content.lines() {
                    let parts: Vec<&str> = line.split(':').collect();
                    if parts.len() >= 3 {
                        if let Ok(gid) = parts[2].parse::<u32>() {
                            tables
                                .groups
                                .entry(gid)
                                .or_insert_with(|| parts[0].to_string());
                        }
                    }
                }
            }
        }
        tables
    }

    fn owner(&self, meta: &fs::Metadata) -> String {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let uid = meta.uid();
            self.users
                .get(&uid)
                .cloned()
                .unwrap_or_else(|| uid.to_string())
        }
        #[cfg(not(unix))]
        {
            let _ = meta;
            "-".to_string()
        }
    }

    fn group(&self, meta: &fs::Metadata) -> String {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let gid = meta.gid();
            self.groups
                .get(&gid)
                .cloned()
                .unwrap_or_else(|| gid.to_string())
        }
        #[cfg(not(unix))]
        {
            let _ = meta;
            "-".to_string()
        }
    }
}

fn entry_for(path: &Path, meta: &fs::Metadata, owners: &OwnerTables) -> FileEntry {
    let file_type = meta.file_type();
    let is_symlink = file_type.is_symlink();
    let is_dir = file_type.is_dir();
    FileEntry {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: display_path(path),
        is_dir,
        is_symlink,
        protected: !is_symlink && is_protected_meta(meta),
        permissions: format_mode(meta),
        owner: owners.owner(meta),
        group: owners.group(meta),
        size: if is_dir { None } else { Some(meta.len()) },
        modified: format_modified(meta),
    }
}

fn ensure_not_protected(path: &Path, meta: &fs::Metadata) -> Result<(), FileError> {
    if is_protected_meta(meta) {
        return Err(FileError::Protected(display_path(path)));
    }
    Ok(())
}

fn ensure_parent_writable(roots: &FileRoots, target: &Path) -> Result<(), FileError> {
    let Some(parent) = target.parent() else {
        return Err(FileError::InvalidPath(
            "path has no parent directory".into(),
        ));
    };
    let parent_norm = roots.confine(parent)?;
    let meta = fs::symlink_metadata(&parent_norm).map_err(|_| {
        FileError::NotFound(format!("parent directory '{}'", display_path(&parent_norm)))
    })?;
    if !meta.file_type().is_dir() {
        return Err(FileError::InvalidInput(
            "parent path is not a directory".into(),
        ));
    }
    ensure_not_protected(&parent_norm, &meta)?;
    Ok(())
}

/// Lists a directory with paging (matches aaPanel's 100/page default).
pub fn list_directory(
    roots: &FileRoots,
    path: &Path,
    page: usize,
    per_page: usize,
) -> Result<DirListing, FileError> {
    let dir = roots.confine(path)?;
    let meta = fs::symlink_metadata(&dir).map_err(|_| FileError::NotFound(display_path(&dir)))?;
    if !meta.file_type().is_dir() {
        return Err(FileError::InvalidInput("path is not a directory".into()));
    }
    let owners = OwnerTables::load();
    let mut entries: Vec<FileEntry> = Vec::new();
    for item in fs::read_dir(&dir)? {
        let item = item?;
        let entry_path = item.path();
        let Ok(item_meta) = fs::symlink_metadata(&entry_path) else {
            continue;
        };
        entries.push(entry_for(&entry_path, &item_meta, &owners));
    }
    entries.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });

    let total = entries.len();
    let total_dirs = entries.iter().filter(|e| e.is_dir).count();
    let total_files = total - total_dirs;
    let page = page.max(1);
    let per_page = per_page.clamp(1, 500);
    let start = (page - 1).saturating_mul(per_page);
    let paged: Vec<FileEntry> = entries.into_iter().skip(start).take(per_page).collect();
    let parent = dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty() && *p != dir && roots.confine(p).is_ok())
        .map(display_path);

    Ok(DirListing {
        path: display_path(&dir),
        parent,
        entries: paged,
        total_dirs,
        total_files,
        page,
        per_page,
        total,
    })
}

struct WalkBudget {
    entries: usize,
    truncated: bool,
}

impl WalkBudget {
    fn new() -> Self {
        Self {
            entries: 0,
            truncated: false,
        }
    }

    fn take(&mut self) -> bool {
        if self.entries >= MAX_WALK_ENTRIES {
            self.truncated = true;
            return false;
        }
        self.entries += 1;
        true
    }
}

/// Computes the recursive size of a file or directory (bounded walk, no symlink following).
pub fn calculate_directory_size(roots: &FileRoots, path: &Path) -> Result<DirSize, FileError> {
    let target = roots.confine(path)?;
    let meta =
        fs::symlink_metadata(&target).map_err(|_| FileError::NotFound(display_path(&target)))?;
    if !meta.file_type().is_dir() {
        return Ok(DirSize {
            path: display_path(&target),
            size: meta.len(),
            files: 1,
            dirs: 0,
            truncated: false,
        });
    }

    let mut budget = WalkBudget::new();
    let mut size = 0u64;
    let mut files = 0usize;
    let mut dirs = 0usize;
    let mut stack = vec![target.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            if !budget.take() {
                break;
            }
            let p = item.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if m.file_type().is_symlink() || is_walk_excluded_fs(&p) {
                continue;
            }
            if m.file_type().is_dir() {
                dirs += 1;
                stack.push(p);
            } else if m.file_type().is_file() {
                files += 1;
                size = size.saturating_add(m.len());
            }
        }
        if budget.truncated {
            break;
        }
    }

    Ok(DirSize {
        path: display_path(&target),
        size,
        files,
        dirs,
        truncated: budget.truncated,
    })
}

/// Reads a bounded text preview; binary files return `is_binary = true` with no content.
pub fn read_file(roots: &FileRoots, path: &Path, max_bytes: u64) -> Result<FilePreview, FileError> {
    let target = roots.confine(path)?;
    if is_pseudo_kernel_fs(&target) {
        return Err(FileError::Unsupported(
            "reading pseudo-files in /proc, /sys, or /dev is not supported".into(),
        ));
    }
    let meta =
        fs::symlink_metadata(&target).map_err(|_| FileError::NotFound(display_path(&target)))?;
    if meta.file_type().is_dir() {
        return Err(FileError::InvalidInput(
            "cannot read a directory as a file".into(),
        ));
    }
    if meta.file_type().is_symlink() {
        return Err(FileError::Unsupported(
            "reading through symbolic links is not allowed".into(),
        ));
    }
    if !meta.file_type().is_file() {
        return Err(FileError::Unsupported(
            "only regular files can be read".into(),
        ));
    }
    let cap = max_bytes.clamp(1, MAX_TEXT_PREVIEW_BYTES);
    let mut file = fs::File::open(&target)?;
    let mut raw = Vec::new();
    // Read at most one byte past the cap so truncation can be detected without
    // loading an arbitrarily large file fully into memory.
    (&mut file).take(cap + 1).read_to_end(&mut raw)?;
    let truncated = raw.len() as u64 > cap;
    raw.truncate(cap as usize);
    let slice = &raw[..];
    let is_binary = slice.iter().take(1024).any(|b| *b == 0);
    Ok(FilePreview {
        path: display_path(&target),
        size: meta.len(),
        content: if is_binary {
            None
        } else {
            Some(String::from_utf8_lossy(slice).into_owned())
        },
        is_binary,
        truncated,
    })
}

/// Reads raw bytes for download, enforcing `max_bytes`.
pub fn read_bytes(roots: &FileRoots, path: &Path, max_bytes: u64) -> Result<Vec<u8>, FileError> {
    let target = roots.confine(path)?;
    if is_pseudo_kernel_fs(&target) {
        return Err(FileError::Unsupported(
            "downloading pseudo-files in /proc, /sys, or /dev is not supported".into(),
        ));
    }
    let meta =
        fs::symlink_metadata(&target).map_err(|_| FileError::NotFound(display_path(&target)))?;
    if meta.file_type().is_dir() {
        return Err(FileError::InvalidInput(
            "cannot download a directory".into(),
        ));
    }
    if meta.file_type().is_symlink() {
        return Err(FileError::Unsupported(
            "reading through symbolic links is not allowed".into(),
        ));
    }
    if !meta.file_type().is_file() {
        return Err(FileError::Unsupported(
            "only regular files can be downloaded".into(),
        ));
    }
    if meta.len() > max_bytes {
        return Err(FileError::LimitExceeded(format!(
            "file is {} bytes which exceeds the {} byte download limit",
            meta.len(),
            max_bytes
        )));
    }
    Ok(fs::read(&target)?)
}

/// Writes bytes to a contained path (creating parent directories only when requested).
pub fn write_bytes(
    roots: &FileRoots,
    path: &Path,
    bytes: &[u8],
    overwrite: bool,
    create_parents: bool,
) -> Result<String, FileError> {
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(FileError::LimitExceeded(format!(
            "content exceeds the {} byte write limit",
            MAX_UPLOAD_BYTES
        )));
    }
    let target = roots.confine(path)?;
    ensure_not_system_root(&target)?;
    if roots.is_root_itself(&target) {
        return Err(FileError::InvalidInput(
            "cannot write to an allowed root".into(),
        ));
    }
    if let Ok(existing) = fs::symlink_metadata(&target) {
        if existing.file_type().is_dir() {
            return Err(FileError::Conflict(
                "a directory already exists at this path".into(),
            ));
        }
        if existing.file_type().is_symlink() {
            return Err(FileError::Unsupported(
                "writing through symbolic links is not allowed".into(),
            ));
        }
        ensure_not_protected(&target, &existing)?;
        if !overwrite {
            return Err(FileError::Conflict("file already exists".into()));
        }
    }

    let parent = target
        .parent()
        .ok_or_else(|| FileError::InvalidPath("path has no parent".into()))?;
    if !parent.exists() {
        if create_parents {
            let safe_parent = roots.confine(parent)?;
            fs::create_dir_all(&safe_parent)?;
        } else {
            return Err(FileError::NotFound(format!(
                "parent directory '{}' does not exist",
                display_path(parent)
            )));
        }
    }
    ensure_parent_writable(roots, &target)?;
    fs::write(&target, bytes)?;
    Ok(format!(
        "Wrote {} bytes to {}",
        bytes.len(),
        display_path(&target)
    ))
}

/// Creates a new directory (parent must exist). Fails if the path already exists.
pub fn create_directory(roots: &FileRoots, path: &Path) -> Result<String, FileError> {
    let target = roots.confine(path)?;
    ensure_not_system_root(&target)?;
    if roots.is_root_itself(&target) {
        return Err(FileError::Conflict("directory already exists".into()));
    }
    if target.exists() {
        return Err(FileError::Conflict(
            "a file or directory already exists at this path".into(),
        ));
    }
    ensure_parent_writable(roots, &target)?;
    fs::create_dir(&target)?;
    Ok(format!("Created directory {}", display_path(&target)))
}

/// Renames/moves a path inside the allowed roots. Refuses to overwrite existing targets.
pub fn rename_path(roots: &FileRoots, from: &Path, to: &Path) -> Result<String, FileError> {
    let src = roots.confine(from)?;
    let dst = roots.confine(to)?;
    ensure_not_system_root(&src)?;
    ensure_not_system_root(&dst)?;
    if roots.is_root_itself(&src) {
        return Err(FileError::InvalidInput(
            "cannot rename an allowed root".into(),
        ));
    }
    if roots.is_root_itself(&dst) {
        return Err(FileError::Conflict("target is an allowed root".into()));
    }
    let src_meta =
        fs::symlink_metadata(&src).map_err(|_| FileError::NotFound(display_path(&src)))?;
    ensure_not_protected(&src, &src_meta)?;
    ensure_parent_writable(roots, &src)?;
    if src_meta.file_type().is_dir() && dst.starts_with(&src) {
        return Err(FileError::InvalidInput(
            "cannot move a directory into itself".into(),
        ));
    }
    if fs::symlink_metadata(&dst).is_ok() {
        return Err(FileError::Conflict("target path already exists".into()));
    }
    ensure_parent_writable(roots, &dst)?;
    fs::rename(&src, &dst)?;
    Ok(format!(
        "Renamed {} -> {}",
        display_path(&src),
        display_path(&dst)
    ))
}

fn copy_recursive(
    roots: &FileRoots,
    src: &Path,
    dst: &Path,
    depth: usize,
    budget: &mut WalkBudget,
) -> Result<(), FileError> {
    if depth > 64 {
        return Err(FileError::LimitExceeded(
            "copy recursion depth exceeded".into(),
        ));
    }
    let meta = fs::symlink_metadata(src).map_err(|_| FileError::NotFound(display_path(src)))?;
    if meta.file_type().is_symlink() {
        return Err(FileError::Unsupported(
            "copying symbolic links is not allowed".into(),
        ));
    }
    if is_walk_excluded_fs(src) {
        return Err(FileError::Unsupported(
            "copying virtual kernel or runtime filesystems is not allowed".into(),
        ));
    }
    if !budget.take() {
        return Err(FileError::LimitExceeded(format!(
            "copy exceeds {MAX_WALK_ENTRIES} entries"
        )));
    }
    if meta.file_type().is_dir() {
        fs::create_dir(dst)?;
        for item in fs::read_dir(src)? {
            let item = item?;
            let name = item.file_name();
            let child_src = src.join(&name);
            let child_dst = dst.join(&name);
            let _ = roots.confine(&child_dst)?;
            copy_recursive(roots, &child_src, &child_dst, depth + 1, budget)?;
        }
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}

/// Copies a file or directory tree to a new contained path.
pub fn copy_path(roots: &FileRoots, from: &Path, to: &Path) -> Result<String, FileError> {
    let src = roots.confine(from)?;
    let dst = roots.confine(to)?;
    ensure_not_system_root(&src)?;
    ensure_not_system_root(&dst)?;
    if roots.is_root_itself(&src) {
        return Err(FileError::InvalidInput(
            "cannot copy an allowed root".into(),
        ));
    }
    if roots.is_root_itself(&dst) {
        return Err(FileError::Conflict("target is an allowed root".into()));
    }
    let src_meta =
        fs::symlink_metadata(&src).map_err(|_| FileError::NotFound(display_path(&src)))?;
    if src_meta.file_type().is_dir() && dst.starts_with(&src) {
        return Err(FileError::InvalidInput(
            "cannot copy a directory into itself".into(),
        ));
    }
    if fs::symlink_metadata(&dst).is_ok() {
        return Err(FileError::Conflict("target path already exists".into()));
    }
    ensure_parent_writable(roots, &dst)?;
    let mut budget = WalkBudget::new();
    let result = copy_recursive(roots, &src, &dst, 0, &mut budget);
    if result.is_err() {
        let _ = remove_any(&dst);
    }
    result?;
    Ok(format!(
        "Copied {} -> {}",
        display_path(&src),
        display_path(&dst)
    ))
}

/// Moves a file or directory (atomic rename when possible, copy+delete fallback otherwise).
pub fn move_path(roots: &FileRoots, from: &Path, to: &Path) -> Result<String, FileError> {
    match rename_path(roots, from, to) {
        Ok(msg) => Ok(msg),
        Err(FileError::Io(_)) => {
            copy_path(roots, from, to)?;
            let src = roots.confine(from)?;
            remove_any(&src)?;
            Ok(format!(
                "Moved {} -> {}",
                display_path(&src),
                display_path(&roots.confine(to)?)
            ))
        }
        Err(err) => Err(err),
    }
}

fn remove_any(path: &Path) -> Result<(), FileError> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Deletes a contained path, optionally moving it into the root's recycle bin.
pub fn delete_path(
    roots: &FileRoots,
    path: &Path,
    recycle: bool,
) -> Result<DeleteOutcome, FileError> {
    let target = roots.confine(path)?;
    ensure_not_system_root(&target)?;
    if roots.is_root_itself(&target) {
        return Err(FileError::InvalidInput(
            "cannot delete an allowed root".into(),
        ));
    }
    if target
        .file_name()
        .map(|n| n == RECYCLE_DIR_NAME)
        .unwrap_or(false)
    {
        return Err(FileError::InvalidInput(
            "cannot delete the recycle bin directory itself".into(),
        ));
    }
    let meta =
        fs::symlink_metadata(&target).map_err(|_| FileError::NotFound(display_path(&target)))?;
    ensure_not_protected(&target, &meta)?;
    ensure_parent_writable(roots, &target)?;

    if !recycle {
        remove_any(&target)?;
        return Ok(DeleteOutcome {
            recycled: false,
            recycle_id: None,
            summary: format!("Deleted {}", display_path(&target)),
        });
    }

    let root = roots.root_for(&target).ok_or(FileError::DisallowedPath)?;
    let recycle_dir = recycle_dir_for_root(roots, &root);
    fs::create_dir_all(&recycle_dir)?;
    let recycle_norm = roots.confine(&recycle_dir)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| FileError::InvalidInput("path has no file name".into()))?;
    let id = Uuid::new_v4().simple().to_string();
    let stored = recycle_norm.join(format!("{id}__{name}"));
    let is_dir = meta.file_type().is_dir();
    let size = if is_dir {
        calculate_directory_size(roots, &target)?.size
    } else {
        meta.len()
    };
    move_entry_across_fs(roots, &target, &stored)?;
    let item = RecycleItem {
        id: id.clone(),
        name,
        original_path: display_path(&target),
        root: display_path(&root),
        size,
        is_dir,
        deleted_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
    };
    let meta_path = recycle_norm.join(format!("{id}.meta.json"));
    let payload = serde_json::to_vec(&item)
        .map_err(|e| FileError::InvalidInput(format!("recycle metadata encode failed: {e}")))?;
    fs::write(&meta_path, payload)?;
    Ok(DeleteOutcome {
        recycled: true,
        recycle_id: Some(id.clone()),
        summary: format!("Moved {} to recycle bin ({id})", display_path(&target)),
    })
}

fn valid_recycle_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn valid_recycle_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
}

/// Lists recycle-bin items across all allowed roots.
pub fn list_recycle_bin(roots: &FileRoots) -> Result<Vec<RecycleItem>, FileError> {
    let mut items = Vec::new();
    for recycle in recycle_dirs_for_roots(roots) {
        let Ok(read) = fs::read_dir(&recycle) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let Some(stem) = name.strip_suffix(".meta.json") else {
                continue;
            };
            if !valid_recycle_id(stem) {
                continue;
            }
            let Ok(raw) = fs::read(&path) else {
                continue;
            };
            let Ok(item) = serde_json::from_slice::<RecycleItem>(&raw) else {
                continue;
            };
            if !valid_recycle_name(&item.name) {
                continue;
            }
            let stored = recycle.join(format!("{}__{}", item.id, item.name));
            if stored.exists() {
                items.push(item);
            }
        }
    }
    items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
    Ok(items)
}

fn locate_recycle_meta(
    roots: &FileRoots,
    id: &str,
) -> Result<(PathBuf, PathBuf, RecycleItem), FileError> {
    if !valid_recycle_id(id) {
        return Err(FileError::InvalidInput("invalid recycle item id".into()));
    }
    for recycle in recycle_dirs_for_roots(roots) {
        let meta_path = recycle.join(format!("{id}.meta.json"));
        if meta_path.exists() {
            let raw = fs::read(&meta_path)?;
            let item: RecycleItem = serde_json::from_slice(&raw)
                .map_err(|e| FileError::InvalidInput(format!("corrupt recycle metadata: {e}")))?;
            if !valid_recycle_name(&item.name) {
                return Err(FileError::InvalidInput("unsafe recycle item name".into()));
            }
            let stored = recycle.join(format!("{id}__{}", item.name));
            return Ok((meta_path, stored, item));
        }
    }
    Err(FileError::NotFound(format!(
        "recycle item '{id}' not found"
    )))
}

/// Restores a recycle-bin item to its original path (fails if the path already exists).
pub fn restore_recycle_item(roots: &FileRoots, id: &str) -> Result<String, FileError> {
    let (meta_path, stored, item) = locate_recycle_meta(roots, id)?;
    if !stored.exists() {
        let _ = fs::remove_file(&meta_path);
        return Err(FileError::NotFound(format!(
            "recycle item '{id}' payload is missing"
        )));
    }
    let original = PathBuf::from(&item.original_path);
    let target = roots.confine(&original)?;
    if fs::symlink_metadata(&target).is_ok() {
        return Err(FileError::Conflict(
            "original path already exists; remove it before restoring".into(),
        ));
    }
    if let Some(parent) = target.parent() {
        let safe_parent = roots.confine(parent)?;
        fs::create_dir_all(&safe_parent)?;
    }
    move_entry_across_fs(roots, &stored, &target)?;
    let _ = fs::remove_file(&meta_path);
    Ok(format!(
        "Restored {} -> {}",
        item.name,
        display_path(&target)
    ))
}

/// Permanently deletes a single recycle-bin item.
pub fn purge_recycle_item(roots: &FileRoots, id: &str) -> Result<String, FileError> {
    let (meta_path, stored, item) = locate_recycle_meta(roots, id)?;
    if stored.exists() {
        remove_any(&stored)?;
    }
    let _ = fs::remove_file(&meta_path);
    Ok(format!("Permanently deleted recycle item '{}'", item.name))
}

/// Permanently empties one root's recycle bin (or all roots when `root` is `None`).
pub fn empty_recycle_bin(roots: &FileRoots, root: Option<&Path>) -> Result<String, FileError> {
    let selected: Vec<PathBuf> = match root {
        Some(r) => {
            let root_norm = canonicalize_nearest(r)?;
            vec![recycle_dir_for_root(roots, &root_norm)]
        }
        None => recycle_dirs_for_roots(roots),
    };
    let mut removed = 0usize;
    for recycle in selected {
        let Ok(read) = fs::read_dir(&recycle) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if remove_any(&path).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(format!("Emptied recycle bin ({removed} entries removed)"))
}

/// Applies a 7-bit permission mode (`0..=0o777`) to a path, optionally recursively.
pub fn chmod_path(
    roots: &FileRoots,
    path: &Path,
    mode: u32,
    recursive: bool,
) -> Result<String, FileError> {
    if mode > 0o777 {
        return Err(FileError::InvalidInput(
            "mode must be an octal value between 000 and 777".into(),
        ));
    }
    let target = roots.confine(path)?;
    ensure_not_system_root(&target)?;
    if roots.is_root_itself(&target) {
        return Err(FileError::InvalidInput(
            "cannot chmod an allowed root".into(),
        ));
    }
    if !target.exists() {
        return Err(FileError::NotFound(display_path(&target)));
    }
    apply_mode(&target, mode, recursive, 0, &mut WalkBudget::new())?;
    Ok(format!(
        "Changed permissions of {} to {:o}",
        display_path(&target),
        mode
    ))
}

fn apply_mode(
    path: &Path,
    mode: u32,
    recursive: bool,
    depth: usize,
    budget: &mut WalkBudget,
) -> Result<(), FileError> {
    if depth > 64 {
        return Err(FileError::LimitExceeded(
            "chmod recursion depth exceeded".into(),
        ));
    }
    if !budget.take() {
        return Err(FileError::LimitExceeded(format!(
            "chmod exceeds {MAX_WALK_ENTRIES} entries"
        )));
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode, recursive);
        Err(FileError::Unsupported(
            "changing POSIX permissions is only supported on Linux hosts".into(),
        ))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = fs::symlink_metadata(path)?;
        if is_walk_excluded_fs(path) {
            return Ok(());
        }
        if !meta.file_type().is_symlink() {
            fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
        }
        if recursive && meta.file_type().is_dir() {
            for item in fs::read_dir(path)? {
                let item = item?;
                apply_mode(&item.path(), mode, true, depth + 1, budget)?;
            }
        }
        Ok(())
    }
}

/// Toggles the panel "protected" (read-only owner) flag on a path.
pub fn protect_path(
    roots: &FileRoots,
    path: &Path,
    protected: bool,
) -> Result<ProtectOutcome, FileError> {
    let target = roots.confine(path)?;
    ensure_not_system_root(&target)?;
    if roots.is_root_itself(&target) {
        return Err(FileError::InvalidInput(
            "cannot modify an allowed root".into(),
        ));
    }
    let meta =
        fs::symlink_metadata(&target).map_err(|_| FileError::NotFound(display_path(&target)))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.file_type().is_symlink() {
            return Err(FileError::Unsupported(
                "cannot change protection on a symbolic link".into(),
            ));
        }
        let current = meta.permissions().mode() & 0o777;
        let new_mode = if protected {
            current & !0o200
        } else {
            current | 0o200
        };
        fs::set_permissions(&target, fs::Permissions::from_mode(new_mode))?;
        Ok(ProtectOutcome {
            path: display_path(&target),
            protected: new_mode & 0o200 == 0,
            permissions: format!("{new_mode:o}"),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = (protected, &meta);
        Err(FileError::Unsupported(
            "file protection is only supported on Linux hosts".into(),
        ))
    }
}

fn is_probably_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(1024).any(|b| *b == 0)
}

/// Searches text file contents recursively under `dir` (case-insensitive substring).
pub fn search_file_contents(
    roots: &FileRoots,
    dir: &Path,
    query: &str,
    include_subdirs: bool,
    max_results: usize,
) -> Result<ContentSearchResult, FileError> {
    let base = roots.confine(dir)?;
    let query = query.trim();
    if query.is_empty() || query.len() > 200 || query.contains('\0') {
        return Err(FileError::InvalidInput(
            "search query must be 1..=200 characters".into(),
        ));
    }
    let needle = query.to_ascii_lowercase();
    let limit = max_results.clamp(1, MAX_SEARCH_RESULTS);
    let mut matches = Vec::new();
    let mut scanned_files = 0usize;
    let mut truncated = false;

    let mut stack = vec![base];
    while let Some(current) = stack.pop() {
        let Ok(read) = fs::read_dir(&current) else {
            continue;
        };
        for item in read.flatten() {
            if matches.len() >= limit || scanned_files >= MAX_WALK_ENTRIES {
                truncated = true;
                break;
            }
            let path = item.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || is_walk_excluded_fs(&path) {
                continue;
            }
            if meta.file_type().is_dir() {
                if include_subdirs {
                    let name = item.file_name();
                    if name != RECYCLE_DIR_NAME {
                        stack.push(path);
                    }
                }
                continue;
            }
            if !meta.file_type().is_file() || meta.len() > 1024 * 1024 {
                continue;
            }
            scanned_files += 1;
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            if is_probably_binary(&bytes) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            for (idx, line) in text.lines().enumerate() {
                if line.to_ascii_lowercase().contains(&needle) {
                    let snippet: String = line.chars().take(300).collect();
                    matches.push(SearchMatch {
                        path: display_path(&path),
                        line_number: idx + 1,
                        line: snippet,
                    });
                    if matches.len() >= limit {
                        truncated = true;
                        break;
                    }
                }
            }
        }
        if truncated && matches.len() >= limit {
            break;
        }
    }

    Ok(ContentSearchResult {
        matches,
        scanned_files,
        truncated,
    })
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Searches entry names under `dir` using `*` and `?` wildcards (case-insensitive).
pub fn search_file_names(
    roots: &FileRoots,
    dir: &Path,
    pattern: &str,
    include_subdirs: bool,
    max_results: usize,
) -> Result<NameSearchResult, FileError> {
    let base = roots.confine(dir)?;
    let pattern = pattern.trim().to_ascii_lowercase();
    if pattern.is_empty() || pattern.len() > 128 || pattern.contains('\0') {
        return Err(FileError::InvalidInput(
            "name pattern must be 1..=128 characters".into(),
        ));
    }
    let limit = max_results.clamp(1, MAX_SEARCH_RESULTS);
    let owners = OwnerTables::load();
    let mut entries = Vec::new();
    let mut scanned_entries = 0usize;
    let mut truncated = false;
    let mut stack = vec![base];

    while let Some(current) = stack.pop() {
        let Ok(read) = fs::read_dir(&current) else {
            continue;
        };
        for item in read.flatten() {
            if entries.len() >= limit || scanned_entries >= MAX_WALK_ENTRIES {
                truncated = true;
                break;
            }
            scanned_entries += 1;
            let path = item.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let name = item.file_name().to_string_lossy().into_owned();
            if wildcard_match(&pattern, &name.to_ascii_lowercase()) {
                entries.push(entry_for(&path, &meta, &owners));
                if entries.len() >= limit {
                    truncated = true;
                    break;
                }
            }
            if include_subdirs
                && meta.file_type().is_dir()
                && name != RECYCLE_DIR_NAME
                && !is_walk_excluded_fs(&path)
            {
                stack.push(path);
            }
        }
        if truncated && entries.len() >= limit {
            break;
        }
    }

    Ok(NameSearchResult {
        entries,
        scanned_entries,
        truncated,
    })
}

/// Validates that a path is an existing directory inside the allowed roots.
pub fn ensure_directory(roots: &FileRoots, path: &Path) -> Result<PathBuf, FileError> {
    let dir = roots.confine(path)?;
    let meta = fs::symlink_metadata(&dir).map_err(|_| FileError::NotFound(display_path(&dir)))?;
    if !meta.file_type().is_dir() {
        return Err(FileError::InvalidInput(format!(
            "'{}' is not a directory",
            display_path(&dir)
        )));
    }
    Ok(dir)
}

/// Extracts the parent directory and file name from a confined target path.
pub fn split_confined_target(
    roots: &FileRoots,
    directory: &Path,
    filename: &str,
) -> Result<PathBuf, FileError> {
    if filename.is_empty()
        || filename.len() > 255
        || filename == "."
        || filename == ".."
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains('\0')
    {
        return Err(FileError::InvalidInput(
            "filename must be a single safe path segment".into(),
        ));
    }
    let dir = ensure_directory(roots, directory)?;
    roots.confine(&dir.join(filename))
}

/// Rejects any path containing a control character; used for archive argument safety.
pub fn assert_safe_path_chars(path: &Path) -> Result<(), FileError> {
    let s = path.to_string_lossy();
    if s.starts_with('-') || s.contains('\n') || s.contains('\r') || s.contains('\0') {
        return Err(FileError::InvalidPath(
            "path contains unsafe characters".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (FileRoots, PathBuf) {
        let root = std::env::temp_dir().join(format!("ru-fm-{}", Uuid::new_v4()));
        let inner = root.join("site");
        fs::create_dir_all(&inner).expect("mkdir");
        (FileRoots::new(vec![root.clone()]), inner)
    }

    #[test]
    fn confines_paths_and_rejects_traversal_and_outside_paths() {
        let (roots, inner) = setup();
        let ok = roots.confine(&inner.join("a.txt")).expect("inside");
        assert!(ok.starts_with(inner.canonicalize().expect("canon")));

        assert!(matches!(
            roots.confine(Path::new("relative/path")),
            Err(FileError::InvalidPath(_))
        ));
        let trav = inner.join("..").join("..").join("etc");
        assert!(matches!(
            roots.confine(&trav),
            Err(FileError::DisallowedPath)
        ));
        let outside = std::env::temp_dir().join("ru-fm-outside.txt");
        assert!(matches!(
            roots.confine(&outside),
            Err(FileError::DisallowedPath)
        ));
        let root = roots.roots[0].clone();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn crud_listing_search_and_recycle_roundtrip() {
        let (roots, inner) = setup();
        let file = inner.join("index.php");
        write_bytes(&roots, &file, b"hello world\nsecond line", false, false).expect("write");
        assert!(matches!(
            write_bytes(&roots, &file, b"x", false, false),
            Err(FileError::Conflict(_))
        ));
        create_directory(&roots, &inner.join("assets")).expect("mkdir");
        let listing = list_directory(&roots, &inner, 1, 100).expect("list");
        assert_eq!(listing.total_dirs, 1);
        assert_eq!(listing.total_files, 1);
        assert_eq!(listing.entries[0].name, "assets");

        let preview = read_file(&roots, &file, MAX_TEXT_PREVIEW_BYTES).expect("read");
        assert!(preview
            .content
            .as_deref()
            .unwrap_or_default()
            .contains("hello world"));

        let found = search_file_contents(&roots, &inner, "SECOND", true, 10).expect("search");
        assert_eq!(found.matches.len(), 1);
        assert_eq!(found.matches[0].line_number, 2);

        let names = search_file_names(&roots, &inner, "*.php", true, 10).expect("names");
        assert_eq!(names.entries.len(), 1);

        let size = calculate_directory_size(&roots, &inner).expect("size");
        assert!(size.size > 0);

        rename_path(&roots, &file, &inner.join("app.php")).expect("rename");
        copy_path(&roots, &inner.join("app.php"), &inner.join("copy.php")).expect("copy");
        move_path(&roots, &inner.join("copy.php"), &inner.join("moved.php")).expect("move");
        assert!(inner.join("moved.php").exists());

        let outcome = delete_path(&roots, &inner.join("moved.php"), true).expect("delete recycle");
        assert!(outcome.recycled);
        let items = list_recycle_bin(&roots).expect("recycle list");
        assert_eq!(items.len(), 1);
        let id = items[0].id.clone();
        restore_recycle_item(&roots, &id).expect("restore");
        assert!(inner.join("moved.php").exists());

        let outcome2 = delete_path(&roots, &inner.join("moved.php"), true).expect("delete2");
        purge_recycle_item(&roots, &outcome2.recycle_id.expect("id")).expect("purge");
        assert!(list_recycle_bin(&roots).expect("list").is_empty());

        let _ = fs::remove_dir_all(&roots.roots[0]);
    }

    #[test]
    fn delete_without_recycle_removes_and_root_is_protected() {
        let (roots, inner) = setup();
        let file = inner.join("temp.txt");
        write_bytes(&roots, &file, b"data", false, false).expect("write");
        let out = delete_path(&roots, &file, false).expect("delete");
        assert!(!out.recycled);
        assert!(!file.exists());

        let root = roots.roots[0].clone();
        assert!(matches!(
            delete_path(&roots, &root, false),
            Err(FileError::InvalidInput(_))
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protected_file_blocks_mutation_until_unprotected() {
        let (roots, inner) = setup();
        let file = inner.join("guard.txt");
        write_bytes(&roots, &file, b"v1", false, false).expect("write");
        #[cfg(unix)]
        {
            let out = protect_path(&roots, &file, true).expect("protect");
            assert!(out.protected);
            assert!(matches!(
                write_bytes(&roots, &file, b"v2", true, false),
                Err(FileError::Protected(_))
            ));
            assert!(matches!(
                delete_path(&roots, &file, false),
                Err(FileError::Protected(_))
            ));
            let out2 = protect_path(&roots, &file, false).expect("unprotect");
            assert!(!out2.protected);
            write_bytes(&roots, &file, b"v2", true, false).expect("write after unprotect");
        }
        let _ = fs::remove_dir_all(&roots.roots[0]);
    }

    #[test]
    fn chmod_rejects_out_of_range_modes_and_platform_without_unix_returns_unsupported() {
        let (roots, inner) = setup();
        let file = inner.join("perm.txt");
        write_bytes(&roots, &file, b"x", false, false).expect("write");
        assert!(matches!(
            chmod_path(&roots, &file, 0o4755, false),
            Err(FileError::InvalidInput(_))
        ));
        #[cfg(unix)]
        {
            chmod_path(&roots, &file, 0o600, false).expect("chmod");
        }
        #[cfg(not(unix))]
        {
            assert!(matches!(
                chmod_path(&roots, &file, 0o600, false),
                Err(FileError::Unsupported(_))
            ));
        }
        let _ = fs::remove_dir_all(&roots.roots[0]);
    }

    #[test]
    fn wildcard_matcher_handles_star_and_question_mark() {
        assert!(wildcard_match("*.php", "index.php"));
        assert!(wildcard_match("index.???", "index.php"));
        assert!(!wildcard_match("*.php", "index.html"));
    }

    #[test]
    fn nested_roots_pick_most_specific_root_and_allow_parent_navigation() {
        let base = std::env::temp_dir().join(format!("ru-fm-nested-{}", Uuid::new_v4()));
        let sub = base.join("sub");
        fs::create_dir_all(&sub).expect("mkdir");
        let roots = FileRoots::new(vec![base.clone(), sub.clone()]);

        let sub_canon = sub.canonicalize().expect("canon sub");
        let base_canon = base.canonicalize().expect("canon base");
        assert_eq!(roots.root_for(&sub_canon.join("a.txt")), Some(sub_canon));

        let listing = list_directory(&roots, &sub, 1, 100).expect("list sub");
        assert_eq!(listing.parent, Some(display_path(&base_canon)));

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn default_ubuntu_roots_include_system_root_and_protect_critical_os_dirs() {
        let roots = FileRoots::default_ubuntu_roots();
        let display = roots.display_roots();
        assert_eq!(display.first().map(String::as_str), Some("/"));
        assert!(roots.confine(Path::new("/etc")).is_ok());
        assert!(roots.confine(Path::new("/var")).is_ok());
        assert!(matches!(
            roots.confine(Path::new("/etc/../shadow")),
            Err(FileError::DisallowedPath)
        ));
        assert!(matches!(
            delete_path(&roots, Path::new("/"), false),
            Err(FileError::InvalidInput(_))
        ));
        assert!(matches!(
            delete_path(&roots, Path::new("/etc"), false),
            Err(FileError::InvalidInput(_))
        ));
        if Path::new("/dev/null").exists() {
            assert!(matches!(
                read_file(&roots, Path::new("/dev/null"), MAX_TEXT_PREVIEW_BYTES),
                Err(FileError::Unsupported(_))
            ));
        }
    }
}
