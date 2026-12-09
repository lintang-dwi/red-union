//! Master local-node integration boundary.
//!
//! The Master VPS is also a hosting node, but it NEVER runs `apps/agent`.
//! Instead, this module executes Master-targeted `TypedOperation`s directly
//! via `red_union_job_engine::execute_typed_operation` and the restricted executor.

use std::path::Path;
use std::sync::Arc;

use red_union_core::JobState;
use red_union_job_engine::{execute_typed_operation, transition_job_state, JobEventBus};
use red_union_operation_executor::CommandRunner;
use red_union_operation_registry::TypedOperation;
use red_union_system_adapter::OsReleaseInfo;
use sqlx::SqlitePool;
use uuid::Uuid;

/// Marker describing Master-local execution capability.
#[derive(Debug, Clone, Copy)]
pub struct LocalNodeAdapter;

impl LocalNodeAdapter {
    /// Identifies the execution mode for diagnostics and audit metadata.
    #[must_use]
    pub const fn mode_label() -> &'static str {
        "master_local_executor"
    }

    /// Executes a validated `TypedOperation` locally on the Master node and
    /// updates its job state in SQLite + SSE bus.
    pub async fn execute_local_job(
        pool: &SqlitePool,
        bus: &JobEventBus,
        runner: &Arc<dyn CommandRunner>,
        manifests_dir: &Path,
        os_info: &OsReleaseInfo,
        job_id: Uuid,
        op: &TypedOperation,
    ) {
        if let Err(err) =
            transition_job_state(pool, bus, job_id, JobState::Dispatched, None, None).await
        {
            tracing::error!(%job_id, error = %err, "failed to transition local job to dispatched");
            return;
        }
        if let Err(err) =
            transition_job_state(pool, bus, job_id, JobState::Running, None, None).await
        {
            tracing::error!(%job_id, error = %err, "failed to transition local job to running");
            return;
        }

        match execute_typed_operation(runner.as_ref(), manifests_dir, os_info, op).await {
            Ok(res) => {
                let result_json = serde_json::to_string(&res).ok();
                let _ = transition_job_state(
                    pool,
                    bus,
                    job_id,
                    JobState::Succeeded,
                    result_json.as_deref(),
                    None,
                )
                .await;
            }
            Err(err) => {
                let _ = transition_job_state(
                    pool,
                    bus,
                    job_id,
                    JobState::Failed,
                    None,
                    Some(&err.to_string()),
                )
                .await;
            }
        }
    }
}
