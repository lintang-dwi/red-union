//! Versioned REST API routes (`/api/v1`).

pub mod agent;
pub mod applications;
pub mod auth;
pub mod dns;
pub mod error;
pub mod files;
pub mod health;
pub mod jobs;
pub mod manifests;
pub mod monitoring;
pub mod nodes;
pub mod op_runner;
pub mod site_tabs;
pub mod websites;

#[cfg(test)]
mod api_feature_tests;

use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post, put};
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
            post(site_tabs::issue_site_ssl)
                .get(site_tabs::get_site_ssl)
                .put(site_tabs::update_site_ssl),
        )
        .route(
            "/websites/{website_id}/ssl/renew",
            post(site_tabs::renew_site_ssl),
        )
        .route(
            "/websites/{website_id}/health",
            post(websites::check_website_health),
        )
        .route("/files/roots", get(files::list_file_roots))
        .route("/files", get(files::list_files))
        .route("/files/size", get(files::file_size))
        .route("/files/content", get(files::file_content))
        .route("/files/download", get(files::file_download))
        .route("/files/search", get(files::file_search))
        .route("/files/write", post(files::write_file))
        .route("/files/mkdir", post(files::make_directory))
        .route("/files/rename", post(files::rename_file))
        .route("/files/copy", post(files::copy_file))
        .route("/files/move", post(files::move_file))
        .route("/files/delete", post(files::delete_files))
        .route("/files/chmod", post(files::chmod_file))
        .route("/files/protect", post(files::protect_file))
        .route("/files/remote-download", post(files::remote_download))
        .route("/files/compress", post(files::compress_files))
        .route("/files/extract", post(files::extract_files))
        .route("/files/recycle-bin", get(files::list_recycle_bin))
        .route(
            "/files/recycle-bin/restore",
            post(files::restore_recycle_item),
        )
        .route("/files/recycle-bin/empty", post(files::empty_recycle_bin))
        .route(
            "/files/recycle-bin/{recycle_id}",
            delete(files::purge_recycle_item),
        )
        .route(
            "/files/favorites",
            get(files::list_favorites).post(files::add_favorite),
        )
        .route(
            "/files/favorites/{favorite_id}",
            delete(files::delete_favorite),
        )
        .merge(
            Router::<AppState>::new()
                .route("/files/upload", post(files::upload_file))
                .layer(DefaultBodyLimit::max(48 * 1024 * 1024)),
        )
        .route(
            "/websites/{website_id}/domains",
            get(site_tabs::list_domains).post(site_tabs::add_domain),
        )
        .route(
            "/websites/{website_id}/domains/{domain_id}",
            delete(site_tabs::delete_domain),
        )
        .route(
            "/websites/{website_id}/directory",
            get(site_tabs::get_directory).put(site_tabs::update_directory),
        )
        .route(
            "/websites/{website_id}/limit-access",
            get(site_tabs::list_limit_access).post(site_tabs::create_limit_access),
        )
        .route(
            "/websites/{website_id}/limit-access/delete",
            post(site_tabs::bulk_delete_limit_access),
        )
        .route(
            "/websites/{website_id}/limit-access/{entry_id}",
            delete(site_tabs::delete_limit_access),
        )
        .route(
            "/websites/{website_id}/rewrite",
            get(site_tabs::get_rewrite).put(site_tabs::update_rewrite),
        )
        .route(
            "/websites/{website_id}/rewrite/templates",
            post(site_tabs::save_rewrite_template),
        )
        .route(
            "/websites/{website_id}/default-documents",
            get(site_tabs::get_default_documents).put(site_tabs::update_default_documents),
        )
        .route(
            "/websites/{website_id}/config",
            get(site_tabs::get_site_config),
        )
        .route(
            "/websites/{website_id}/php",
            get(site_tabs::get_site_php).put(site_tabs::update_site_php),
        )
        .route(
            "/websites/{website_id}/webserver",
            get(site_tabs::get_site_webserver).put(site_tabs::update_site_webserver),
        )
        .route(
            "/websites/{website_id}/git",
            get(site_tabs::get_site_git).put(site_tabs::update_site_git),
        )
        .route(
            "/websites/{website_id}/git/deploy",
            post(site_tabs::deploy_site_git),
        )
        .route(
            "/websites/{website_id}/composer",
            get(site_tabs::get_site_composer).put(site_tabs::update_site_composer),
        )
        .route(
            "/websites/{website_id}/composer/install",
            post(site_tabs::install_site_composer),
        )
        .route(
            "/websites/{website_id}/redirects",
            get(site_tabs::list_redirects).post(site_tabs::create_redirect),
        )
        .route(
            "/websites/{website_id}/redirects/404",
            put(site_tabs::update_redirect_404),
        )
        .route(
            "/websites/{website_id}/redirects/{redirect_id}",
            put(site_tabs::update_redirect).delete(site_tabs::delete_redirect),
        )
        .route(
            "/websites/{website_id}/reverse-proxies",
            get(site_tabs::list_reverse_proxies).post(site_tabs::create_reverse_proxy),
        )
        .route(
            "/websites/{website_id}/reverse-proxies/{proxy_id}",
            put(site_tabs::update_reverse_proxy).delete(site_tabs::delete_reverse_proxy),
        )
        .route(
            "/websites/{website_id}/hotlink",
            get(site_tabs::get_hotlink).put(site_tabs::update_hotlink),
        )
        .route(
            "/websites/{website_id}/maintenance",
            get(site_tabs::get_maintenance).put(site_tabs::update_maintenance),
        )
        .route("/websites/{website_id}/logs", get(site_tabs::get_site_logs))
}
