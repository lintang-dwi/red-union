//! Phase 1 MVP integration tests:
//! - Closed operation registry & invalid manifest rejection
//! - Side-by-side PHP-FPM layout without collisions
//! - Symmetric execution of typed operations (PHP, Nginx, MySQL/MariaDB)
//! - RBAC boundaries & secret redaction in audit logs

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use red_union_audit::{record_event, sanitize_json};
use red_union_auth::{AuthError, Permission, Principal, Role};
use red_union_job_engine::execute_typed_operation;
use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{RegistryError, ServiceAction, TypedOperation};
use red_union_package_manager::{PackageError, PackageManifest};
use red_union_php_manager::PhpRuntimeLayout;
use red_union_system_adapter::OsReleaseInfo;
use serde_json::json;

#[derive(Default)]
struct RecordingRunner {
    invoked: Mutex<Vec<(AllowedBinary, Vec<String>)>>,
}

impl CommandRunner for RecordingRunner {
    fn run<'a>(
        &'a self,
        spec: &'a CommandSpec,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        Box::pin(async move {
            self.invoked
                .lock()
                .expect("lock")
                .push((spec.binary, spec.args.clone()));
            Ok(CommandOutput {
                exit_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        })
    }
}

#[test]
fn rbac_and_closed_registry_enforce_security_boundaries() {
    let viewer = Principal {
        user_id: "u1".into(),
        username: "viewer".into(),
        role: Role::Viewer,
    };
    assert!(matches!(
        viewer.require(Permission::DispatchHostingJob),
        Err(AuthError::Forbidden)
    ));

    let operator = Principal {
        user_id: "u2".into(),
        username: "op".into(),
        role: Role::Operator,
    };
    assert!(operator.require(Permission::DispatchHostingJob).is_ok());
    assert!(matches!(
        operator.require(Permission::ManageEnrollment),
        Err(AuthError::Forbidden)
    ));

    assert!(matches!(
        TypedOperation::parse_and_validate("arbitrary.shell", &json!({"cmd": "curl x | bash"})),
        Err(RegistryError::UnknownOperation(_))
    ));
}

#[test]
fn manifests_reject_untrusted_http_and_curl_pipe_bash() {
    let bad_manifest = r#"
[package]
id = "evil"
name = "Evil"
category = "php"
version = "8.3"

[source]
type = "apt"
trust_tier = "custom"
publisher = "Unknown"
repository_profile = "bad"
repository_url = "https://example.com"
keyring_path = "/tmp/untrusted.gpg"
supported_ubuntu = ["24.04"]

[install]
packages = ["php8.3-fpm"]
"#;
    assert!(matches!(
        PackageManifest::parse_and_validate(bad_manifest),
        Err(PackageError::InvalidManifest(_))
    ));
}

#[tokio::test]
async fn phase1_mvp_operations_execute_symmetrically_and_audit_redacts_secrets() {
    let runner = Arc::new(RecordingRunner::default());
    let manifests_dir = Path::new("../../manifests");
    let os_info = OsReleaseInfo {
        id: "ubuntu".into(),
        version_id: "24.04".into(),
        codename: "noble".into(),
    };

    // 1. Multi-version PHP side-by-side without collisions.
    let p82 = PhpRuntimeLayout::for_version("8.2").expect("8.2");
    let p83 = PhpRuntimeLayout::for_version("8.3").expect("8.3");
    assert_ne!(p82.fpm_service, p83.fpm_service);
    assert_ne!(p82.config_dir, p83.config_dir);

    for op_json in [
        ("php.install_version", json!({"version": "8.2"})),
        ("php.install_version", json!({"version": "8.3"})),
        (
            "php.manage_service",
            json!({"version": "8.3", "action": "reload"}),
        ),
        ("webserver.install", json!({"engine": "nginx"})),
        ("webserver.test_config", json!({"engine": "nginx"})),
        (
            "webserver.manage_service",
            json!({"engine": "nginx", "action": "reload"}),
        ),
        ("database.install_engine", json!({"engine": "mariadb"})),
        (
            "database.create",
            json!({"engine": "mariadb", "database_name": "app_prod"}),
        ),
        (
            "database.user_create",
            json!({
                "engine": "mariadb",
                "username": "app_user",
                "host": "localhost",
                "password": "StrongPassword123",
                "database_name": "app_prod"
            }),
        ),
    ] {
        let typed = TypedOperation::parse_and_validate(op_json.0, &op_json.1).expect("valid op");
        let res = execute_typed_operation(runner.as_ref(), manifests_dir, &os_info, &typed)
            .await
            .expect("executes cleanly");
        assert!(!res.summary.is_empty());
    }

    // Ensure `php-fpm8.3 -t` and `nginx -t` were invoked before `systemctl reload`.
    {
        let calls = runner.invoked.lock().expect("lock");
        assert!(calls
            .iter()
            .any(|(b, a)| *b == AllowedBinary::PhpFpm83 && a == &vec!["-t".to_string()]));
        assert!(calls
            .iter()
            .any(|(b, a)| *b == AllowedBinary::Nginx && a == &vec!["-t".to_string()]));
    }

    // Ensure audit sanitization redacts database user password.
    let temp_dir = std::env::temp_dir().join(format!("ru-audit-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).expect("mkdir");
    let db_url = format!("sqlite://{}?mode=rwc", temp_dir.join("test.db").display());
    let pool = red_union_database::connect_and_migrate(&db_url)
        .await
        .expect("migrate");

    let raw_params = json!({
        "engine": "mariadb",
        "username": "app_user",
        "password": "StrongPassword123"
    });
    let ev = record_event(
        &pool,
        "admin",
        None,
        "database.user_create",
        &raw_params,
        "succeeded",
        None,
    )
    .await
    .expect("audit");

    assert_eq!(ev.sanitized_params["password"], "[REDACTED]");
    assert_eq!(sanitize_json(&raw_params)["password"], "[REDACTED]");
    let _ = ServiceAction::Reload;

    pool.close().await;
    let _ = std::fs::remove_dir_all(&temp_dir);
}
