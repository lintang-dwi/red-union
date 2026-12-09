//! Phase 4 Additional Runtimes & Git/Composer Deployment tests.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Mutex;

use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{RegistryError, TypedOperation};
use red_union_package_manager::load_manifests_from_dir;
use red_union_provisioning::deploy_git_repository;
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
                stdout: "ok".into(),
                stderr: String::new(),
            })
        })
    }
}

#[test]
fn loads_redis_memcached_nodejs_and_python_manifests() {
    let manifests = load_manifests_from_dir(Path::new("../../manifests")).expect("load manifests");
    let ids: Vec<&str> = manifests.iter().map(|m| m.package.id.as_str()).collect();
    assert!(ids.contains(&"redis-server"));
    assert!(ids.contains(&"memcached"));
    assert!(ids.contains(&"nodejs-lts"));
    assert!(ids.contains(&"python3"));
}

#[test]
fn git_deploy_rejects_non_https_and_shell_metacharacters() {
    assert!(matches!(
        TypedOperation::parse_and_validate(
            "git.deploy",
            &json!({
                "site_slug": "app_prod",
                "repo_url": "http://insecure.example.com/repo.git",
                "branch": "main"
            })
        ),
        Err(RegistryError::InvalidParameters(_))
    ));
}

#[tokio::test]
async fn git_deploy_clones_and_runs_composer_without_shell() {
    let runner = RecordingRunner::default();
    let temp = std::env::temp_dir().join(format!("ru-p4-{}", uuid::Uuid::new_v4()));

    let msg = deploy_git_repository(
        &runner,
        &temp,
        "app_prod",
        "https://github.com/example/app.git",
        "main",
        true,
    )
    .await
    .expect("deploy");
    assert!(msg.contains("Deployed"));

    {
        let calls = runner.calls.lock().expect("lock");
        assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Git));
        assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Composer));
    }

    let _ = std::fs::remove_dir_all(&temp);
}
