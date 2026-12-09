//! Configuration loading for the Red Union Control Plane.

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;

/// Runtime configuration parsed from environment variables with safe defaults.
#[derive(Debug, Clone)]
pub struct ControlPlaneConfig {
    pub bind_addr: SocketAddr,
    pub database_url: String,
    pub master_hostname: String,
    pub cors_origin: String,
    pub manifests_dir: PathBuf,
    pub bootstrap_admin_password: Option<String>,
}

impl ControlPlaneConfig {
    /// Loads configuration from environment variables.
    pub fn from_env() -> anyhow::Result<Self> {
        let bind_raw =
            std::env::var("RED_UNION_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
        let bind_addr: SocketAddr = bind_raw
            .parse()
            .with_context(|| format!("invalid RED_UNION_BIND_ADDR: {bind_raw}"))?;

        let database_url = std::env::var("RED_UNION_DATABASE_URL")
            .unwrap_or_else(|_| "sqlite://./data/red-union.db?mode=rwc".to_string());

        let master_hostname =
            std::env::var("RED_UNION_MASTER_NAME").unwrap_or_else(|_| "master-local".to_string());

        let cors_origin = std::env::var("RED_UNION_CORS_ORIGIN")
            .unwrap_or_else(|_| "http://localhost:5173".to_string());

        let manifests_dir = PathBuf::from(
            std::env::var("RED_UNION_MANIFESTS_DIR").unwrap_or_else(|_| "./manifests".to_string()),
        );

        let bootstrap_admin_password = std::env::var("RED_UNION_BOOTSTRAP_ADMIN_PASSWORD")
            .ok()
            .filter(|p| !p.is_empty());

        Ok(Self {
            bind_addr,
            database_url,
            master_hostname,
            cors_origin,
            manifests_dir,
            bootstrap_admin_password,
        })
    }
}
