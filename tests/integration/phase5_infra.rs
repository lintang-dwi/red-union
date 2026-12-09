//! Phase 5 Advanced Infrastructure tests:
//! - Monitoring threshold alerts
//! - Firewall (ufw), storage (df), and optional Docker typed operations
//! - Multi-distro support (Ubuntu 22.04/24.04 + Debian 12)

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Mutex;

use red_union_job_engine::execute_typed_operation;
use red_union_monitoring::evaluate_alerts;
use red_union_operation_executor::{
    AllowedBinary, CommandOutput, CommandRunner, CommandSpec, ExecutorError,
};
use red_union_operation_registry::{RegistryError, TypedOperation};
use red_union_system_adapter::parse_os_release;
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
fn monitoring_alerts_and_distro_support_work() {
    let healthy = evaluate_alerts(25.0, 1024, 4096, 20, 100);
    assert!(healthy.is_empty());

    let critical = evaluate_alerts(95.0, 3800, 4096, 90, 100);
    assert_eq!(critical.len(), 3);

    let debian = parse_os_release("ID=debian\nVERSION_ID=\"12\"\nVERSION_CODENAME=bookworm\n");
    assert!(debian.is_supported_linux());
}

#[tokio::test]
async fn firewall_storage_and_optional_docker_operations_execute_cleanly() {
    assert!(matches!(
        TypedOperation::parse_and_validate(
            "firewall.allow_port",
            &json!({"port": 0, "protocol": "tcp"})
        ),
        Err(RegistryError::InvalidParameters(_))
    ));

    let runner = RecordingRunner::default();
    let os = parse_os_release("ID=ubuntu\nVERSION_ID=\"24.04\"\n");

    for (op, params) in [
        (
            "firewall.allow_port",
            json!({"port": 443, "protocol": "tcp"}),
        ),
        ("firewall.deny_port", json!({"port": 23, "protocol": "tcp"})),
        ("storage.inspect", json!({})),
        ("docker.status", json!({})),
    ] {
        let typed = TypedOperation::parse_and_validate(op, &params).expect("valid");
        let res = execute_typed_operation(&runner, Path::new("../../manifests"), &os, &typed)
            .await
            .expect("executes");
        assert!(!res.summary.is_empty());
    }

    let calls = runner.calls.lock().expect("lock");
    assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Ufw));
    assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Df));
    assert!(calls.iter().any(|(b, _)| *b == AllowedBinary::Docker));
}
