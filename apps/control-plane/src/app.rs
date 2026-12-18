//! Axum application state and router assembly.

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::{HeaderValue, Method};
use axum::Router;
use ed25519_dalek::SigningKey;
use red_union_auth::RateLimiter;
use red_union_file_manager::FileRoots;
use red_union_job_engine::JobEventBus;
use red_union_operation_executor::{CommandRunner, OsCommandRunner};
use red_union_security::{generate_keypair, ReplayGuard};
use red_union_system_adapter::{parse_os_release, OsReleaseInfo};
use sqlx::SqlitePool;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::api;

pub type EphemeralJobParamsStore = Arc<
    tokio::sync::RwLock<
        std::collections::HashMap<
            (uuid::Uuid, uuid::Uuid),
            (serde_json::Value, chrono::DateTime<chrono::Utc>),
        >,
    >,
>;

/// Shared state injected into Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub job_bus: JobEventBus,
    pub master_signing_key: SigningKey,
    pub replay_guard: Arc<ReplayGuard>,
    pub auth_limiter: Arc<RateLimiter>,
    pub manifests_dir: PathBuf,
    pub os_info: OsReleaseInfo,
    pub runner: Arc<dyn CommandRunner>,
    pub ephemeral_job_params: EphemeralJobParamsStore,
    pub file_roots: FileRoots,
}

impl AppState {
    /// Builds production `AppState` with OS command runner and persistent Master Ed25519 key.
    pub fn new(db: SqlitePool, manifests_dir: PathBuf, os_info: OsReleaseInfo) -> Self {
        let key_path = std::env::var("RED_UNION_MASTER_KEY_PATH")
            .unwrap_or_else(|_| "./data/master.key".to_string());
        let master_signing_key = load_or_create_master_key(std::path::Path::new(&key_path));
        Self {
            db,
            job_bus: JobEventBus::default(),
            master_signing_key,
            replay_guard: Arc::new(ReplayGuard::new(120)),
            auth_limiter: Arc::new(RateLimiter::new(20, 60)),
            manifests_dir,
            os_info,
            runner: Arc::new(OsCommandRunner),
            ephemeral_job_params: Arc::new(tokio::sync::RwLock::new(
                std::collections::HashMap::new(),
            )),
            file_roots: FileRoots::from_env(),
        }
    }

    /// Detects local Ubuntu/Linux OS release or falls back to a neutral descriptor.
    #[must_use]
    pub fn detect_os_info() -> OsReleaseInfo {
        std::fs::read_to_string("/etc/os-release")
            .map(|s| parse_os_release(&s))
            .unwrap_or_else(|_| OsReleaseInfo {
                id: std::env::consts::OS.to_string(),
                version_id: "native".to_string(),
                codename: String::new(),
            })
    }
}

/// Builds the full Control Plane HTTP router with tracing and CORS middleware.
pub fn build_router(state: AppState, cors_origin: &str) -> Router {
    let cors = match HeaderValue::from_str(cors_origin) {
        Ok(origin) => CorsLayer::new()
            .allow_origin(origin)
            .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
            .allow_headers([
                axum::http::header::CONTENT_TYPE,
                axum::http::header::AUTHORIZATION,
            ]),
        Err(_) => CorsLayer::new(),
    };

    Router::new()
        .nest("/api/v1", api::v1_router())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn load_or_create_master_key(path: &std::path::Path) -> SigningKey {
    if let Ok(bytes) = std::fs::read(path) {
        if let Ok(arr) = <[u8; 32]>::try_from(bytes.as_slice()) {
            return SigningKey::from_bytes(&arr);
        }
    }
    let (sk, _) = generate_keypair();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, sk.to_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    sk
}

#[cfg(test)]
mod tests {
    use super::{build_router, AppState};
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use std::path::PathBuf;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_nodes_and_manifests_endpoints_return_expected_payloads() {
        let temp_dir = std::env::temp_dir().join(format!("red-union-api-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let db_path = temp_dir.join("api_test.db");
        let db_url = format!("sqlite://{}?mode=rwc", db_path.display());

        let pool = red_union_database::connect_and_migrate(&db_url)
            .await
            .expect("migrate");
        red_union_database::ensure_master_node(&pool, "master-test", "Ubuntu", "24.04")
            .await
            .expect("master");

        let state = AppState::new(
            pool.clone(),
            PathBuf::from("../../manifests"),
            AppState::detect_os_info(),
        );
        let app = build_router(state, "http://localhost:5173");

        // Public health and setup status work without auth.
        for uri in ["/api/v1/health", "/api/v1/setup/status"] {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .body(Body::empty())
                        .expect("req"),
                )
                .await
                .expect("res");
            assert_eq!(res.status(), StatusCode::OK, "failed on {uri}");
        }

        // Private inventory, monitoring, and application routes must reject unauthenticated callers.
        for uri in [
            "/api/v1/nodes",
            "/api/v1/jobs",
            "/api/v1/manifests",
            "/api/v1/software/installed",
            "/api/v1/monitoring",
            "/api/v1/applications",
            "/api/v1/applications/nginx/status",
            "/api/v1/applications/nginx/config",
        ] {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .body(Body::empty())
                        .expect("req"),
                )
                .await
                .expect("res");
            assert_eq!(
                res.status(),
                StatusCode::UNAUTHORIZED,
                "expected 401 on {uri}"
            );
        }

        // Initialize admin account and extract session token.
        let init_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/setup/initialize")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"username":"admin","password":"strong-password-123"}"#,
                    ))
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(init_res.status(), StatusCode::OK);
        let init_bytes = axum::body::to_bytes(init_res.into_body(), 65536)
            .await
            .expect("bytes");
        let init_json: serde_json::Value = serde_json::from_slice(&init_bytes).expect("json");
        let admin_token = init_json["token"].as_str().expect("token");

        // Create a Viewer user to verify RBAC separation on application configs/mutations.
        crate::api::auth::ensure_bootstrap_user(
            &pool,
            "viewer1",
            "viewer-password-123",
            red_union_auth::Role::Viewer,
        )
        .await
        .expect("viewer");
        let login_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"username":"viewer1","password":"viewer-password-123"}"#,
                    ))
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(login_res.status(), StatusCode::OK);
        let login_bytes = axum::body::to_bytes(login_res.into_body(), 65536)
            .await
            .expect("bytes");
        let viewer_json: serde_json::Value = serde_json::from_slice(&login_bytes).expect("json");
        let viewer_token = viewer_json["token"].as_str().expect("viewer token");

        // Admin can read nodes, manifests, installed software, monitoring, and applications.
        for uri in [
            "/api/v1/nodes",
            "/api/v1/jobs",
            "/api/v1/manifests",
            "/api/v1/software/installed",
            "/api/v1/monitoring",
            "/api/v1/applications",
        ] {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("authorization", format!("Bearer {admin_token}"))
                        .body(Body::empty())
                        .expect("req"),
                )
                .await
                .expect("res");
            assert_eq!(res.status(), StatusCode::OK, "admin failed on {uri}");
        }

        // Viewer can read application status, but is Forbidden from reading or writing configs.
        let viewer_status = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/applications/nginx/status")
                    .header("authorization", format!("Bearer {viewer_token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(viewer_status.status(), StatusCode::OK);

        let viewer_cfg = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/applications/nginx/config")
                    .header("authorization", format!("Bearer {viewer_token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(viewer_cfg.status(), StatusCode::FORBIDDEN);

        let viewer_put_cfg = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/applications/nginx/config")
                    .header("authorization", format!("Bearer {viewer_token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"content":"events {}"}"#))
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(viewer_put_cfg.status(), StatusCode::FORBIDDEN);

        // Node isolation: offline Worker returns 503 node_unavailable; online Worker never returns Master files.
        let offline_worker_id = uuid::Uuid::new_v4();
        sqlx::query(
            "INSERT INTO nodes (id, hostname, role, status, os_name, os_version, created_at)
             VALUES (?1, 'worker-off', 'agent', 'offline', 'Ubuntu', '24.04', '2026-12-10T00:00:00Z')",
        )
        .bind(offline_worker_id.to_string())
        .execute(&pool)
        .await
        .expect("insert offline worker");

        let off_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/applications/nginx/status?node_id={offline_worker_id}"
                    ))
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(off_res.status(), StatusCode::SERVICE_UNAVAILABLE);

        let online_worker_id = uuid::Uuid::new_v4();
        sqlx::query(
            "INSERT INTO nodes (id, hostname, role, status, os_name, os_version, created_at)
             VALUES (?1, 'worker-on', 'agent', 'online', 'Ubuntu', '24.04', '2026-12-10T00:00:00Z')",
        )
        .bind(online_worker_id.to_string())
        .execute(&pool)
        .await
        .expect("insert online worker");

        let on_cfg = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/applications/nginx/config?node_id={online_worker_id}"
                    ))
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(on_cfg.status(), StatusCode::SERVICE_UNAVAILABLE);

        // Unknown node_id returns 404 NotFound.
        let unknown_id = uuid::Uuid::new_v4();
        let unknown_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/software/installed?node_id={unknown_id}"))
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(unknown_res.status(), StatusCode::NOT_FOUND);

        // Unauthenticated job creation must be rejected with 401.
        let unauth_job = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/jobs")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .expect("req"),
            )
            .await
            .expect("res");
        assert_eq!(unauth_job.status(), StatusCode::UNAUTHORIZED);

        pool.close().await;
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
