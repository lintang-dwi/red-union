//! End-to-end HTTP tests for the File Manager and Site Modification APIs.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use base64::Engine as _;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tower::ServiceExt;

use crate::app::{build_router, AppState};
use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header("authorization", format!("Bearer {t}"));
    }
    let request = match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .body(Body::from(v.to_string())),
        None => builder.body(Body::empty()),
    }
    .expect("build request");

    let res = app.clone().oneshot(request).await.expect("response");
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 8 * 1024 * 1024)
        .await
        .expect("body bytes");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, value)
}

async fn login(app: &Router, username: &str, password: &str) -> String {
    let (status, json) = call(
        app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "username": username, "password": password })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "login failed for {username}: {json}"
    );
    json["token"].as_str().expect("token").to_string()
}

#[derive(Default)]
struct RecordingRunner {
    calls: Mutex<Vec<(AllowedBinary, Vec<String>)>>,
    fail_certbot: AtomicBool,
}

impl RecordingRunner {
    fn calls(&self) -> Vec<(AllowedBinary, Vec<String>)> {
        self.calls.lock().expect("lock").clone()
    }

    fn certbot_calls(&self) -> Vec<Vec<String>> {
        self.calls()
            .into_iter()
            .filter(|(b, _)| *b == AllowedBinary::Certbot)
            .map(|(_, args)| args)
            .collect()
    }
}

impl CommandRunner for RecordingRunner {
    fn run<'a>(
        &'a self,
        spec: &'a CommandSpec,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        Box::pin(async move {
            self.calls
                .lock()
                .expect("lock")
                .push((spec.binary, spec.args.clone()));
            if spec.binary == AllowedBinary::Certbot && self.fail_certbot.load(Ordering::SeqCst) {
                return Ok(CommandOutput {
                    exit_code: 1,
                    stdout: String::new(),
                    stderr: "simulated ACME validation failure".to_string(),
                });
            }
            Ok(CommandOutput {
                exit_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        })
    }
}

// ECDSA P-256 leaf issued by "Red Union Test CA", CN/SANs sslmaster.example.com +
// www.sslmaster.example.com, valid 2026-12-01 .. 2027-06-01.
const VALID_SSL_CERT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBfTCCASOgAwIBAgIUXxOaV0Kw5XAqqTd/1d53kSNN5vAwCgYIKoZIzj0EAwIw\nHDEaMBgGA1UEAwwRUmVkIFVuaW9uIFRlc3QgQ0EwHhcNMjYxMjAxMDAwMDAwWhcN\nMjcwNjAxMDAwMDAwWjAgMR4wHAYDVQQDDBVzc2xtYXN0ZXIuZXhhbXBsZS5jb20w\nWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAATDyZR0FaFPX5QB4BdulQeoLAXF1EOT\nzfoxWPePpcvzySvReJVNKrDQbwZ3ebShYuT5IhGSijDkwdXbThL7TSWroz8wPTA7\nBgNVHREENDAyghVzc2xtYXN0ZXIuZXhhbXBsZS5jb22CGXd3dy5zc2xtYXN0ZXIu\nZXhhbXBsZS5jb20wCgYIKoZIzj0EAwIDSAAwRQIgIsEGbSu+09pTThVSjuhwcJQX\n4fN94YQysbE3+S4plKsCIQDJqwWm/tXi3lRWLY4IyV1oHBW7lAe2cURkPoqRbpAx\nXw==\n-----END CERTIFICATE-----\n";

// Same key/SANs but expired: valid 2025-01-01 .. 2026-01-01.
const EXPIRED_SSL_CERT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBfDCCASOgAwIBAgIUa7ug58kfw1wnBOZOaTFGBwbxlzswCgYIKoZIzj0EAwIw\nHDEaMBgGA1UEAwwRUmVkIFVuaW9uIFRlc3QgQ0EwHhcNMjUwMTAxMDAwMDAwWhcN\nMjYwMTAxMDAwMDAwWjAgMR4wHAYDVQQDDBVzc2xtYXN0ZXIuZXhhbXBsZS5jb20w\nWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAATIwdrlpBPHWwwUYvHcHR4fG8RqqihR\npUv+4ER4awELVP2yE503aDQCEEvHIGnkQNTD0yfOb8R6tp0t1jtCl7z9oz8wPTA7\nBgNVHREENDAyghVzc2xtYXN0ZXIuZXhhbXBsZS5jb22CGXd3dy5zc2xtYXN0ZXIu\nZXhhbXBsZS5jb20wCgYIKoZIzj0EAwIDRwAwRAIgZv8qd/kJcHnVmYCWix/oUPLh\nRK/DwGzOhotK4CgwkMMCIBtHBG01x73hkc4BXMxg59I3sB1F1n5u2RErKfTRgEgs\n-----END CERTIFICATE-----\n";

#[tokio::test]
async fn file_manager_and_site_modification_tabs_end_to_end() {
    let base = std::env::temp_dir().join(format!("ru-api-feature-{}", uuid::Uuid::new_v4()));
    let file_root = base.join("files");
    let new_dir = file_root.join("project");
    let www_root = base.join("www");
    std::fs::create_dir_all(&new_dir).expect("mkdir file root");
    std::fs::create_dir_all(&www_root).expect("mkdir www root");

    let root_str = red_union_file_manager::display_path(&file_root.canonicalize().expect("canon"));
    let new_dir_str = format!("{root_str}/project");

    // Configure environment before AppState (and before synchronous file ops) read it.
    std::env::set_var("RED_UNION_FILE_ROOTS", &root_str);
    std::env::set_var("RED_UNION_WWW_ROOT", &www_root);
    std::env::set_var("RED_UNION_MASTER_KEY_PATH", base.join("master.key"));
    let letsencrypt_dir = base.join("letsencrypt");
    let nginx_sites_dir = base.join("nginx-sites");
    let apache_sites_dir = base.join("apache-sites");
    let php_etc_root = base.join("php-etc");
    let auth_dir = base.join("auth");
    std::env::set_var("RED_UNION_LETSENCRYPT_DIR", &letsencrypt_dir);
    std::env::set_var("RED_UNION_NGINX_SITES_DIR", &nginx_sites_dir);
    std::env::set_var("RED_UNION_APACHE_SITES_DIR", &apache_sites_dir);
    std::env::set_var("RED_UNION_PHP_ETC_ROOT", &php_etc_root);
    std::env::set_var("RED_UNION_AUTH_DIR", &auth_dir);

    let db_path = base.join("feature_test.db");
    let db_url = format!("sqlite://{}?mode=rwc", db_path.display());
    let pool = red_union_database::connect_and_migrate(&db_url)
        .await
        .expect("migrate");
    red_union_database::ensure_master_node(&pool, "master-test", "Ubuntu", "24.04")
        .await
        .expect("master");

    let agent_id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO nodes (id, hostname, role, status, os_name, os_version, created_at)
         VALUES (?1, 'worker-a', 'agent', 'online', 'Ubuntu', '24.04', '2026-12-10T00:00:00Z')",
    )
    .bind(agent_id.to_string())
    .execute(&pool)
    .await
    .expect("insert agent node");

    let mut state = AppState::new(
        pool.clone(),
        PathBuf::from("../../manifests"),
        AppState::detect_os_info(),
    );
    let runner = Arc::new(RecordingRunner::default());
    state.runner = runner.clone();
    let app = build_router(state, "http://localhost:5173");

    // Initialize admin + viewer accounts.
    let (status, init_json) = call(
        &app,
        "POST",
        "/api/v1/setup/initialize",
        None,
        Some(json!({ "username": "admin", "password": "strong-password-123" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let admin_token = init_json["token"]
        .as_str()
        .expect("admin token")
        .to_string();

    crate::api::auth::ensure_bootstrap_user(
        &pool,
        "viewer1",
        "viewer-password-123",
        red_union_auth::Role::Viewer,
    )
    .await
    .expect("viewer");
    let viewer_token = login(&app, "viewer1", "viewer-password-123").await;

    // Unauthenticated access to new routes is always 401.
    let random_site = uuid::Uuid::new_v4();
    for uri in [
        "/api/v1/files".to_string(),
        "/api/v1/files/roots".to_string(),
        "/api/v1/files/favorites".to_string(),
        format!("/api/v1/websites/{random_site}/domains"),
        format!("/api/v1/websites/{random_site}/config"),
    ] {
        let (status, _) = call(&app, "GET", &uri, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "expected 401 on {uri}");
    }

    // ---------------- File Manager (Master-local) ----------------
    let (status, roots) = call(&app, "GET", "/api/v1/files/roots", Some(&admin_token), None).await;
    assert_eq!(status, StatusCode::OK, "{roots}");
    assert_eq!(roots["roots"][0].as_str().expect("root"), root_str);

    let (status, listing) = call(&app, "GET", "/api/v1/files", Some(&admin_token), None).await;
    assert_eq!(status, StatusCode::OK, "{listing}");
    assert_eq!(listing["path"].as_str().expect("path"), root_str);
    assert!(listing["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .any(|e| e["name"] == "project"));

    let hello_path = format!("{new_dir_str}/hello.txt");
    let (status, res) = call(
        &app,
        "POST",
        "/api/v1/files/mkdir",
        Some(&admin_token),
        Some(json!({ "path": format!("{new_dir_str}/nested") })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["queued"], false);
    assert!(file_root.join("project/nested").is_dir());

    let (status, res) = call(
        &app,
        "POST",
        "/api/v1/files/write",
        Some(&admin_token),
        Some(json!({ "path": hello_path, "content": "hello world" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert!(res["summary"]
        .as_str()
        .expect("summary")
        .contains("Wrote 11 bytes"));
    // Writing again without overwrite conflicts.
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/files/write",
        Some(&admin_token),
        Some(json!({ "path": hello_path, "content": "again" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, preview) = call(
        &app,
        "GET",
        &format!("/api/v1/files/content?path={}", url_encode(&hello_path)),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["content"].as_str().expect("content"), "hello world");
    assert_eq!(preview["is_binary"], false);

    let (status, dir_listing) = call(
        &app,
        "GET",
        &format!("/api/v1/files?path={}", url_encode(&new_dir_str)),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{dir_listing}");
    assert!(dir_listing["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .any(|e| e["name"] == "hello.txt"));

    let (status, size) = call(
        &app,
        "GET",
        &format!("/api/v1/files/size?path={}", url_encode(&hello_path)),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{size}");
    assert_eq!(size["size"], 11);

    let (status, found) = call(
        &app,
        "GET",
        &format!(
            "/api/v1/files/search?path={}&q=hello&mode=content&include_subdirs=true",
            url_encode(&root_str)
        ),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert!(!found["matches"].as_array().expect("matches").is_empty());

    let (status, named) = call(
        &app,
        "GET",
        &format!(
            "/api/v1/files/search?path={}&q=*.txt&mode=name&include_subdirs=true",
            url_encode(&root_str)
        ),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{named}");
    assert!(!named["entries"].as_array().expect("entries").is_empty());

    // Binary download returns raw bytes with attachment header.
    let download_req = Request::builder()
        .uri(format!(
            "/api/v1/files/download?path={}",
            url_encode(&hello_path)
        ))
        .header("authorization", format!("Bearer {admin_token}"))
        .body(Body::empty())
        .expect("req");
    let download_res = app.clone().oneshot(download_req).await.expect("res");
    assert_eq!(download_res.status(), StatusCode::OK);
    assert_eq!(
        download_res
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok()),
        Some("attachment; filename=\"hello.txt\"")
    );
    let download_bytes = axum::body::to_bytes(download_res.into_body(), 1024 * 1024)
        .await
        .expect("bytes");
    assert_eq!(&download_bytes[..], b"hello world");

    // Copy, rename, move.
    let copy_path = format!("{new_dir_str}/hello-copy.txt");
    let (status, res) = call(
        &app,
        "POST",
        "/api/v1/files/copy",
        Some(&admin_token),
        Some(json!({ "from": hello_path, "to": copy_path })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert!(file_root.join("project/hello-copy.txt").is_file());

    let renamed_path = format!("{new_dir_str}/hello-renamed.txt");
    let (status, res) = call(
        &app,
        "POST",
        "/api/v1/files/rename",
        Some(&admin_token),
        Some(json!({ "from": copy_path, "to": renamed_path })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert!(file_root.join("project/hello-renamed.txt").is_file());

    let moved_path = format!("{new_dir_str}/nested/hello-moved.txt");
    let (status, res) = call(
        &app,
        "POST",
        "/api/v1/files/move",
        Some(&admin_token),
        Some(json!({ "from": renamed_path, "to": moved_path })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert!(file_root.join("project/nested/hello-moved.txt").is_file());

    // Base64 upload.
    let uploaded_b64 = base64::engine::general_purpose::STANDARD.encode(b"uploaded-bytes");
    let (status, upload) = call(
        &app,
        "POST",
        "/api/v1/files/upload",
        Some(&admin_token),
        Some(json!({
            "directory": new_dir_str,
            "filename": "up.bin",
            "content_base64": uploaded_b64
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{upload}");
    assert_eq!(upload["size"], 14);
    assert_eq!(
        std::fs::read(file_root.join("project/up.bin")).expect("read"),
        b"uploaded-bytes"
    );

    // Delete -> recycle bin -> restore -> delete -> purge -> empty.
    let (status, deleted) = call(
        &app,
        "POST",
        "/api/v1/files/delete",
        Some(&admin_token),
        Some(json!({ "path": moved_path })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert!(deleted["results"].as_array().expect("results").len() == 1);
    assert!(!file_root.join("project/nested/hello-moved.txt").exists());

    let (status, bin) = call(
        &app,
        "GET",
        "/api/v1/files/recycle-bin",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bin}");
    let items = bin["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    let recycle_id = items[0]["id"].as_str().expect("recycle id").to_string();
    assert_eq!(items[0]["name"].as_str().expect("name"), "hello-moved.txt");

    let (status, restored) = call(
        &app,
        "POST",
        "/api/v1/files/recycle-bin/restore",
        Some(&admin_token),
        Some(json!({ "id": recycle_id })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert!(file_root.join("project/nested/hello-moved.txt").is_file());

    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/files/delete",
        Some(&admin_token),
        Some(json!({ "path": moved_path })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, bin) = call(
        &app,
        "GET",
        "/api/v1/files/recycle-bin",
        Some(&admin_token),
        None,
    )
    .await;
    let recycle_id = bin["items"][0]["id"].as_str().expect("id2").to_string();
    let (status, purged) = call(
        &app,
        "DELETE",
        &format!("/api/v1/files/recycle-bin/{recycle_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{purged}");
    let (_, bin) = call(
        &app,
        "GET",
        "/api/v1/files/recycle-bin",
        Some(&admin_token),
        None,
    )
    .await;
    assert!(bin["items"].as_array().expect("items").is_empty());

    let (status, emptied) = call(
        &app,
        "POST",
        "/api/v1/files/recycle-bin/empty",
        Some(&admin_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{emptied}");

    // Favorites.
    let (status, fav) = call(
        &app,
        "POST",
        "/api/v1/files/favorites",
        Some(&admin_token),
        Some(json!({ "path": new_dir_str })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fav}");
    let fav_id = fav["favorite"]["id"].as_str().expect("fav id").to_string();
    assert_eq!(
        fav["favorite"]["name"].as_str().expect("fav name"),
        "project"
    );
    let (status, favs) = call(
        &app,
        "GET",
        "/api/v1/files/favorites",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(favs["favorites"].as_array().expect("favs").len(), 1);
    let (status, del_fav) = call(
        &app,
        "DELETE",
        &format!("/api/v1/files/favorites/{fav_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{del_fav}");

    // Traversal/outside confinement and SSRF guards.
    let (status, _) = call(
        &app,
        "GET",
        &format!(
            "/api/v1/files?path={}",
            url_encode(&format!("{root_str}/../"))
        ),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/files/remote-download",
        Some(&admin_token),
        Some(json!({
            "url": "http://127.0.0.1/internal",
            "directory": new_dir_str,
            "filename": "a.bin"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // RBAC: viewer can list but cannot read content or mutate.
    let (status, _) = call(&app, "GET", "/api/v1/files", Some(&viewer_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        "GET",
        &format!("/api/v1/files/content?path={}", url_encode(&hello_path)),
        Some(&viewer_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/files/write",
        Some(&viewer_token),
        Some(json!({ "path": hello_path, "content": "x", "overwrite": true })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Remote Agent: live reads unavailable, mutations queued as jobs.
    let (status, _) = call(
        &app,
        "GET",
        &format!("/api/v1/files?node_id={agent_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let (status, queued) = call(
        &app,
        "POST",
        "/api/v1/files/mkdir",
        Some(&admin_token),
        Some(json!({ "node_id": agent_id.to_string(), "path": "/www/wwwroot/remote-dir" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{queued}");
    assert_eq!(queued["queued"], true);
    assert_eq!(queued["execution_target"].as_str(), Some("remote_agent"));

    // ---------------- Website Site Modification tabs ----------------
    let (status, created) = call(
        &app,
        "POST",
        "/api/v1/websites",
        Some(&admin_token),
        Some(json!({
            "node_id": agent_id.to_string(),
            "domain": "example.com",
            "site_slug": "shop_test",
            "webserver": "nginx",
            "php_version": "8.3"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let website_id = created["website"]["id"]
        .as_str()
        .expect("site id")
        .to_string();
    let base_site = format!("/api/v1/websites/{website_id}");

    // Unknown website -> 404.
    let (status, _) = call(
        &app,
        "GET",
        &format!("/api/v1/websites/{}/domains", uuid::Uuid::new_v4()),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Domain Manager.
    let (status, domains) = call(
        &app,
        "GET",
        &format!("{base_site}/domains"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{domains}");
    assert_eq!(domains["domains"].as_array().expect("domains").len(), 1);
    assert_eq!(domains["domains"][0]["domain"], "example.com");
    assert_eq!(domains["domains"][0]["is_primary"], true);
    assert_eq!(domains["domains"][0]["operable"], false);
    let primary_domain_id = domains["domains"][0]["id"]
        .as_str()
        .expect("primary id")
        .to_string();

    let (status, added) = call(
        &app,
        "POST",
        &format!("{base_site}/domains"),
        Some(&admin_token),
        Some(json!({ "domain": "*.example.com", "wildcard": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{added}");
    assert_eq!(added["operation"]["queued"], true);
    let domain_rows = added["domains"]["domains"].as_array().expect("domains");
    assert_eq!(domain_rows.len(), 2);
    let wildcard_row = domain_rows
        .iter()
        .find(|d| d["wildcard"] == true)
        .expect("wildcard row");
    let wildcard_id = wildcard_row["id"]
        .as_str()
        .expect("wildcard id")
        .to_string();
    assert_eq!(wildcard_row["domain"], "*.example.com");

    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/domains"),
        Some(&admin_token),
        Some(json!({ "domain": "*.example.com", "wildcard": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _) = call(
        &app,
        "DELETE",
        &format!("{base_site}/domains/{primary_domain_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/domains"),
        Some(&admin_token),
        Some(json!({ "domain": "not a domain; rm -rf" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, after_delete) = call(
        &app,
        "DELETE",
        &format!("{base_site}/domains/{wildcard_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{after_delete}");
    assert_eq!(
        after_delete["domains"]["domains"]
            .as_array()
            .expect("domains")
            .len(),
        1
    );

    // Directory tab.
    let (status, directory) = call(
        &app,
        "GET",
        &format!("{base_site}/directory"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{directory}");
    assert_eq!(
        directory["site_directory"],
        "/www/wwwroot/shop_test/public_html"
    );
    assert_eq!(directory["running_directory"], "/");

    let (status, updated_dir) = call(
        &app,
        "PUT",
        &format!("{base_site}/directory"),
        Some(&admin_token),
        Some(json!({
            "subdirectory": "/public",
            "running_directory": "/public",
            "anti_xss": true,
            "write_access_log": false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated_dir}");
    assert_eq!(updated_dir["operation"]["queued"], true);
    assert_eq!(updated_dir["directory"]["subdirectory"], "public");
    assert_eq!(
        updated_dir["directory"]["effective_document_root"],
        "/www/wwwroot/shop_test/public_html/public"
    );

    let (status, _) = call(
        &app,
        "PUT",
        &format!("{base_site}/directory"),
        Some(&admin_token),
        Some(json!({ "subdirectory": "../etc" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, directory) = call(
        &app,
        "GET",
        &format!("{base_site}/directory"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(directory["subdirectory"], "public");

    // Limit Access tab (password converted to SHA1 base64, never stored raw).
    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/limit-access"),
        Some(&admin_token),
        Some(json!({ "name": "admin", "path": "/admin", "auth_user": "boss", "password": "ab" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, created_la) = call(
        &app,
        "POST",
        &format!("{base_site}/limit-access"),
        Some(&admin_token),
        Some(json!({
            "name": "admin-area",
            "path": "/admin",
            "auth_user": "boss",
            "password": "s3cret-pass"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created_la}");
    let entries = created_la["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert!(entries[0].get("auth_hash").is_none());
    assert_eq!(entries[0]["auth_user"], "boss");
    let expected_hash =
        base64::engine::general_purpose::STANDARD.encode(Sha1::digest(b"s3cret-pass"));
    let stored_hash: String =
        sqlx::query_scalar("SELECT auth_hash FROM site_limit_access WHERE website_id = ?1")
            .bind(&website_id)
            .fetch_one(&pool)
            .await
            .expect("hash");
    assert_eq!(stored_hash, expected_hash);
    let audit_raw: Option<String> = sqlx::query_scalar(
        "SELECT sanitized_params_json FROM audit_events WHERE operation = 'website.sync_config' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_optional(&pool)
    .await
    .expect("audit");
    let audit_raw = audit_raw.expect("audit row");
    assert!(audit_raw.contains(&expected_hash));
    assert!(!audit_raw.contains("s3cret-pass"));

    let entry_id = entries[0]["id"].as_str().expect("entry id").to_string();
    let (status, bulk) = call(
        &app,
        "POST",
        &format!("{base_site}/limit-access/delete"),
        Some(&admin_token),
        Some(json!({ "ids": [entry_id] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bulk}");
    assert!(bulk["entries"].as_array().expect("entries").is_empty());

    // URL Rewrite tab.
    let (status, rewrite) = call(
        &app,
        "PUT",
        &format!("{base_site}/rewrite"),
        Some(&admin_token),
        Some(json!({ "rules": "location /healthz { return 200 'ok'; }", "template": "custom" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{rewrite}");
    assert_eq!(rewrite["rewrite"]["template"], "custom");
    assert!(rewrite["rewrite"]["rules"]
        .as_str()
        .expect("rules")
        .contains("healthz"));

    let (status, _) = call(
        &app,
        "PUT",
        &format!("{base_site}/rewrite"),
        Some(&admin_token),
        Some(json!({ "rules": "include /etc/nginx/other.conf;" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, tpl) = call(
        &app,
        "POST",
        &format!("{base_site}/rewrite/templates"),
        Some(&admin_token),
        Some(json!({
            "name": "wp-pretty",
            "content": "location / { try_files $uri $uri/ /index.php?$query_string; }"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{tpl}");
    let (_, rewrite) = call(
        &app,
        "GET",
        &format!("{base_site}/rewrite"),
        Some(&admin_token),
        None,
    )
    .await;
    assert!(rewrite["templates"]
        .as_array()
        .expect("templates")
        .iter()
        .any(|t| t["name"] == "wp-pretty"));

    // Default document.
    let (status, docs) = call(
        &app,
        "PUT",
        &format!("{base_site}/default-documents"),
        Some(&admin_token),
        Some(json!({ "documents": ["index.html", "index.php"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{docs}");
    let (_, docs_get) = call(
        &app,
        "GET",
        &format!("{base_site}/default-documents"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(docs_get["documents"], json!(["index.html", "index.php"]));

    // Redirect tab.
    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/redirects"),
        Some(&admin_token),
        Some(json!({ "source": "/old", "target": "javascript:alert(1)" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, created_redirect) = call(
        &app,
        "POST",
        &format!("{base_site}/redirects"),
        Some(&admin_token),
        Some(json!({ "source": "/old", "target": "https://example.org/new", "redirect_type": "302" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created_redirect}");
    let redirect_id = created_redirect["redirects"]["redirects"][0]["id"]
        .as_str()
        .expect("redirect id")
        .to_string();

    let (status, updated_redirect) = call(
        &app,
        "PUT",
        &format!("{base_site}/redirects/{redirect_id}"),
        Some(&admin_token),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated_redirect}");
    assert_eq!(
        updated_redirect["redirects"]["redirects"][0]["enabled"],
        false
    );

    let (status, r404) = call(
        &app,
        "PUT",
        &format!("{base_site}/redirects/404"),
        Some(&admin_token),
        Some(json!({ "target": "/" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r404}");
    assert_eq!(r404["redirects"]["redirect_404"], "/");

    // Reverse proxy tab.
    let (status, proxy) = call(
        &app,
        "POST",
        &format!("{base_site}/reverse-proxies"),
        Some(&admin_token),
        Some(json!({
            "name": "api",
            "proxy_dir": "/api",
            "target_url": "http://127.0.0.1:3000",
            "cache_enabled": false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{proxy}");
    let proxy_id = proxy["proxies"]["proxies"][0]["id"]
        .as_str()
        .expect("proxy id")
        .to_string();

    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/reverse-proxies"),
        Some(&admin_token),
        Some(json!({ "name": "api", "proxy_dir": "/api2", "target_url": "http://127.0.0.1:3001" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, upd_proxy) = call(
        &app,
        "PUT",
        &format!("{base_site}/reverse-proxies/{proxy_id}"),
        Some(&admin_token),
        Some(json!({ "enabled": false, "target_url": "http://127.0.0.1:3005" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{upd_proxy}");
    assert_eq!(upd_proxy["proxies"]["proxies"][0]["enabled"], false);
    assert_eq!(
        upd_proxy["proxies"]["proxies"][0]["target_url"],
        "http://127.0.0.1:3005"
    );

    // Hotlink protection tab.
    let (status, hotlink) = call(
        &app,
        "PUT",
        &format!("{base_site}/hotlink"),
        Some(&admin_token),
        Some(json!({
            "enabled": true,
            "suffixes": [".jpg", "png", ".jpg"],
            "allow_empty_referer": false,
            "access_domains": ["cdn.example.com"],
            "response": "403"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{hotlink}");
    assert_eq!(
        hotlink["hotlink"]["hotlink"]["suffixes"],
        json!(["jpg", "png"])
    );
    assert_eq!(hotlink["hotlink"]["hotlink"]["response"], "403");

    // PHP version tab.
    let (status, php_switch) = call(
        &app,
        "PUT",
        &format!("{base_site}/php"),
        Some(&admin_token),
        Some(json!({ "php_version": "8.2", "session_isolation": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{php_switch}");
    assert_eq!(php_switch["php"]["php_version"], "8.2");
    assert_eq!(
        php_switch["php"]["fpm_socket"],
        "/run/php/php8.2-fpm-shop_test.sock"
    );
    assert_eq!(php_switch["php"]["session_isolation"], true);
    let (status, _) = call(
        &app,
        "PUT",
        &format!("{base_site}/php"),
        Some(&admin_token),
        Some(json!({ "php_version": "5.6" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // SSL tab (Agent-hosted site: certificate disk state is not inspectable).
    let (status, ssl_initial) = call(
        &app,
        "GET",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ssl_initial}");
    assert_eq!(ssl_initial["website_id"], website_id);
    assert_eq!(ssl_initial["enabled"], false);
    assert_eq!(ssl_initial["status"], "disabled");
    assert_eq!(ssl_initial["certificate_present"], false);
    assert_eq!(ssl_initial["not_before"], Value::Null);
    assert_eq!(ssl_initial["not_after"], Value::Null);
    assert_eq!(ssl_initial["days_remaining"], Value::Null);
    assert_eq!(ssl_initial["covered_domains"], json!([]));
    assert_eq!(ssl_initial["renewable"], false);
    assert_eq!(ssl_initial["certificate_path"], Value::Null);
    assert_eq!(ssl_initial["key_path"], Value::Null);
    assert_eq!(ssl_initial["issuer"], Value::Null);
    assert!(ssl_initial["note"]
        .as_str()
        .expect("note")
        .contains("not inspectable"));

    // PUT enabled=true on an Agent-hosted site without an issued certificate is rejected.
    let (status, ssl_rejected) = call(
        &app,
        "PUT",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{ssl_rejected}");
    assert!(ssl_rejected["error"]["message"]
        .as_str()
        .expect("message")
        .contains("Issue a free certificate"));

    // PUT enabled=false re-renders without TLS and queues the job for the Worker.
    let (status, ssl_off) = call(
        &app,
        "PUT",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ssl_off}");
    assert_eq!(ssl_off["operation"]["queued"], true);
    assert_eq!(ssl_off["ssl"]["enabled"], false);
    assert_eq!(ssl_off["ssl"]["status"], "disabled");

    // Issuance request validation.
    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "not-an-email" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, wildcard_err) = call(
        &app,
        "POST",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com", "domains": ["*.example.com"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{wildcard_err}");
    let wildcard_msg = wildcard_err["error"]["message"].as_str().expect("message");
    assert!(
        wildcard_msg.contains("HTTP-01") && wildcard_msg.contains("DNS-01"),
        "{wildcard_msg}"
    );
    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com", "domains": ["unbound.example.org"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Issuing on an Agent queues website.issue_ssl carrying the TLS vhost config;
    // the site flag must stay off until the Worker reports success.
    let (status, ssl_issued) = call(
        &app,
        "POST",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ssl_issued}");
    assert_eq!(ssl_issued["state"], "queued");
    assert_eq!(ssl_issued["operation"], "website.issue_ssl");
    assert_eq!(ssl_issued["domains"], json!(["example.com"]));
    assert_eq!(ssl_issued["skipped_wildcards"], json!([]));
    let issue_job_id = ssl_issued["id"].as_str().expect("issue job id").to_string();
    let stored_params: String =
        sqlx::query_scalar("SELECT parameters_json FROM jobs WHERE id = ?1")
            .bind(&issue_job_id)
            .fetch_one(&pool)
            .await
            .expect("job params");
    let stored_params: Value = serde_json::from_str(&stored_params).expect("params json");
    assert!(stored_params.get("params").is_none(), "{stored_params}");
    assert_eq!(stored_params["domain"], "example.com");
    assert_eq!(stored_params["domains"], json!(["example.com"]));
    assert_eq!(stored_params["email"], "ops@example.com");
    assert_eq!(stored_params["config"]["ssl_enabled"], true);
    let flag_after_issue: i64 =
        sqlx::query_scalar("SELECT ssl_enabled FROM websites WHERE id = ?1")
            .bind(&website_id)
            .fetch_one(&pool)
            .await
            .expect("flag");
    assert_eq!(flag_after_issue, 0);

    // Simulate the Worker reporting website.issue_ssl succeeded (report_agent_job flips the flag).
    sqlx::query("UPDATE websites SET ssl_enabled = 1 WHERE id = ?1")
        .bind(&website_id)
        .execute(&pool)
        .await
        .expect("simulate agent success");
    let (status, ssl_agent_enabled) = call(
        &app,
        "GET",
        &format!("{base_site}/ssl"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ssl_agent_enabled}");
    assert_eq!(ssl_agent_enabled["enabled"], true);
    assert_eq!(ssl_agent_enabled["status"], "pending");
    assert_eq!(ssl_agent_enabled["certificate_present"], false);
    assert_eq!(
        ssl_agent_enabled["certificate_path"],
        "/etc/letsencrypt/live/example.com/fullchain.pem"
    );
    assert_eq!(
        ssl_agent_enabled["key_path"],
        "/etc/letsencrypt/live/example.com/privkey.pem"
    );
    assert_eq!(ssl_agent_enabled["issuer"], "letsencrypt");
    assert_eq!(ssl_agent_enabled["renewable"], true);
    assert_eq!(ssl_agent_enabled["not_before"], Value::Null);
    assert_eq!(ssl_agent_enabled["covered_domains"], json!([]));
    assert!(ssl_agent_enabled["note"]
        .as_str()
        .expect("note")
        .contains("not inspectable"));
    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/ssl"),
        Some(&viewer_token),
        Some(json!({ "email": "ops@example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/ssl/renew"),
        Some(&viewer_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Config tab preview (nginx) reflects the structured state.
    let (status, config) = call(
        &app,
        "GET",
        &format!("{base_site}/config"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{config}");
    assert_eq!(config["webserver"], "nginx");
    assert_eq!(config["read_only"], true);
    let nginx_conf = config["content"].as_str().expect("config content");
    assert!(nginx_conf.starts_with("# Managed by Red Union"));
    assert!(nginx_conf.contains("server_name example.com;"));
    assert!(nginx_conf.contains("root /www/wwwroot/shop_test/public_html/public;"));
    assert!(nginx_conf.contains("index index.html index.php;"));
    assert!(
        nginx_conf.contains("php8.2-fpm-shop_test.sock"),
        "{nginx_conf}"
    );
    assert!(nginx_conf.contains("open_basedir=/www/wwwroot/shop_test"));
    assert!(nginx_conf.contains("session.save_path=/www/wwwroot/shop_test/sessions"));
    assert!(nginx_conf.contains("healthz"));
    assert!(nginx_conf.contains("valid_referers"));
    assert!(nginx_conf.contains("listen 443 ssl;"));
    assert!(nginx_conf.contains("error_page 404 /;"));
    assert!(!nginx_conf.contains("maintenance.html"));

    // Maintenance mode tab: enabling it swaps the vhost into a 503 maintenance page.
    let (status, maintenance) = call(
        &app,
        "PUT",
        &format!("{base_site}/maintenance"),
        Some(&admin_token),
        Some(json!({
            "enabled": true,
            "template": "custom",
            "title": "Down for upgrades",
            "heading": "We will be right back",
            "text1": "Deploying <v2> & migrations.",
            "auto_recovery_minutes": 30
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{maintenance}");
    assert_eq!(maintenance["maintenance"]["maintenance"]["enabled"], true);
    let (status, maintenance_get) = call(
        &app,
        "GET",
        &format!("{base_site}/maintenance"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(maintenance_get["maintenance"]["auto_recovery_minutes"], 30);

    let (status, config_maintenance) = call(
        &app,
        "GET",
        &format!("{base_site}/config"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{config_maintenance}");
    let maint_conf = config_maintenance["content"]
        .as_str()
        .expect("maint config");
    assert!(maint_conf.contains("error_page 503 /maintenance.html;"));
    assert!(maint_conf.contains("return 503;"));
    assert!(!maint_conf.contains("php8.2-fpm-shop_test.sock"));

    // Web server tab switches to Apache and preview follows.
    let (status, ws) = call(
        &app,
        "PUT",
        &format!("{base_site}/webserver"),
        Some(&admin_token),
        Some(json!({ "webserver": "apache" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ws}");
    assert_eq!(ws["webserver"]["webserver"], "apache");
    let (_, config_apache) = call(
        &app,
        "GET",
        &format!("{base_site}/config"),
        Some(&admin_token),
        None,
    )
    .await;
    let apache_conf = config_apache["content"].as_str().expect("apache config");
    assert!(
        apache_conf.contains("<VirtualHost *:80 *:443>"),
        "{apache_conf}"
    );
    assert!(
        apache_conf.contains("Alias /maintenance.html"),
        "{apache_conf}"
    );
    assert!(apache_conf.contains("ErrorDocument 503"));

    // Git Manager tab.
    let (status, _) = call(
        &app,
        "PUT",
        &format!("{base_site}/git"),
        Some(&admin_token),
        Some(json!({ "repo_url": "http://github.com/example/repo.git" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, git_saved) = call(
        &app,
        "PUT",
        &format!("{base_site}/git"),
        Some(&admin_token),
        Some(json!({
            "repo_url": "https://github.com/example/repo.git",
            "branch": "main",
            "run_composer": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{git_saved}");
    assert_eq!(git_saved["git"]["run_composer"], true);
    let (status, git_deploy) = call(
        &app,
        "POST",
        &format!("{base_site}/git/deploy"),
        Some(&admin_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{git_deploy}");
    assert_eq!(git_deploy["operation"]["queued"], true);

    // Composer tab.
    let (status, comp_put) = call(
        &app,
        "PUT",
        &format!("{base_site}/composer"),
        Some(&admin_token),
        Some(json!({ "no_dev": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{comp_put}");
    assert_eq!(comp_put["composer"]["no_dev"], false);
    let (status, comp_install) = call(
        &app,
        "POST",
        &format!("{base_site}/composer/install"),
        Some(&admin_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{comp_install}");
    assert_eq!(comp_install["operation"]["queued"], true);

    // Response Log tab: Agent-hosted site refuses live tailing.
    let (status, _) = call(
        &app,
        "GET",
        &format!("{base_site}/logs?type=access&lines=50"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    // Master-hosted site log tailing reads the site logs directory.
    let master_site_id = uuid::Uuid::new_v4();
    let master_id: String =
        sqlx::query_scalar("SELECT id FROM nodes WHERE role = 'master' LIMIT 1")
            .fetch_one(&pool)
            .await
            .expect("master id");
    sqlx::query(
        "INSERT INTO websites (id, node_id, domain, site_slug, linux_user, document_root, webserver, php_version, fpm_socket, ssl_enabled, status, created_at)
         VALUES (?1, ?2, 'master.example.com', 'mastersite', 'ru_mastersite', '/www/wwwroot/mastersite/public_html', 'nginx', '8.3', '/run/php/php8.3-fpm-mastersite.sock', 0, 'active', '2026-12-10T00:00:00Z')",
    )
    .bind(master_site_id.to_string())
    .bind(&master_id)
    .execute(&pool)
    .await
    .expect("insert master site");

    let log_dir = www_root.join("mastersite").join("logs");
    std::fs::create_dir_all(&log_dir).expect("mkdir logs");
    std::fs::write(
        log_dir.join("master.example.com.log"),
        "line-1\nline-2\nline-3\n",
    )
    .expect("write log");

    let (status, logs) = call(
        &app,
        "GET",
        &format!("/api/v1/websites/{master_site_id}/logs?type=access&lines=2"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{logs}");
    assert_eq!(logs["exists"], true);
    assert_eq!(logs["lines"], json!(["line-2", "line-3"]));
    assert_eq!(logs["returned_lines"], 2);

    // ---------------- Master-local Let's Encrypt SSL end-to-end ----------------
    let ssl_site_id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO websites (id, node_id, domain, site_slug, linux_user, document_root, webserver, php_version, fpm_socket, ssl_enabled, status, created_at)
         VALUES (?1, ?2, 'sslmaster.example.com', 'sslmaster', 'ru_sslmaster', '/www/wwwroot/sslmaster/public_html', 'nginx', NULL, NULL, 0, 'active', '2026-12-10T00:00:00Z')",
    )
    .bind(ssl_site_id.to_string())
    .bind(&master_id)
    .execute(&pool)
    .await
    .expect("insert ssl master site");
    for (domain, port, wildcard, is_primary) in [
        ("sslmaster.example.com", 80_i64, 0_i64, 1_i64),
        ("www.sslmaster.example.com", 80, 0, 0),
        ("*.sslmaster.example.com", 80, 1, 0),
        ("other.example.org", 8080, 0, 0),
    ] {
        sqlx::query(
            "INSERT INTO site_domains (id, website_id, domain, port, wildcard, is_primary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '2026-12-10T00:00:00Z')",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(ssl_site_id.to_string())
        .bind(domain)
        .bind(port)
        .bind(wildcard)
        .bind(is_primary)
        .execute(&pool)
        .await
        .expect("insert ssl domain");
    }
    let ssl_site = format!("/api/v1/websites/{ssl_site_id}");

    let (status, ssl_master_initial) = call(
        &app,
        "GET",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ssl_master_initial}");
    assert_eq!(ssl_master_initial["website_id"], ssl_site_id.to_string());
    assert_eq!(ssl_master_initial["enabled"], false);
    assert_eq!(ssl_master_initial["status"], "disabled");
    assert_eq!(ssl_master_initial["certificate_present"], false);
    assert_eq!(ssl_master_initial["not_before"], Value::Null);
    assert_eq!(ssl_master_initial["not_after"], Value::Null);
    assert_eq!(ssl_master_initial["days_remaining"], Value::Null);
    assert_eq!(ssl_master_initial["covered_domains"], json!([]));
    assert_eq!(ssl_master_initial["renewable"], false);
    assert_eq!(ssl_master_initial["certificate_path"], Value::Null);
    assert_eq!(ssl_master_initial["key_path"], Value::Null);
    assert_eq!(ssl_master_initial["issuer"], Value::Null);

    // PUT enabled=true without a certificate on disk is rejected (no blind toggle).
    let (status, enable_no_cert) = call(
        &app,
        "PUT",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{enable_no_cert}");
    assert!(enable_no_cert["error"]["message"]
        .as_str()
        .expect("message")
        .contains("Issue a free certificate first"));
    let flag_no_cert: i64 = sqlx::query_scalar("SELECT ssl_enabled FROM websites WHERE id = ?1")
        .bind(ssl_site_id.to_string())
        .fetch_one(&pool)
        .await
        .expect("flag");
    assert_eq!(flag_no_cert, 0);

    // Issuance validation errors.
    let (status, _) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "not-an-email" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, wc_err) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com", "domains": ["sslmaster.example.com", "*.sslmaster.example.com"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{wc_err}");
    let wc_msg = wc_err["error"]["message"].as_str().expect("message");
    assert!(
        wc_msg.contains("wildcard") && wc_msg.contains("HTTP-01"),
        "{wc_msg}"
    );
    let (status, unbound_err) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com", "domains": ["unbound.example.net"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{unbound_err}");
    assert!(unbound_err["error"]["message"]
        .as_str()
        .expect("message")
        .contains("not bound to this site"));
    let (status, _) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com", "domains": ["bad domain; rm -rf"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Domain bound to a non-primary port is not eligible for the primary certificate.
    let (status, _) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com", "domains": ["other.example.org"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com", "domains": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Default issuance: primary + non-wildcard domains on the primary port; wildcard skipped.
    let certbot_before = runner.certbot_calls().len();
    let (status, issued) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    assert_eq!(issued["state"], "succeeded");
    assert_eq!(issued["operation"], "website.issue_ssl");
    assert_eq!(issued["error_summary"], Value::Null);
    assert!(issued["id"].as_str().is_some());
    assert_eq!(
        issued["domains"],
        json!(["sslmaster.example.com", "www.sslmaster.example.com"])
    );
    assert_eq!(
        issued["skipped_wildcards"],
        json!(["*.sslmaster.example.com"])
    );
    let certbot_calls = runner.certbot_calls();
    assert_eq!(
        certbot_calls.len(),
        certbot_before + 1,
        "certbot invoked once"
    );
    let args = certbot_calls.last().expect("certbot args");
    assert_eq!(args.first().map(String::as_str), Some("certonly"));
    assert!(args.contains(&"--nginx".to_string()), "{args:?}");
    assert!(!args.contains(&"--apache".to_string()), "{args:?}");
    let cert_name_pos = args
        .iter()
        .position(|a| a == "--cert-name")
        .expect("--cert-name");
    assert_eq!(
        args.get(cert_name_pos + 1).map(String::as_str),
        Some("sslmaster.example.com")
    );
    let d_values: Vec<&str> = args
        .windows(2)
        .filter(|w| w[0] == "-d")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(
        d_values,
        vec!["sslmaster.example.com", "www.sslmaster.example.com"]
    );
    for flag in [
        "--non-interactive",
        "--agree-tos",
        "--keep-until-expiring",
        "--expand",
    ] {
        assert!(args.contains(&flag.to_string()), "missing {flag}: {args:?}");
    }
    let email_pos = args.iter().position(|a| a == "--email").expect("--email");
    assert_eq!(
        args.get(email_pos + 1).map(String::as_str),
        Some("ops@example.com")
    );

    // Master-local certbot is followed by vhost render + config test + reload.
    let all_calls = runner.calls();
    let certbot_idx = all_calls
        .iter()
        .rposition(|(b, _)| *b == AllowedBinary::Certbot)
        .expect("certbot call");
    let after_certbot = &all_calls[certbot_idx + 1..];
    assert!(
        after_certbot
            .iter()
            .any(|(b, a)| *b == AllowedBinary::Nginx && a == &vec!["-t".to_string()]),
        "nginx -t must run after certbot: {after_certbot:?}"
    );
    assert!(
        after_certbot
            .iter()
            .any(|(b, a)| *b == AllowedBinary::Systemctl && a.contains(&"reload".to_string())),
        "webserver reload must run after certbot: {after_certbot:?}"
    );
    let vhost_path = nginx_sites_dir.join("sslmaster.example.com.conf");
    let vhost_after_issue = std::fs::read_to_string(&vhost_path).expect("vhost after issue");
    assert!(
        vhost_after_issue.contains("listen 443 ssl;"),
        "{vhost_after_issue}"
    );
    assert!(
        vhost_after_issue
            .contains("ssl_certificate /etc/letsencrypt/live/sslmaster.example.com/fullchain.pem;"),
        "{vhost_after_issue}"
    );
    assert!(
        vhost_after_issue.contains(
            "ssl_certificate_key /etc/letsencrypt/live/sslmaster.example.com/privkey.pem;"
        ),
        "{vhost_after_issue}"
    );
    let flag_after_issue: i64 =
        sqlx::query_scalar("SELECT ssl_enabled FROM websites WHERE id = ?1")
            .bind(ssl_site_id.to_string())
            .fetch_one(&pool)
            .await
            .expect("flag");
    assert_eq!(flag_after_issue, 1);

    // No certificate files exist yet (fake certbot wrote none): status is pending, not issued.
    let (status, pending_ssl) = call(
        &app,
        "GET",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pending_ssl}");
    assert_eq!(pending_ssl["enabled"], true);
    assert_eq!(pending_ssl["status"], "pending");
    assert_eq!(pending_ssl["certificate_present"], false);
    assert_eq!(pending_ssl["renewable"], false);
    assert_eq!(
        pending_ssl["certificate_path"],
        "/etc/letsencrypt/live/sslmaster.example.com/fullchain.pem"
    );
    assert_eq!(
        pending_ssl["key_path"],
        "/etc/letsencrypt/live/sslmaster.example.com/privkey.pem"
    );
    assert_eq!(pending_ssl["issuer"], "letsencrypt");
    assert!(pending_ssl["note"]
        .as_str()
        .expect("note")
        .contains("no Let's Encrypt certificate is on disk"));

    // Place a real certificate fixture on disk (simulating Certbot output).
    let live_dir = letsencrypt_dir.join("live").join("sslmaster.example.com");
    std::fs::create_dir_all(&live_dir).expect("mkdir live");
    std::fs::write(live_dir.join("fullchain.pem"), VALID_SSL_CERT_PEM).expect("write cert");
    std::fs::write(live_dir.join("privkey.pem"), "dummy-private-key").expect("write key");

    let (status, issued_status) = call(
        &app,
        "GET",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{issued_status}");
    assert_eq!(issued_status["enabled"], true);
    assert_eq!(issued_status["status"], "issued");
    assert_eq!(issued_status["certificate_present"], true);
    assert!(issued_status["not_before"]
        .as_str()
        .expect("not_before")
        .starts_with("2026-12-01"));
    assert!(issued_status["not_after"]
        .as_str()
        .expect("not_after")
        .starts_with("2027-06-01"));
    let days = issued_status["days_remaining"]
        .as_i64()
        .expect("days_remaining");
    assert!(days > 0, "days_remaining={days}");
    assert_eq!(
        issued_status["covered_domains"],
        json!(["sslmaster.example.com", "www.sslmaster.example.com"])
    );
    assert_eq!(issued_status["renewable"], false);
    assert_eq!(issued_status["issuer"], "letsencrypt");
    assert!(issued_status["note"]
        .as_str()
        .expect("note")
        .contains("present on this Master"));

    // PUT enabled=false renders without TLS, keeps certificate files, clears the flag.
    let (status, disabled) = call(
        &app,
        "PUT",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    assert_eq!(disabled["operation"]["queued"], false);
    assert_eq!(disabled["operation"]["execution_target"], "master_local");
    assert_eq!(disabled["ssl"]["enabled"], false);
    assert_eq!(disabled["ssl"]["status"], "disabled");
    assert_eq!(disabled["ssl"]["certificate_present"], true);
    assert!(disabled["ssl"]["note"]
        .as_str()
        .expect("note")
        .contains("certificate exists on disk"));
    assert!(live_dir.join("fullchain.pem").is_file());
    assert!(live_dir.join("privkey.pem").is_file());
    let flag_disabled: i64 = sqlx::query_scalar("SELECT ssl_enabled FROM websites WHERE id = ?1")
        .bind(ssl_site_id.to_string())
        .fetch_one(&pool)
        .await
        .expect("flag");
    assert_eq!(flag_disabled, 0);
    let vhost_after_disable = std::fs::read_to_string(&vhost_path).expect("vhost");
    assert!(
        !vhost_after_disable.contains("listen 443 ssl;"),
        "{vhost_after_disable}"
    );
    assert!(
        !vhost_after_disable.contains("letsencrypt/live/sslmaster.example.com"),
        "{vhost_after_disable}"
    );
    let (status, cfg_off) = call(
        &app,
        "GET",
        &format!("{ssl_site}/config"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cfg_off_str = cfg_off["content"].as_str().expect("cfg");
    assert!(!cfg_off_str.contains("listen 443 ssl;"), "{cfg_off_str}");
    assert!(
        !cfg_off_str.contains("letsencrypt/live/sslmaster.example.com"),
        "{cfg_off_str}"
    );

    // PUT enabled=true with a valid certificate re-renders TLS config.
    let (status, enabled) = call(
        &app,
        "PUT",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    assert_eq!(enabled["operation"]["queued"], false);
    assert_eq!(enabled["ssl"]["enabled"], true);
    assert_eq!(enabled["ssl"]["status"], "issued");
    assert_eq!(enabled["ssl"]["certificate_present"], true);
    let flag_enabled: i64 = sqlx::query_scalar("SELECT ssl_enabled FROM websites WHERE id = ?1")
        .bind(ssl_site_id.to_string())
        .fetch_one(&pool)
        .await
        .expect("flag");
    assert_eq!(flag_enabled, 1);
    let (status, cfg_on) = call(
        &app,
        "GET",
        &format!("{ssl_site}/config"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cfg_on_str = cfg_on["content"].as_str().expect("cfg");
    assert!(cfg_on_str.contains("listen 443 ssl;"), "{cfg_on_str}");
    assert!(
        cfg_on_str
            .contains("ssl_certificate /etc/letsencrypt/live/sslmaster.example.com/fullchain.pem;"),
        "{cfg_on_str}"
    );
    assert!(
        cfg_on_str.contains(
            "ssl_certificate_key /etc/letsencrypt/live/sslmaster.example.com/privkey.pem;"
        ),
        "{cfg_on_str}"
    );

    // Expired certificate on disk -> status expired + renewable, PUT enable rejected.
    std::fs::write(live_dir.join("fullchain.pem"), EXPIRED_SSL_CERT_PEM)
        .expect("write expired cert");
    let (status, expired_status) = call(
        &app,
        "GET",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{expired_status}");
    assert_eq!(expired_status["enabled"], true);
    assert_eq!(expired_status["status"], "expired");
    assert_eq!(expired_status["certificate_present"], true);
    assert!(expired_status["not_after"]
        .as_str()
        .expect("not_after")
        .starts_with("2026-01-01"));
    assert!(expired_status["days_remaining"].as_i64().expect("days") < 0);
    assert_eq!(expired_status["renewable"], true);
    assert!(expired_status["note"]
        .as_str()
        .expect("note")
        .contains("expired"));
    let (status, enable_expired) = call(
        &app,
        "PUT",
        &format!("{ssl_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{enable_expired}");
    assert!(enable_expired["error"]["message"]
        .as_str()
        .expect("message")
        .contains("expired"));

    // Renewal endpoint: cert-name = primary, SANs kept with --expand, forced renewal.
    let certbot_before_renew = runner.certbot_calls().len();
    let (status, renewed) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl/renew"),
        Some(&admin_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    assert_eq!(renewed["queued"], false);
    assert_eq!(renewed["execution_target"], "master_local");
    assert!(renewed["job_id"].as_str().is_some());
    assert!(renewed["summary"]
        .as_str()
        .expect("summary")
        .contains("Renewed SSL certificate for 'sslmaster.example.com'"));
    let renew_calls = runner.certbot_calls();
    assert_eq!(renew_calls.len(), certbot_before_renew + 1);
    let renew_args = renew_calls.last().expect("renew args");
    assert_eq!(renew_args.first().map(String::as_str), Some("certonly"));
    assert!(
        renew_args.contains(&"--nginx".to_string()),
        "{renew_args:?}"
    );
    let cert_name_pos = renew_args
        .iter()
        .position(|a| a == "--cert-name")
        .expect("--cert-name");
    assert_eq!(
        renew_args.get(cert_name_pos + 1).map(String::as_str),
        Some("sslmaster.example.com")
    );
    let renew_d: Vec<&str> = renew_args
        .windows(2)
        .filter(|w| w[0] == "-d")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(
        renew_d,
        vec!["sslmaster.example.com", "www.sslmaster.example.com"]
    );
    assert!(
        renew_args.contains(&"--expand".to_string()),
        "{renew_args:?}"
    );
    assert!(
        renew_args.contains(&"--force-renewal".to_string()),
        "{renew_args:?}"
    );
    assert!(
        !renew_args.contains(&"--email".to_string()),
        "{renew_args:?}"
    );
    assert!(
        !renew_args.contains(&"--keep-until-expiring".to_string()),
        "{renew_args:?}"
    );

    // Renewal with explicit domains + email forwards them to certbot.
    let (status, renewed_explicit) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl/renew"),
        Some(&admin_token),
        Some(json!({ "email": "renew@example.com", "domains": ["www.sslmaster.example.com"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{renewed_explicit}");
    let renew_explicit_args = runner.certbot_calls().pop().expect("renew args 2");
    let explicit_d: Vec<&str> = renew_explicit_args
        .windows(2)
        .filter(|w| w[0] == "-d")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(
        explicit_d,
        vec!["sslmaster.example.com", "www.sslmaster.example.com"]
    );
    let email_pos = renew_explicit_args
        .iter()
        .position(|a| a == "--email")
        .expect("--email");
    assert_eq!(
        renew_explicit_args.get(email_pos + 1).map(String::as_str),
        Some("renew@example.com")
    );

    // Renewal validation errors.
    let (status, _) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl/renew"),
        Some(&admin_token),
        Some(json!({ "domains": ["*.sslmaster.example.com"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl/renew"),
        Some(&admin_token),
        Some(json!({ "email": "bad-email" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &app,
        "POST",
        &format!("{ssl_site}/ssl/renew"),
        Some(&admin_token),
        Some(json!({ "domains": ["unbound.example.net"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Failed issuance on Master must NOT flip ssl_enabled or render a TLS vhost.
    let fail_site_id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO websites (id, node_id, domain, site_slug, linux_user, document_root, webserver, php_version, fpm_socket, ssl_enabled, status, created_at)
         VALUES (?1, ?2, 'failssl.example.com', 'failssl', 'ru_failssl', '/www/wwwroot/failssl/public_html', 'nginx', NULL, NULL, 0, 'active', '2026-12-10T00:00:00Z')",
    )
    .bind(fail_site_id.to_string())
    .bind(&master_id)
    .execute(&pool)
    .await
    .expect("insert fail site");
    let fail_site = format!("/api/v1/websites/{fail_site_id}");
    runner.fail_certbot.store(true, Ordering::SeqCst);
    let (status, failed_issue) = call(
        &app,
        "POST",
        &format!("{fail_site}/ssl"),
        Some(&admin_token),
        Some(json!({ "email": "ops@example.com" })),
    )
    .await;
    runner.fail_certbot.store(false, Ordering::SeqCst);
    assert_eq!(status, StatusCode::BAD_REQUEST, "{failed_issue}");
    let fail_flag: i64 = sqlx::query_scalar("SELECT ssl_enabled FROM websites WHERE id = ?1")
        .bind(fail_site_id.to_string())
        .fetch_one(&pool)
        .await
        .expect("flag");
    assert_eq!(fail_flag, 0);
    let (status, fail_ssl) = call(
        &app,
        "GET",
        &format!("{fail_site}/ssl"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fail_ssl}");
    assert_eq!(fail_ssl["enabled"], false);
    assert_eq!(fail_ssl["status"], "disabled");
    assert_eq!(fail_ssl["certificate_present"], false);
    assert!(
        !nginx_sites_dir.join("failssl.example.com.conf").exists(),
        "failed issue must not render a TLS vhost"
    );

    // Viewer RBAC on SSL endpoints: read allowed, issue/renew/toggle forbidden.
    let (status, viewer_ssl) = call(
        &app,
        "GET",
        &format!("{ssl_site}/ssl"),
        Some(&viewer_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{viewer_ssl}");
    let (status, _) = call(
        &app,
        "PUT",
        &format!("{ssl_site}/ssl"),
        Some(&viewer_token),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Viewer RBAC on site tabs: reads allowed, mutations forbidden.
    let (status, _) = call(
        &app,
        "GET",
        &format!("{base_site}/domains"),
        Some(&viewer_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        "POST",
        &format!("{base_site}/domains"),
        Some(&viewer_token),
        Some(json!({ "domain": "viewer.example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &app,
        "GET",
        &format!("/api/v1/websites/{master_site_id}/logs"),
        Some(&viewer_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // ---------------- Enrolled Agent RUAP Live File Operations ----------------
    let (status, tok_json) = call(
        &app,
        "POST",
        "/api/v1/enrollment-tokens",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{tok_json}");
    let enrollment_token = tok_json["enrollment_token"]
        .as_str()
        .expect("enrollment token")
        .to_string();

    let (agent_sk, agent_vk) = red_union_security::generate_keypair();
    let (status, enroll_json) = call(
        &app,
        "POST",
        "/api/v1/agent/enroll",
        None,
        Some(json!({
            "protocol_version": red_union_protocol::RUAP_PROTOCOL_VERSION,
            "enrollment_token": enrollment_token,
            "hostname": "worker-live",
            "os_name": "Ubuntu",
            "os_version": "24.04",
            "agent_version": "0.1.0",
            "agent_public_key_b64": red_union_security::encode_verifying_key(&agent_vk),
            "capabilities": ["file_manager"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{enroll_json}");
    let enrolled_node_id =
        uuid::Uuid::parse_str(enroll_json["node_id"].as_str().expect("enrolled node id"))
            .expect("uuid");
    let master_vk = red_union_security::decode_verifying_key(
        enroll_json["master_public_key_b64"]
            .as_str()
            .expect("master pk"),
    )
    .expect("master vk");

    let stop_agent = Arc::new(AtomicBool::new(false));
    let stop_agent_loop = stop_agent.clone();
    let app_for_agent = app.clone();
    let runner_for_agent = runner.clone();
    let manifests_for_agent = PathBuf::from("../../manifests");
    let os_for_agent = AppState::detect_os_info();
    let agent_task = tokio::spawn(async move {
        let replay = red_union_security::ReplayGuard::new(120);
        while !stop_agent_loop.load(Ordering::SeqCst) {
            let ts = chrono::Utc::now().to_rfc3339();
            let nonce = uuid::Uuid::new_v4().to_string();
            let canonical = format!("{enrolled_node_id}:{ts}:{nonce}");
            let sig = red_union_security::sign_payload(&agent_sk, &canonical).expect("sign");
            let req = Request::builder()
                .method("GET")
                .uri(format!("/api/v1/agent/jobs/{enrolled_node_id}"))
                .header("x-ruap-timestamp", &ts)
                .header("x-ruap-nonce", &nonce)
                .header("x-ruap-signature", &sig)
                .body(Body::empty())
                .expect("pull req");
            let res = app_for_agent.clone().oneshot(req).await.expect("pull res");
            if res.status() == StatusCode::OK {
                let bytes = axum::body::to_bytes(res.into_body(), 8 * 1024 * 1024)
                    .await
                    .expect("pull bytes");
                let jobs: Vec<
                    red_union_protocol::SignedRuapMessage<red_union_protocol::DispatchedJob>,
                > = serde_json::from_slice(&bytes).expect("jobs json");
                for signed_job in jobs {
                    signed_job
                        .verify(&master_vk, &replay, chrono::Utc::now())
                        .expect("verify job");
                    let job = &signed_job.envelope.payload;
                    let typed_op =
                        red_union_operation_registry::TypedOperation::parse_and_validate(
                            &job.operation,
                            &job.parameters,
                        )
                        .expect("parse op");
                    let report = match red_union_job_engine::execute_typed_operation(
                        runner_for_agent.as_ref(),
                        &manifests_for_agent,
                        &os_for_agent,
                        &typed_op,
                    )
                    .await
                    {
                        Ok(out) => red_union_protocol::JobReport {
                            job_id: job.job_id,
                            idempotency_key: job.idempotency_key.clone(),
                            state: red_union_core::JobState::Succeeded,
                            output_summary: Some(out.summary),
                            result_data: out
                                .data
                                .or_else(|| out.output.and_then(|o| serde_json::to_value(o).ok())),
                            error_summary: None,
                            reported_at: chrono::Utc::now(),
                        },
                        Err(err) => red_union_protocol::JobReport {
                            job_id: job.job_id,
                            idempotency_key: job.idempotency_key.clone(),
                            state: red_union_core::JobState::Failed,
                            output_summary: None,
                            result_data: None,
                            error_summary: Some(err.to_string()),
                            reported_at: chrono::Utc::now(),
                        },
                    };
                    let signed_report = red_union_protocol::SignedRuapMessage::seal(
                        enrolled_node_id.to_string(),
                        &agent_sk,
                        report,
                    )
                    .expect("seal report");
                    let _ = call(
                        &app_for_agent,
                        "POST",
                        &format!("/api/v1/agent/jobs/{}/report", job.job_id),
                        None,
                        Some(serde_json::to_value(&signed_report).expect("report json")),
                    )
                    .await;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    });

    let (status, agent_roots) = call(
        &app,
        "GET",
        &format!("/api/v1/files/roots?node_id={enrolled_node_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{agent_roots}");
    assert_eq!(agent_roots["roots"][0].as_str(), Some(root_str.as_str()));

    let (status, agent_listing) = call(
        &app,
        "GET",
        &format!("/api/v1/files?node_id={enrolled_node_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{agent_listing}");
    assert_eq!(agent_listing["path"].as_str(), Some(root_str.as_str()));

    let (status, agent_preview) = call(
        &app,
        "GET",
        &format!(
            "/api/v1/files/content?node_id={enrolled_node_id}&path={}",
            url_encode(&hello_path)
        ),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{agent_preview}");
    assert_eq!(agent_preview["content"].as_str(), Some("hello world"));

    stop_agent.store(true, Ordering::SeqCst);
    let _ = agent_task.await;

    pool.close().await;
    let _ = std::fs::remove_dir_all(&base);
}

fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
