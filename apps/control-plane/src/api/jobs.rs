//! Operational job listing, creation/dispatch, and SSE live-stream endpoints.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures::stream::Stream;
use red_union_audit::sanitize_json;
use red_union_auth::Permission;
use red_union_core::{JobSummary, NodeRole};
use red_union_job_engine::{enqueue_idempotent_job, EnqueueJobInput};
use red_union_operation_registry::TypedOperation;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::app::AppState;
use crate::jobs::ExecutionTarget;
use crate::local_node::LocalNodeAdapter;

#[derive(Debug, Deserialize)]
pub struct JobsQuery {
    pub limit: Option<i64>,
}

/// Response envelope for `GET /api/v1/jobs`.
#[derive(Debug, Serialize)]
pub struct JobsListResponse {
    pub jobs: Vec<JobSummary>,
}

/// Request body for `POST /api/v1/jobs`.
#[derive(Debug, Deserialize)]
pub struct CreateJobRequest {
    pub node_id: Uuid,
    pub idempotency_key: Option<String>,
    pub operation: String,
    pub parameters: serde_json::Value,
    pub timeout_secs: Option<i64>,
}

/// Response envelope for `POST /api/v1/jobs`.
#[derive(Debug, Serialize)]
pub struct CreateJobResponse {
    pub job: JobSummary,
    pub created: bool,
    pub execution_target: &'static str,
}

/// `GET /api/v1/jobs` — Lists recent jobs across the fleet.
pub async fn list_jobs(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<JobsQuery>,
) -> Result<Json<JobsListResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let limit = query.limit.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(ApiError::BadRequest(
            "Query parameter 'limit' must be between 1 and 200.".to_string(),
        ));
    }
    let jobs = red_union_database::list_jobs(&state.db, limit).await?;
    Ok(Json(JobsListResponse { jobs }))
}

/// `POST /api/v1/jobs` — Validates operation against closed registry, enforces RBAC,
/// records audit event, and routes to Master `local_node` or remote Agent queue.
pub async fn create_job(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<CreateJobRequest>,
) -> Result<Json<CreateJobResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;

    let typed_op = TypedOperation::parse_and_validate(&req.operation, &req.parameters)?;

    let node_row = sqlx::query("SELECT role FROM nodes WHERE id = ?1 LIMIT 1")
        .bind(req.node_id.to_string())
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::NotFound("Target node not found.".to_string()))?;

    let role_str: String = node_row.try_get("role")?;
    let node_role = match role_str.as_str() {
        "master" => NodeRole::Master,
        "agent" => NodeRole::Agent,
        _ => return Err(ApiError::Internal("corrupt node role".into())),
    };

    let target = ExecutionTarget::for_node_role(node_role);
    let idempotency_key = req
        .idempotency_key
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let sanitized_params = sanitize_json(&req.parameters);
    let sanitized_str = serde_json::to_string(&sanitized_params)
        .map_err(|e| ApiError::Internal(format!("json encode failed: {e}")))?;

    let (job, created) = enqueue_idempotent_job(
        &state.db,
        &state.job_bus,
        EnqueueJobInput {
            node_id: req.node_id,
            idempotency_key: &idempotency_key,
            operation: typed_op.operation_name(),
            sanitized_params_json: &sanitized_str,
            actor: &principal.username,
            timeout_secs: req.timeout_secs.unwrap_or(300),
        },
    )
    .await?;

    red_union_audit::record_event(
        &state.db,
        &principal.username,
        Some(req.node_id),
        typed_op.operation_name(),
        &sanitized_params,
        if created { "queued" } else { "deduplicated" },
        None,
    )
    .await?;

    if created && target == ExecutionTarget::RemoteAgent && req.parameters != sanitized_params {
        let mut map = state.ephemeral_job_params.write().await;
        map.insert(
            (job.id, req.node_id),
            (
                req.parameters.clone(),
                chrono::Utc::now() + chrono::Duration::minutes(10),
            ),
        );
    }

    if created {
        match &typed_op {
            TypedOperation::DatabaseCreate {
                engine,
                database_name,
            } => {
                let engine_str = serde_json::to_value(engine)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_else(|| "mysql".to_string());
                let _ = sqlx::query(
                    "INSERT INTO managed_databases (id, node_id, engine, database_name, username, host, created_at)
                     VALUES (?1, ?2, ?3, ?4, '-', 'localhost', ?5)
                     ON CONFLICT(node_id, engine, database_name) DO NOTHING",
                )
                .bind(Uuid::new_v4().to_string())
                .bind(req.node_id.to_string())
                .bind(&engine_str)
                .bind(database_name)
                .bind(chrono::Utc::now().to_rfc3339())
                .execute(&state.db)
                .await;
            }
            TypedOperation::DatabaseUserCreate {
                engine,
                username,
                host,
                database_name: Some(db_name),
                ..
            } => {
                let engine_str = serde_json::to_value(engine)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_else(|| "mysql".to_string());
                let _ = sqlx::query(
                    "UPDATE managed_databases SET username = ?1, host = ?2
                     WHERE node_id = ?3 AND engine = ?4 AND database_name = ?5",
                )
                .bind(username)
                .bind(host)
                .bind(req.node_id.to_string())
                .bind(&engine_str)
                .bind(db_name)
                .execute(&state.db)
                .await;
            }
            TypedOperation::DatabaseDrop {
                engine,
                database_name,
            } => {
                let engine_str = serde_json::to_value(engine)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_else(|| "mysql".to_string());
                let _ = sqlx::query(
                    "DELETE FROM managed_databases
                     WHERE node_id = ?1 AND engine = ?2 AND database_name = ?3",
                )
                .bind(req.node_id.to_string())
                .bind(&engine_str)
                .bind(database_name)
                .execute(&state.db)
                .await;
            }
            _ => {}
        }
    }

    if created && target == ExecutionTarget::MasterLocal {
        let db = state.db.clone();
        let bus = state.job_bus.clone();
        let runner = state.runner.clone();
        let manifests_dir = state.manifests_dir.clone();
        let os_info = state.os_info.clone();
        let job_id = job.id;

        tokio::spawn(async move {
            LocalNodeAdapter::execute_local_job(
                &db,
                &bus,
                &runner,
                &manifests_dir,
                &os_info,
                job_id,
                &typed_op,
            )
            .await;
        });
    }

    let target_label = match target {
        ExecutionTarget::MasterLocal => "master_local",
        ExecutionTarget::RemoteAgent => "remote_agent",
    };

    Ok(Json(CreateJobResponse {
        job,
        created,
        execution_target: target_label,
    }))
}

/// `GET /api/v1/jobs/stream` — Server-Sent Events stream for real-time job updates.
pub async fn stream_jobs(
    State(state): State<AppState>,
    AuthUser(_principal): AuthUser,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.job_bus.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(event) => {
            let data = serde_json::to_string(&event).unwrap_or_else(|_| "{}".to_string());
            Some(Ok(Event::default().event("job_update").data(data)))
        }
        Err(_) => None,
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}
