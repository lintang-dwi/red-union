//! Shared synchronous typed-operation runner for Master-local file and site operations.
//!
//! Jobs targeting the Master execute inline through the same restricted
//! `execute_typed_operation` path used by the local node adapter, while jobs
//! targeting remote Agents are queued for pull-based execution.

use red_union_audit::{record_event, sanitize_json};
use red_union_core::{JobState, NodeRole};
use red_union_job_engine::{
    enqueue_idempotent_job, execute_typed_operation, transition_job_state, EnqueueJobInput,
    JobEngineError,
};
use red_union_operation_registry::TypedOperation;
use serde::Serialize;
use uuid::Uuid;

use crate::api::error::ApiError;
use crate::api::nodes::NodeTarget;
use crate::app::AppState;

/// Uniform response for synchronous (Master) and queued (Agent) mutations.
#[derive(Debug, Serialize)]
pub struct OperationResponse {
    pub node_id: Uuid,
    pub execution_target: &'static str,
    pub job_id: Uuid,
    pub queued: bool,
    pub summary: String,
    pub output: Option<String>,
}

/// Validates, enqueues, audits, and (for the Master node) executes a typed
/// operation inline with full job-state transitions.
pub async fn run_typed_operation_sync(
    state: &AppState,
    target: &NodeTarget,
    actor: &str,
    op: TypedOperation,
    timeout_secs: i64,
) -> Result<OperationResponse, ApiError> {
    op.validate()?;
    let op_name = op.operation_name();
    let raw = op
        .params_value()
        .map_err(|e| ApiError::Internal(format!("serialize operation params: {e}")))?;
    let sanitized = sanitize_json(&raw);
    let sanitized_str = serde_json::to_string(&sanitized)
        .map_err(|e| ApiError::Internal(format!("encode operation params: {e}")))?;

    let idempotency_key = Uuid::new_v4().to_string();
    let (job, _created) = enqueue_idempotent_job(
        &state.db,
        &state.job_bus,
        EnqueueJobInput {
            node_id: target.id,
            idempotency_key: &idempotency_key,
            operation: op_name,
            sanitized_params_json: &sanitized_str,
            actor,
            timeout_secs,
        },
    )
    .await?;

    if target.role == NodeRole::Agent {
        record_event(
            &state.db,
            actor,
            Some(target.id),
            op_name,
            &sanitized,
            "queued",
            None,
        )
        .await?;

        return Ok(OperationResponse {
            node_id: target.id,
            execution_target: target.execution_target(),
            job_id: job.id,
            queued: true,
            summary: format!(
                "Queued '{op_name}' for remote Worker '{}' (job {}).",
                target.hostname, job.id
            ),
            output: None,
        });
    }

    transition_job_state(
        &state.db,
        &state.job_bus,
        job.id,
        JobState::Dispatched,
        None,
        None,
    )
    .await?;
    transition_job_state(
        &state.db,
        &state.job_bus,
        job.id,
        JobState::Running,
        None,
        None,
    )
    .await?;

    match execute_typed_operation(
        state.runner.as_ref(),
        &state.manifests_dir,
        &state.os_info,
        &op,
    )
    .await
    {
        Ok(result) => {
            let result_json = serde_json::to_string(&result).ok();
            transition_job_state(
                &state.db,
                &state.job_bus,
                job.id,
                JobState::Succeeded,
                result_json.as_deref(),
                None,
            )
            .await?;

            record_event(
                &state.db,
                actor,
                Some(target.id),
                op_name,
                &sanitized,
                "succeeded",
                None,
            )
            .await?;

            let output = result.output.map(|out| {
                let combined = format!("{}{}", out.stdout, out.stderr);
                combined.trim().to_string()
            });
            let output = output.filter(|s| !s.is_empty());

            Ok(OperationResponse {
                node_id: target.id,
                execution_target: target.execution_target(),
                job_id: job.id,
                queued: false,
                summary: result.summary,
                output,
            })
        }
        Err(err) => {
            let message = err.to_string();
            transition_job_state(
                &state.db,
                &state.job_bus,
                job.id,
                JobState::Failed,
                None,
                Some(&message),
            )
            .await?;

            record_event(
                &state.db,
                actor,
                Some(target.id),
                op_name,
                &sanitized,
                "failed",
                Some(&message),
            )
            .await?;

            Err(map_sync_operation_error(err))
        }
    }
}

/// Maps job-engine failures from synchronous operations to safe API errors
/// without leaking internal command output as a 500.
fn map_sync_operation_error(err: JobEngineError) -> ApiError {
    match err {
        JobEngineError::Registry(r) => ApiError::BadRequest(r.to_string()),
        JobEngineError::File(f) => ApiError::from(f),
        JobEngineError::Provisioning(p) => ApiError::BadRequest(p.to_string()),
        JobEngineError::WebServer(w) => ApiError::BadRequest(w.to_string()),
        other => ApiError::from(other),
    }
}
