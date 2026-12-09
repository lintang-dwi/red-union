//! Idempotency, crash-recovery reconciliation, and Nginx config rollback tests.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};

use red_union_job_engine::{enqueue_idempotent_job, EnqueueJobInput, JobEventBus};
use red_union_operation_executor::{CommandOutput, CommandRunner, CommandSpec, ExecutorError};
use red_union_operation_registry::WebServerEngine;
use red_union_webserver_manager::{apply_config_safely, WebServerError};

struct FailingConfigTestRunner {
    calls: AtomicUsize,
}

impl CommandRunner for FailingConfigTestRunner {
    fn run<'a>(
        &'a self,
        _spec: &'a CommandSpec,
    ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(CommandOutput {
                exit_code: 1,
                stdout: String::new(),
                stderr: "nginx: [emerg] unexpected '}' in /etc/nginx/nginx.conf:12".into(),
            })
        })
    }
}

#[tokio::test]
async fn duplicate_idempotency_key_returns_existing_job_without_requeueing() {
    let temp_dir = std::env::temp_dir().join(format!("ru-idem-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).expect("mkdir");
    let db_url = format!("sqlite://{}?mode=rwc", temp_dir.join("test.db").display());

    let pool = red_union_database::connect_and_migrate(&db_url)
        .await
        .expect("migrate");
    let master = red_union_database::ensure_master_node(&pool, "master", "ubuntu", "24.04")
        .await
        .expect("master");
    let bus = JobEventBus::default();

    let (first, created_first) = enqueue_idempotent_job(
        &pool,
        &bus,
        EnqueueJobInput {
            node_id: master.id,
            idempotency_key: "same-key-123",
            operation: "webserver.test_config",
            sanitized_params_json: "{\"engine\":\"nginx\"}",
            actor: "admin",
            timeout_secs: 30,
        },
    )
    .await
    .expect("first enqueue");
    assert!(created_first);

    let (second, created_second) = enqueue_idempotent_job(
        &pool,
        &bus,
        EnqueueJobInput {
            node_id: master.id,
            idempotency_key: "same-key-123",
            operation: "webserver.test_config",
            sanitized_params_json: "{\"engine\":\"nginx\"}",
            actor: "admin",
            timeout_secs: 30,
        },
    )
    .await
    .expect("second enqueue");
    assert!(!created_second);
    assert_eq!(first.id, second.id);

    pool.close().await;
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[tokio::test]
async fn failed_nginx_config_test_preserves_last_known_good_config() {
    let dir = std::env::temp_dir().join(format!("ru-nginx-rb-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let conf_path = dir.join("site.conf");
    std::fs::write(&conf_path, b"server { listen 80; }").expect("seed valid config");

    let runner = FailingConfigTestRunner {
        calls: AtomicUsize::new(0),
    };

    let res = apply_config_safely(
        &runner,
        WebServerEngine::Nginx,
        &conf_path,
        &[dir.as_path()],
        b"server { broken_directive }",
    )
    .await;

    assert!(matches!(
        res,
        Err(WebServerError::ConfigValidationFailed(_))
    ));
    // Must only have called `nginx -t` (1 call), never `systemctl reload`.
    assert_eq!(runner.calls.load(Ordering::SeqCst), 1);
    // Last known-good config must be intact.
    assert_eq!(
        std::fs::read(&conf_path).expect("read"),
        b"server { listen 80; }"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
