//! Entrypoint for the Red Union Control Plane server.

mod api;
mod app;
mod config;
mod jobs;
mod local_node;

use std::path::Path;

use anyhow::Context;
use red_union_auth::Role;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use crate::api::auth::ensure_bootstrap_user;
use crate::app::{build_router, AppState};
use crate::config::ControlPlaneConfig;
use crate::jobs::ExecutionTarget;
use crate::local_node::LocalNodeAdapter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let cfg = ControlPlaneConfig::from_env()?;
    ensure_sqlite_parent_dir(&cfg.database_url)?;

    let pool = red_union_database::connect_and_migrate(&cfg.database_url)
        .await
        .context("failed to initialize Control Plane database")?;

    if let Some(admin_pass) = cfg.bootstrap_admin_password.as_deref() {
        if let Err(err) = ensure_bootstrap_user(&pool, "admin", admin_pass, Role::Admin).await {
            tracing::warn!(error = ?err, "failed to bootstrap admin user");
        }
    }

    let os_info = AppState::detect_os_info();
    let master = red_union_database::ensure_master_node(
        &pool,
        &cfg.master_hostname,
        &os_info.id,
        &os_info.version_id,
    )
    .await
    .context("failed to register Master local node")?;

    tracing::info!(
        node_id = %master.id,
        hostname = %master.hostname,
        execution_target = ?ExecutionTarget::for_node_role(master.role),
        execution_mode = LocalNodeAdapter::mode_label(),
        "Master local node ready"
    );

    let state = AppState::new(pool, cfg.manifests_dir, os_info);
    let router = build_router(state, &cfg.cors_origin);
    let listener = TcpListener::bind(cfg.bind_addr)
        .await
        .with_context(|| format!("failed to bind {}", cfg.bind_addr))?;

    tracing::info!(bind_addr = %cfg.bind_addr, "Red Union Control Plane listening");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("HTTP server terminated with error")?;

    Ok(())
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,red_union_control_plane=debug"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .init();
}

fn ensure_sqlite_parent_dir(database_url: &str) -> anyhow::Result<()> {
    if let Some(raw_path) = database_url.strip_prefix("sqlite://") {
        let file_part = raw_path.split('?').next().unwrap_or(raw_path);
        if file_part != ":memory:" {
            if let Some(parent) = Path::new(file_part).parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).with_context(|| {
                        format!("failed to create database directory {}", parent.display())
                    })?;
                }
            }
        }
    }
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::warn!(error = %err, "failed to listen for Ctrl+C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(err) => {
                tracing::warn!(error = %err, "failed to listen for SIGTERM");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    tracing::info!("shutdown signal received");
}
