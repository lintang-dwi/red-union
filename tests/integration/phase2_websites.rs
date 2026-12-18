//! Phase 2 Website & Domain Management integration tests:
//! - Domain, email, and site_slug validation
//! - Per-site Linux user, docroot, isolated PHP-FPM pool, and Nginx/Apache vhost provisioning
//! - Config validation (`php-fpm -t`, `nginx -t`) before reload
//! - Let's Encrypt certbot typed arguments

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{RegistryError, TypedOperation, WebServerEngine};
use red_union_provisioning::{
    issue_ssl_certificate, provision_website, remove_website_configs, ProvisioningRoots,
    SiteIsolationSpec,
};
use serde_json::json;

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
                stdout: "200".into(),
                stderr: String::new(),
            })
        })
    }
}

#[test]
fn rejects_unsafe_domains_slugs_and_emails() {
    assert!(matches!(
        TypedOperation::parse_and_validate(
            "website.provision",
            &json!({
                "domain": "bad;rm -rf /.com",
                "site_slug": "ok_site",
                "webserver": "nginx",
                "php_version": "8.3"
            })
        ),
        Err(RegistryError::InvalidParameters(_))
    ));

    assert!(matches!(
        TypedOperation::parse_and_validate(
            "website.provision",
            &json!({
                "domain": "valid.example.com",
                "site_slug": "../escape",
                "webserver": "nginx"
            })
        ),
        Err(RegistryError::InvalidParameters(_))
    ));

    assert!(matches!(
        TypedOperation::parse_and_validate(
            "website.issue_ssl",
            &json!({
                "domain": "valid.example.com",
                "email": "bad;user@example.com",
                "webserver": "nginx"
            })
        ),
        Err(RegistryError::InvalidParameters(_))
    ));
}

#[tokio::test]
async fn provisions_isolated_site_with_nginx_php_fpm_pool_and_ssl() {
    let temp = std::env::temp_dir().join(format!("ru-p2-{}", uuid::Uuid::new_v4()));
    let roots = ProvisioningRoots {
        www_root: temp.join("www"),
        nginx_sites_dir: temp.join("nginx"),
        apache_sites_dir: temp.join("apache"),
        php_etc_root: temp.join("php"),
    };

    let spec = SiteIsolationSpec::new("shop.example.com", "shop_prod", Some("8.3"))
        .expect("valid isolation spec");
    let runner = RecordingRunner::default();

    let summary = provision_website(&runner, &roots, &spec, WebServerEngine::Nginx)
        .await
        .expect("provision succeeds");
    assert!(summary.contains("ru_shop_prod"));

    assert!(roots.www_root.join("shop_prod/public_html").is_dir());
    assert!(roots.www_root.join("shop_prod/logs").is_dir());
    let pool_file = roots.php_etc_root.join("8.3/fpm/pool.d/shop_prod.conf");
    assert!(pool_file.is_file());
    let vhost_file = roots.nginx_sites_dir.join("shop.example.com.conf");
    assert!(vhost_file.is_file());

    let ssl_out = issue_ssl_certificate(
        &runner,
        "shop.example.com",
        &[
            "shop.example.com".to_string(),
            "www.shop.example.com".to_string(),
        ],
        "ops@example.com",
        WebServerEngine::Nginx,
    )
    .await
    .expect("ssl");
    assert_eq!(ssl_out.exit_code, 0);

    {
        let calls = runner.calls.lock().expect("lock");
        assert!(calls
            .iter()
            .any(|(b, a)| *b == AllowedBinary::Useradd && a.contains(&"ru_shop_prod".to_string())));
        assert!(calls
            .iter()
            .any(|(b, a)| *b == AllowedBinary::PhpFpm83 && a == &vec!["-t".to_string()]));
        assert!(calls
            .iter()
            .any(|(b, a)| *b == AllowedBinary::Nginx && a == &vec!["-t".to_string()]));
        assert!(calls.iter().any(|(b, a)| {
            *b == AllowedBinary::Certbot
                && a.first().map(String::as_str) == Some("certonly")
                && a.contains(&"--nginx".to_string())
                && a.contains(&"--cert-name".to_string())
                && a.contains(&"shop.example.com".to_string())
                && a.contains(&"www.shop.example.com".to_string())
                && a.contains(&"--keep-until-expiring".to_string())
                && a.contains(&"--expand".to_string())
        }));
    }

    remove_website_configs(&runner, &roots, &spec, WebServerEngine::Nginx)
        .await
        .expect("remove");
    assert!(!vhost_file.exists());
    assert!(!pool_file.exists());

    let _ = std::fs::remove_dir_all(&temp);
}
