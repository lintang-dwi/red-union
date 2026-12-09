//! Native Linux system adapters (`systemd`, OS release detection, safe config writes).

use std::path::{Path, PathBuf};

use red_union_security::{validate_contained_path, SecurityError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Supported Linux distributions in Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsReleaseInfo {
    pub id: String,
    pub version_id: String,
    pub codename: String,
}

impl OsReleaseInfo {
    /// Returns `true` if the OS is Ubuntu 22.04 LTS or Ubuntu 24.04 LTS.
    #[must_use]
    pub fn is_supported_ubuntu(&self) -> bool {
        self.id == "ubuntu" && matches!(self.version_id.as_str(), "22.04" | "24.04")
    }

    /// Returns `true` if the OS is a supported Ubuntu or Debian LTS release.
    #[must_use]
    pub fn is_supported_linux(&self) -> bool {
        self.is_supported_ubuntu()
            || (self.id == "debian" && matches!(self.version_id.as_str(), "12" | "13"))
    }
}

/// Errors returned by system adapter helpers.
#[derive(Debug, Error)]
pub enum SystemAdapterError {
    #[error("security policy rejected operation: {0}")]
    Security(#[from] SecurityError),

    #[error("filesystem I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Parses `/etc/os-release` key=value content into `OsReleaseInfo`.
#[must_use]
pub fn parse_os_release(content: &str) -> OsReleaseInfo {
    let mut id = String::new();
    let mut version_id = String::new();
    let mut codename = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            let clean = v.trim_matches('"').trim_matches('\'').to_string();
            match k {
                "ID" => id = clean,
                "VERSION_ID" => version_id = clean,
                "VERSION_CODENAME" => codename = clean,
                _ => {}
            }
        }
    }

    OsReleaseInfo {
        id,
        version_id,
        codename,
    }
}

/// Atomically writes a configuration file inside `allowed_roots`, preserving any
/// existing file at `<target>.bak` so a failed config validation can roll back.
pub fn write_with_backup(
    target: &Path,
    allowed_roots: &[&Path],
    content: &[u8],
) -> Result<Option<PathBuf>, SystemAdapterError> {
    let safe_target = validate_contained_path(target, allowed_roots)?;
    let backup = if safe_target.exists() {
        let bak_path = PathBuf::from(format!("{}.bak", safe_target.display()));
        std::fs::copy(&safe_target, &bak_path)?;
        Some(bak_path)
    } else {
        None
    };

    let tmp_path = PathBuf::from(format!("{}.tmp", safe_target.display()));
    std::fs::write(&tmp_path, content)?;
    std::fs::rename(&tmp_path, &safe_target)?;
    Ok(backup)
}

/// Restores `<target>.bak` over `target` when configuration validation fails.
pub fn restore_backup(target: &Path, backup: &Path) -> Result<(), SystemAdapterError> {
    std::fs::copy(backup, target)?;
    let _ = std::fs::remove_file(backup);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_os_release, restore_backup, write_with_backup};

    #[test]
    fn parses_ubuntu_22_04_and_24_04_os_release() {
        let u24 = parse_os_release("ID=ubuntu\nVERSION_ID=\"24.04\"\nVERSION_CODENAME=noble\n");
        assert!(u24.is_supported_ubuntu());
        assert_eq!(u24.codename, "noble");

        let u22 = parse_os_release("ID=ubuntu\nVERSION_ID=\"22.04\"\nVERSION_CODENAME=jammy\n");
        assert!(u22.is_supported_ubuntu());

        let other = parse_os_release("ID=centos\nVERSION_ID=\"7\"\n");
        assert!(!other.is_supported_ubuntu());
    }

    #[test]
    fn write_with_backup_and_restore_preserves_last_known_good() {
        let dir = std::env::temp_dir().join(format!("ru-sys-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg = dir.join("nginx.conf");
        std::fs::write(&cfg, b"valid-config").expect("seed");

        let bak = write_with_backup(&cfg, &[dir.as_path()], b"broken-config")
            .expect("write")
            .expect("backup created");
        assert_eq!(std::fs::read(&cfg).expect("read"), b"broken-config");

        restore_backup(&cfg, &bak).expect("restore");
        assert_eq!(std::fs::read(&cfg).expect("read restored"), b"valid-config");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
