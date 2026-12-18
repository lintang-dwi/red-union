//! Versioned REST API routes (`/api/v1`).

pub mod agent;
pub mod applications;
pub mod auth;
pub mod dns;
pub mod error;
pub mod health;
pub mod jobs;
pub mod manifests;
pub mod monitoring;
pub mod nodes;
pub mod websites;

use axum::routing::{delete, get, post};
use axum::Router;

use crate::app::AppState;

/// Builds the `/api/v1` router.
pub fn v1_router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health::health_check))
        .route("/setup/status", get(auth::setup_status))
        .route("/setup/initialize", post(auth::setup_initialize))
        .route("/auth/login", post(auth::login))
        .route("/auth/me", get(auth::me))
        .route("/nodes", get(nodes::list_nodes))
        .route(
            "/nodes/{node_id}/capabilities",
            get(nodes::get_node_capabilities).put(nodes::update_node_capabilities),
        )
        .route("/dns/zones", get(dns::list_zones).post(dns::create_zone))
        .route(
            "/dns/zones/{zone_id}/records",
            get(dns::list_records).post(dns::create_record),
        )
        .route(
            "/dns/zones/{zone_id}/records/{record_id}",
            delete(dns::delete_record),
        )
        .route("/nodes/{node_id}/revoke", post(agent::revoke_agent))
        .route("/enrollment-tokens", post(agent::create_enrollment_token))
        .route("/agent/enroll", post(agent::enroll_agent))
        .route("/agent/heartbeat", post(agent::agent_heartbeat))
        .route("/agent/jobs/{node_id}", get(agent::pull_agent_jobs))
        .route("/agent/jobs/{job_id}/report", post(agent::report_agent_job))
        .route("/manifests", get(manifests::list_manifests))
        .route(
            "/software/installed",
            get(manifests::get_installed_software),
        )
        .route("/applications", get(applications::list_applications))
        .route(
            "/redis/keys",
            get(applications::list_redis_keys)
                .post(applications::set_redis_key)
                .delete(applications::delete_redis_key),
        )
        .route(
            "/websites/{slug}/vhost",
            get(applications::get_website_vhost).put(applications::save_website_vhost),
        )
        .route("/websites/{slug}/logs", get(applications::get_website_logs))
        .route(
            "/applications/redis-server/info",
            get(applications::get_redis_info),
        )
        .route(
            "/applications/{id}/db-status",
            get(applications::get_db_server_status),
        )
        .route(
            "/applications/{id}/capabilities",
            get(applications::get_capabilities),
        )
        .route("/applications/{id}/status", get(applications::get_status))
        .route("/applications/{id}/health", get(applications::get_health))
        .route("/applications/{id}/logs", get(applications::get_logs))
        .route(
            "/applications/{id}/config",
            get(applications::get_config).put(applications::save_config),
        )
        .route(
            "/applications/{id}/config/validate",
            post(applications::validate_config),
        )
        .route(
            "/applications/{id}/config/history",
            get(applications::list_config_history),
        )
        .route(
            "/applications/{id}/config/restore",
            post(applications::restore_config),
        )
        .route("/monitoring", get(monitoring::get_monitoring))
        .route("/audit", get(manifests::list_audit_events))
        .route("/jobs", get(jobs::list_jobs).post(jobs::create_job))
        .route("/jobs/stream", get(jobs::stream_jobs))
        .route(
            "/websites",
            get(websites::list_websites).post(websites::create_website),
        )
        .route(
            "/websites/{website_id}/ssl",
            post(websites::issue_website_ssl),
        )
        .route(
            "/websites/{website_id}/health",
            post(websites::check_website_health),
        )
}
