//! Local SQLite job journal and verified RUAP job runner for `apps/agent`.
//!
//! Ensures idempotent execution and crash recovery across disconnects: if a
//! job with the same `idempotency_key` was already recorded as completed locally,
//! the Agent returns the cached `JobReport` instead of re-executing.

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use chrono::Utc;
use ed25519_dalek::VerifyingKey;
use red_union_core::JobState;
use red_union_job_engine::execute_typed_operation;
use red_union_operation_executor::CommandRunner;
use red_union_operation_registry::TypedOperation;
use red_union_protocol::{DispatchedJob, JobReport, SignedRuapMessage};
use red_union_security::ReplayGuard;
use red_union_system_adapter::OsReleaseInfo;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use thiserror::Error;
use uuid::Uuid;

/// Errors raised by the Agent local journal or job verification.
#[derive(Debug, Error)]
pub enum AgentRunnerError {
    #[error("sqlite journal error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("RUAP protocol verification failed: {0}")]
    Protocol(#[from] red_union_protocol::ProtocolError),

    #[error("dispatched job has expired")]
    JobExpired,

    #[error("dispatched job targets wrong node {0}")]
    WrongTargetNode(Uuid),
}

/// Small local SQLite journal stored on each Agent VPS for crash recovery & idempotency.
#[derive(Debug, Clone)]
pub struct AgentJournal {
    pool: SqlitePool,
}

impl AgentJournal {
    /// Opens or creates the local Agent SQLite journal in WAL mode.
    pub async fn connect(db_url: &str) -> Result<Self, AgentRunnerError> {
        let opts = SqliteConnectOptions::from_str(db_url)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_millis(5000));

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS agent_job_journal (
                job_id TEXT PRIMARY KEY NOT NULL,
                idempotency_key TEXT NOT NULL UNIQUE,
                operation TEXT NOT NULL,
                state TEXT NOT NULL,
                report_json TEXT,
                updated_at TEXT NOT NULL
            );",
        )
        .execute(&pool)
        .await?;

        Ok(Self { pool })
    }

    /// Looks up a previously completed/recorded report by `idempotency_key`.
    pub async fn find_report(
        &self,
        idempotency_key: &str,
    ) -> Result<Option<JobReport>, AgentRunnerError> {
        let row = sqlx::query(
            "SELECT report_json FROM agent_job_journal WHERE idempotency_key = ?1 LIMIT 1",
        )
        .bind(idempotency_key)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = row {
            let report_json: Option<String> = row.try_get("report_json")?;
            if let Some(raw) = report_json {
                if let Ok(parsed) = serde_json::from_str::<JobReport>(&raw) {
                    return Ok(Some(parsed));
                }
            }
        }
        Ok(None)
    }

    /// Records a job execution report in the local journal.
    pub async fn save_report(
        &self,
        report: &JobReport,
        operation: &str,
    ) -> Result<(), AgentRunnerError> {
        let report_json = serde_json::to_string(report).unwrap_or_default();
        let state_str = match report.state {
            JobState::Succeeded => "succeeded",
            JobState::Failed => "failed",
            JobState::Running => "running",
            _ => "other",
        };
        sqlx::query(
            "INSERT INTO agent_job_journal (job_id, idempotency_key, operation, state, report_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(idempotency_key) DO UPDATE SET
                state = excluded.state,
                report_json = excluded.report_json,
                updated_at = excluded.updated_at",
        )
        .bind(report.job_id.to_string())
        .bind(&report.idempotency_key)
        .bind(operation)
        .bind(state_str)
        .bind(&report_json)
        .bind(report.reported_at.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn close(self) {
        self.pool.close().await;
    }
}

/// Shared verification and execution context for `verify_and_execute_signed_job`.
pub struct AgentExecutionContext<'a> {
    pub agent_node_id: Uuid,
    pub master_verifying_key: &'a VerifyingKey,
    pub replay_guard: &'a ReplayGuard,
    pub journal: &'a AgentJournal,
    pub runner: &'a dyn CommandRunner,
    pub manifests_dir: &'a Path,
    pub os_info: &'a OsReleaseInfo,
}

/// Verifies a signed RUAP `DispatchedJob`, checks local journal idempotency,
/// validates against the closed `TypedOperation` registry, and executes it.
pub async fn verify_and_execute_signed_job(
    ctx: &AgentExecutionContext<'_>,
    signed_msg: &SignedRuapMessage<DispatchedJob>,
) -> Result<JobReport, AgentRunnerError> {
    let now = Utc::now();
    signed_msg.verify(ctx.master_verifying_key, ctx.replay_guard, now)?;

    let job = &signed_msg.envelope.payload;
    if job.target_node_id != ctx.agent_node_id {
        return Err(AgentRunnerError::WrongTargetNode(job.target_node_id));
    }
    if job.expires_at < now {
        return Err(AgentRunnerError::JobExpired);
    }

    // Reconcile / deduplicate: if already executed, return cached report without re-running.
    if let Some(existing) = ctx.journal.find_report(&job.idempotency_key).await? {
        return Ok(existing);
    }

    let report = match TypedOperation::parse_and_validate(&job.operation, &job.parameters) {
        Ok(typed_op) => {
            match execute_typed_operation(ctx.runner, ctx.manifests_dir, ctx.os_info, &typed_op)
                .await
            {
                Ok(res) => JobReport {
                    job_id: job.job_id,
                    idempotency_key: job.idempotency_key.clone(),
                    state: JobState::Succeeded,
                    output_summary: Some(res.summary),
                    result_data: res
                        .data
                        .or_else(|| res.output.and_then(|o| serde_json::to_value(o).ok())),
                    error_summary: None,
                    reported_at: Utc::now(),
                },
                Err(err) => JobReport {
                    job_id: job.job_id,
                    idempotency_key: job.idempotency_key.clone(),
                    state: JobState::Failed,
                    output_summary: None,
                    result_data: None,
                    error_summary: Some(err.to_string()),
                    reported_at: Utc::now(),
                },
            }
        }
        Err(err) => JobReport {
            job_id: job.job_id,
            idempotency_key: job.idempotency_key.clone(),
            state: JobState::Failed,
            output_summary: None,
            result_data: None,
            error_summary: Some(format!("rejected by closed operation registry: {err}")),
            reported_at: Utc::now(),
        },
    };

    ctx.journal.save_report(&report, &job.operation).await?;
    Ok(report)
}
