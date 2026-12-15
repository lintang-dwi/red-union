use chrono::Utc;
use red_union_core::{JobState, JobSummary};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::error::JobEngineError;

/// Live event published over SSE whenever a job is created or changes state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobStreamEvent {
    pub job_id: Uuid,
    pub node_id: Uuid,
    pub operation: String,
    pub state: JobState,
    pub error_summary: Option<String>,
    pub timestamp: String,
}

/// Broadcast hub for SSE job subscribers.
#[derive(Debug, Clone)]
pub struct JobEventBus {
    tx: broadcast::Sender<JobStreamEvent>,
}

impl Default for JobEventBus {
    fn default() -> Self {
        Self::new(128)
    }
}

impl JobEventBus {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity.max(16));
        Self { tx }
    }

    pub fn publish(&self, event: JobStreamEvent) {
        let _ = self.tx.send(event);
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<JobStreamEvent> {
        self.tx.subscribe()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EnqueueJobInput<'a> {
    pub node_id: Uuid,
    pub idempotency_key: &'a str,
    pub operation: &'a str,
    pub sanitized_params_json: &'a str,
    pub actor: &'a str,
    pub timeout_secs: i64,
}

/// Inserts a new queued job or returns the existing job if `idempotency_key`
/// was already submitted (preventing duplicate execution on retries).
pub async fn enqueue_idempotent_job(
    pool: &SqlitePool,
    bus: &JobEventBus,
    input: EnqueueJobInput<'_>,
) -> Result<(JobSummary, bool), JobEngineError> {
    if let Some(existing) = sqlx::query(
        "SELECT id, idempotency_key, node_id, operation, state, actor, created_at, completed_at, error_summary
         FROM jobs
         WHERE idempotency_key = ?1
         LIMIT 1",
    )
    .bind(input.idempotency_key)
    .fetch_optional(pool)
    .await?
    {
        return Ok((row_to_summary(&existing)?, false));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let now_str = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO jobs (id, idempotency_key, node_id, operation, parameters_json, state, actor, timeout_secs, retry_count, max_retries, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6, ?7, 0, 1, ?8)",
    )
    .bind(id.to_string())
    .bind(input.idempotency_key)
    .bind(input.node_id.to_string())
    .bind(input.operation)
    .bind(input.sanitized_params_json)
    .bind(input.actor)
    .bind(input.timeout_secs.clamp(5, 1800))
    .bind(&now_str)
    .execute(pool)
    .await?;

    let summary = JobSummary {
        id,
        idempotency_key: input.idempotency_key.to_string(),
        node_id: input.node_id,
        operation: input.operation.to_string(),
        state: JobState::Queued,
        actor: input.actor.to_string(),
        created_at: now,
        completed_at: None,
        error_summary: None,
    };

    bus.publish(JobStreamEvent {
        job_id: id,
        node_id: input.node_id,
        operation: input.operation.to_string(),
        state: JobState::Queued,
        error_summary: None,
        timestamp: now_str,
    });

    Ok((summary, true))
}

/// Transitions a job to `next_state` after verifying `JobState::can_transition_to`.
pub async fn transition_job_state(
    pool: &SqlitePool,
    bus: &JobEventBus,
    job_id: Uuid,
    next_state: JobState,
    result_json: Option<&str>,
    error_summary: Option<&str>,
) -> Result<(), JobEngineError> {
    let row = sqlx::query("SELECT node_id, operation, state FROM jobs WHERE id = ?1 LIMIT 1")
        .bind(job_id.to_string())
        .fetch_optional(pool)
        .await?
        .ok_or(JobEngineError::JobNotFound(job_id))?;

    let node_id_str: String = row.try_get("node_id")?;
    let operation: String = row.try_get("operation")?;
    let current_str: String = row.try_get("state")?;
    let current = parse_job_state(&current_str)?;

    if !current.can_transition_to(next_state) {
        return Err(JobEngineError::InvalidTransition {
            from: current,
            to: next_state,
        });
    }

    let now_str = Utc::now().to_rfc3339();
    let state_str = job_state_str(next_state);
    let completed = if next_state.is_terminal() {
        Some(now_str.as_str())
    } else {
        None
    };
    let dispatched = if next_state == JobState::Dispatched {
        Some(now_str.as_str())
    } else {
        None
    };
    let started = if next_state == JobState::Running {
        Some(now_str.as_str())
    } else {
        None
    };

    sqlx::query(
        "UPDATE jobs
         SET state = ?1,
             dispatched_at = COALESCE(?2, dispatched_at),
             started_at = COALESCE(?3, started_at),
             completed_at = COALESCE(?4, completed_at),
             result_json = COALESCE(?5, result_json),
             error_summary = COALESCE(?6, error_summary)
         WHERE id = ?7",
    )
    .bind(state_str)
    .bind(dispatched)
    .bind(started)
    .bind(completed)
    .bind(result_json)
    .bind(error_summary)
    .bind(job_id.to_string())
    .execute(pool)
    .await?;

    let node_id = Uuid::parse_str(&node_id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    bus.publish(JobStreamEvent {
        job_id,
        node_id,
        operation,
        state: next_state,
        error_summary: error_summary.map(str::to_string),
        timestamp: now_str,
    });

    Ok(())
}

fn job_state_str(state: JobState) -> &'static str {
    match state {
        JobState::Queued => "queued",
        JobState::Dispatched => "dispatched",
        JobState::Running => "running",
        JobState::Succeeded => "succeeded",
        JobState::Failed => "failed",
        JobState::WaitingRetry => "waiting_retry",
        JobState::Cancelled => "cancelled",
    }
}

fn parse_job_state(s: &str) -> Result<JobState, sqlx::Error> {
    match s {
        "queued" => Ok(JobState::Queued),
        "dispatched" => Ok(JobState::Dispatched),
        "running" => Ok(JobState::Running),
        "succeeded" => Ok(JobState::Succeeded),
        "failed" => Ok(JobState::Failed),
        "waiting_retry" => Ok(JobState::WaitingRetry),
        "cancelled" => Ok(JobState::Cancelled),
        other => Err(sqlx::Error::Decode(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("unknown job state: {other}"),
        )))),
    }
}

fn row_to_summary(row: &sqlx::sqlite::SqliteRow) -> Result<JobSummary, JobEngineError> {
    let id_str: String = row.try_get("id")?;
    let node_id_str: String = row.try_get("node_id")?;
    let state_str: String = row.try_get("state")?;
    let created_str: String = row.try_get("created_at")?;
    let completed_str: Option<String> = row.try_get("completed_at")?;

    let id = Uuid::parse_str(&id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let node_id = Uuid::parse_str(&node_id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let state = parse_job_state(&state_str)?;
    let created_at = chrono::DateTime::parse_from_rfc3339(&created_str)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let completed_at = completed_str
        .as_deref()
        .map(|s| {
            chrono::DateTime::parse_from_rfc3339(s)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))
        })
        .transpose()?;

    Ok(JobSummary {
        id,
        idempotency_key: row.try_get("idempotency_key")?,
        node_id,
        operation: row.try_get("operation")?,
        state,
        actor: row.try_get("actor")?,
        created_at,
        completed_at,
        error_summary: row.try_get("error_summary")?,
    })
}
