//! Tests for Hyperion-parity features:
//! - Transactional multi-step rollback on failed website provisioning
//! - Kernel disk quota (`setquota`), SFTP (`usermod`), off-site backup (`rclone`), and WAF toggle

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Mutex;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{TypedOperation, WebServerEngine};
use red_union_provisioning::{
    apply_site_quota, configure_sftp_user, provision_website, sync_backup_offsite,
    ProvisioningError, ProvisioningRoots, SiteIsolationSpec,
};
use serde_json::json;

struct FailOnNginxTestRunner;

impl CommandRunner for FailOnNginxTestRunner {
    fn run<'a>(
        &'a self,
        spec: &'a CommandSpec,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        Box::pin(async move {
            let exit_code = if spec.binary == AllowedBinary::Nginx {
                1
            } else {
                0
            };
            Ok(CommandOutput {
                exit_code,
                stdout: String::new(),
                stderr: if exit_code != 0 {
                    "nginx: [emerg] invalid vhost".into()
                } else {
                    String::new()
                },
            })
        })
    }
}

#[derive(Default)]
struct RecordingRunner {
    calls: Mutex<Vec<(AllowedBinary, Vec<String>)>>,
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
            Ok(CommandOutput {
                exit_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        })
    }
}

#[tokio::test]
async fn transactional_provision_rolls_back_pool_and_site_dir_on_vhost_failure() {
    let temp = std::env::temp_dir().join(format!("ru-tx-rb-{}", uuid::Uuid::new_v4()));
    let roots = ProvisioningRoots {
        www_root: temp.join("www"),
        nginx_sites_dir: temp.join("nginx"),
        apache_sites_dir: temp.join("apache"),
        php_etc_root: temp.join("php"),
    };
    let spec =
        SiteIsolationSpec::new("rollback.example.com", "rb_site", Some("8.3")).expect("valid spec");

    let res = provision_website(
        &FailOnNginxTestRunner,
        &roots,
        &spec,
        WebServerEngine::Nginx,
    )
    .await;
    assert!(matches!(res, Err(ProvisioningError::WebServer(_))));

    // Both the PHP-FPM pool and the site directory must be rolled back.
    assert!(!roots
        .php_etc_root
        .join("8.3/fpm/pool.d/rb_site.conf")
        .exists());
    assert!(!roots.www_root.join("rb_site").exists());

    let _ = std::fs::remove_dir_all(&temp);
}

#[tokio::test]
async fn quota_sftp_offsite_backup_and_waf_validate_and_execute() {
    let runner = RecordingRunner::default();
    apply_site_quota(&runner, "app_prod", 2048)
        .await
        .expect("quota");
    configure_sftp_user(&runner, "app_prod", true)
        .await
        .expect("sftp");
    sync_backup_offsite(
        &runner,
        Path::new("/var/backups/red-union"),
        "app_prod",
        "s3_prod",
    )
    .await
    .expect("offsite");

    let waf = TypedOperation::parse_and_validate(
        "website.toggle_waf",
        &json!({"domain": "app.example.com", "enabled": true}),
    )
    .expect("waf");
    assert_eq!(waf.operation_name(), "website.toggle_waf");

    let calls = runner.calls.lock().expect("lock");
    assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Setquota));
    assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Usermod));
    assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Rclone));
}
