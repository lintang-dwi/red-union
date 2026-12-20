//! Agent enrollment, RUAP heartbeat, signed job pull/report, and revocation endpoints.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use red_union_auth::Permission;
use red_union_core::JobState;
use red_union_job_engine::transition_job_state;
use red_union_protocol::{
    DispatchedJob, EnrollmentRequest, EnrollmentResponse, HeartbeatPayload, JobReport,
    SignedRuapMessage, RUAP_PROTOCOL_VERSION,
};
use red_union_security::{
    decode_verifying_key, encode_verifying_key, generate_enrollment_token, hash_token,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::app::AppState;

#[derive(Debug, Serialize)]
pub struct CreateEnrollmentTokenResponse {
    pub enrollment_token: String,
    pub expires_at: String,
}

/// `POST /api/v1/enrollment-tokens` — Admin only, single-use short-lived token.
pub async fn create_enrollment_token(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<CreateEnrollmentTokenResponse>, ApiError> {
    principal.require(Permission::ManageEnrollment)?;

    let (token, digest) = generate_enrollment_token();
    let now = Utc::now();
    let expires_at = (now + Duration::minutes(15)).to_rfc3339();

    sqlx::query(
        "INSERT INTO enrollment_tokens (token_hash, created_by, expires_at, created_at)
         VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(digest)
    .bind(&principal.username)
    .bind(&expires_at)
    .bind(now.to_rfc3339())
    .execute(&state.db)
    .await?;

    red_union_audit::record_event(
        &state.db,
        &principal.username,
        None,
        "agent.create_enrollment_token",
        &serde_json::json!({"expires_at": expires_at}),
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(CreateEnrollmentTokenResponse {
        enrollment_token: token,
        expires_at,
    }))
}

/// `POST /api/v1/agent/enroll` — Rate-limited, single-use token exchange.
pub async fn enroll_agent(
    State(state): State<AppState>,
    Json(req): Json<EnrollmentRequest>,
) -> Result<Json<EnrollmentResponse>, ApiError> {
    if req.protocol_version != RUAP_PROTOCOL_VERSION {
        return Err(ApiError::BadRequest(format!(
            "unsupported RUAP protocol version {}",
            req.protocol_version
        )));
    }

    let now = Utc::now();
    state.auth_limiter.check(&req.hostname, now)?;

    let verifying_key = decode_verifying_key(&req.agent_public_key_b64)
        .map_err(|e| ApiError::BadRequest(format!("invalid agent public key: {e}")))?;
    let _ = verifying_key;

    let token_hash = hash_token(&req.enrollment_token);
    let now_str = now.to_rfc3339();

    let token_row = sqlx::query(
        "SELECT token_hash FROM enrollment_tokens
         WHERE token_hash = ?1 AND used_at IS NULL AND expires_at > ?2
         LIMIT 1",
    )
    .bind(&token_hash)
    .bind(&now_str)
    .fetch_optional(&state.db)
    .await?;

    if token_row.is_none() {
        return Err(ApiError::Unauthorized(
            "Invalid, expired, or already-used enrollment token.".to_string(),
        ));
    }

    let node_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO nodes (id, hostname, role, status, os_name, os_version, agent_version, last_heartbeat_at, created_at)
         VALUES (?1, ?2, 'agent', 'online', ?3, ?4, ?5, ?6, ?6)",
    )
    .bind(node_id.to_string())
    .bind(&req.hostname)
    .bind(&req.os_name)
    .bind(&req.os_version)
    .bind(&req.agent_version)
    .bind(&now_str)
    .execute(&state.db)
    .await?;

    sqlx::query(
        "INSERT INTO agent_credentials (node_id, public_key_b64, created_at)
         VALUES (?1, ?2, ?3)",
    )
    .bind(node_id.to_string())
    .bind(&req.agent_public_key_b64)
    .bind(&now_str)
    .execute(&state.db)
    .await?;

    sqlx::query(
        "UPDATE enrollment_tokens SET used_at = ?1, used_by_node_id = ?2 WHERE token_hash = ?3",
    )
    .bind(&now_str)
    .bind(node_id.to_string())
    .bind(&token_hash)
    .execute(&state.db)
    .await?;

    red_union_audit::record_event(
        &state.db,
        &req.hostname,
        Some(node_id),
        "agent.enroll",
        &serde_json::json!({
            "hostname": req.hostname,
            "os": format!("{} {}", req.os_name, req.os_version),
        }),
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(EnrollmentResponse {
        protocol_version: RUAP_PROTOCOL_VERSION,
        node_id,
        master_public_key_b64: encode_verifying_key(&state.master_signing_key.verifying_key()),
        heartbeat_interval_secs: 15,
    }))
}

/// `POST /api/v1/agent/heartbeat` — Verifies Ed25519 signature and updates node snapshot.
pub async fn agent_heartbeat(
    State(state): State<AppState>,
    Json(signed): Json<SignedRuapMessage<HeartbeatPayload>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let node_id = signed.envelope.payload.node_id;
    let agent_vk = load_active_agent_key(&state, node_id).await?;
    signed
        .verify(&agent_vk, &state.replay_guard, Utc::now())
        .map_err(|e| ApiError::Unauthorized(format!("RUAP verification failed: {e}")))?;

    let now_str = Utc::now().to_rfc3339();
    let hb = &signed.envelope.payload;

    sqlx::query("UPDATE nodes SET status = 'online', last_heartbeat_at = ?1, agent_version = ?2 WHERE id = ?3")
        .bind(&now_str)
        .bind(&hb.agent_version)
        .bind(node_id.to_string())
        .execute(&state.db)
        .await?;

    let services_json = serde_json::to_string(&hb.active_services).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO node_snapshots (node_id, cpu_usage_pct, memory_used_mb, memory_total_mb, disk_used_gb, disk_total_gb, active_services_json, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(node_id) DO UPDATE SET
            cpu_usage_pct = excluded.cpu_usage_pct,
            memory_used_mb = excluded.memory_used_mb,
            memory_total_mb = excluded.memory_total_mb,
            disk_used_gb = excluded.disk_used_gb,
            disk_total_gb = excluded.disk_total_gb,
            active_services_json = excluded.active_services_json,
            recorded_at = excluded.recorded_at",
    )
    .bind(node_id.to_string())
    .bind(f64::from(hb.cpu_usage_pct))
    .bind(hb.memory_used_mb as i64)
    .bind(hb.memory_total_mb as i64)
    .bind(hb.disk_used_gb as i64)
    .bind(hb.disk_total_gb as i64)
    .bind(services_json)
    .bind(&now_str)
    .execute(&state.db)
    .await?;

    Ok(Json(serde_json::json!({"ok": true})))
}

/// `GET /api/v1/agent/jobs/:node_id` — Returns signed queued jobs for an authenticated Agent.
pub async fn pull_agent_jobs(
    State(state): State<AppState>,
    Path(node_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<SignedRuapMessage<DispatchedJob>>>, ApiError> {
    let agent_vk = load_active_agent_key(&state, node_id).await?;

    let ts_raw = headers
        .get("x-ruap-timestamp")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| ApiError::Unauthorized("Missing X-RUAP-Timestamp header.".into()))?;
    let nonce = headers
        .get("x-ruap-nonce")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| ApiError::Unauthorized("Missing X-RUAP-Nonce header.".into()))?;
    let sig_b64 = headers
        .get("x-ruap-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| ApiError::Unauthorized("Missing X-RUAP-Signature header.".into()))?;

    let ts = DateTime::parse_from_rfc3339(ts_raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|_| ApiError::Unauthorized("Invalid X-RUAP-Timestamp.".into()))?;

    state
        .replay_guard
        .check_and_record(nonce, ts, Utc::now())
        .map_err(|e| ApiError::Unauthorized(format!("RUAP replay check failed: {e}")))?;

    let canonical = format!("{node_id}:{ts_raw}:{nonce}");
    red_union_security::verify_payload(&agent_vk, &canonical, sig_b64)
        .map_err(|e| ApiError::Unauthorized(format!("RUAP signature invalid: {e}")))?;

    let rows = sqlx::query(
        "SELECT id, idempotency_key, operation, parameters_json, actor, timeout_secs
         FROM jobs
         WHERE node_id = ?1 AND state = 'queued'
         ORDER BY created_at ASC
         LIMIT 10",
    )
    .bind(node_id.to_string())
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let job_id_str: String = row.try_get("id")?;
        let job_id = Uuid::parse_str(&job_id_str)
            .map_err(|_| ApiError::Internal("corrupt job id".into()))?;
        let operation: String = row.try_get("operation")?;
        let params_str: String = row.try_get("parameters_json")?;
        let mut parameters: serde_json::Value =
            serde_json::from_str(&params_str).unwrap_or(serde_json::Value::Null);
        let timeout_secs: i64 = row.try_get("timeout_secs")?;

        if matches!(
            operation.as_str(),
            "database.user_create" | "database.user_set_password" | "file.upload"
        ) {
            let claimed = state
                .ephemeral_job_params
                .write()
                .await
                .remove(&(job_id, node_id));
            match claimed {
                Some((ephemeral_params, exp)) if exp >= Utc::now() => {
                    parameters = ephemeral_params;
                }
                _ => {
                    let _ = transition_job_state(
                        &state.db,
                        &state.job_bus,
                        job_id,
                        JobState::Failed,
                        None,
                        Some("ephemeral credential expired or unavailable; please resubmit"),
                    )
                    .await;
                    continue;
                }
            }
        }

        let dispatched = DispatchedJob {
            job_id,
            idempotency_key: row.try_get("idempotency_key")?,
            target_node_id: node_id,
            operation,
            parameters,
            actor: row.try_get("actor")?,
            timeout_secs: timeout_secs.max(5) as u64,
            expires_at: Utc::now() + Duration::minutes(10),
        };

        let signed =
            SignedRuapMessage::seal("control-plane", &state.master_signing_key, dispatched)
                .map_err(|e| ApiError::Internal(format!("signing failed: {e}")))?;

        transition_job_state(
            &state.db,
            &state.job_bus,
            job_id,
            JobState::Dispatched,
            None,
            None,
        )
        .await?;

        out.push(signed);
    }

    Ok(Json(out))
}

/// `POST /api/v1/agent/jobs/:job_id/report` — Accepts a signed `JobReport` from an Agent.
pub async fn report_agent_job(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    Json(signed): Json<SignedRuapMessage<JobReport>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let sender_node = Uuid::parse_str(&signed.envelope.sender_id)
        .map_err(|_| ApiError::Unauthorized("invalid agent sender_id".into()))?;
    let agent_vk = load_active_agent_key(&state, sender_node).await?;
    signed
        .verify(&agent_vk, &state.replay_guard, Utc::now())
        .map_err(|e| ApiError::Unauthorized(format!("RUAP report verification failed: {e}")))?;

    let report = &signed.envelope.payload;
    if report.job_id != job_id {
        return Err(ApiError::BadRequest("job_id mismatch".into()));
    }

    let result_json = report
        .result_data
        .as_ref()
        .and_then(|v| serde_json::to_string(v).ok());

    let current_state: Option<String> =
        sqlx::query_scalar("SELECT state FROM jobs WHERE id = ?1 LIMIT 1")
            .bind(job_id.to_string())
            .fetch_optional(&state.db)
            .await?;
    if current_state.as_deref() == Some("dispatched")
        && matches!(report.state, JobState::Succeeded | JobState::WaitingRetry)
    {
        transition_job_state(
            &state.db,
            &state.job_bus,
            job_id,
            JobState::Running,
            None,
            None,
        )
        .await?;
    }

    transition_job_state(
        &state.db,
        &state.job_bus,
        job_id,
        report.state,
        result_json.as_deref(),
        report.error_summary.as_deref(),
    )
    .await?;

    // For Agent-targeted Let's Encrypt issuance, only flip the site's SSL flag
    // after the Worker reports the job succeeded (certbot + vhost reload done).
    if report.state == JobState::Succeeded {
        apply_agent_ssl_success(&state, sender_node, job_id).await;
    }

    Ok(Json(serde_json::json!({"ok": true})))
}

/// Mirrors a successful Agent `website.issue_ssl` job into `websites.ssl_enabled`.
async fn apply_agent_ssl_success(state: &AppState, node_id: Uuid, job_id: Uuid) {
    let row = match sqlx::query("SELECT operation, parameters_json FROM jobs WHERE id = ?1 LIMIT 1")
        .bind(job_id.to_string())
        .fetch_optional(&state.db)
        .await
    {
        Ok(Some(row)) => row,
        _ => return,
    };
    let operation: String = match row.try_get("operation") {
        Ok(op) => op,
        Err(_) => return,
    };
    if operation != "website.issue_ssl" {
        return;
    }
    let params_raw: String = match row.try_get("parameters_json") {
        Ok(raw) => raw,
        Err(_) => return,
    };
    let params: serde_json::Value = match serde_json::from_str(&params_raw) {
        Ok(v) => v,
        Err(_) => return,
    };
    let site_slug = params
        .pointer("/config/site_slug")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let domain = params
        .get("domain")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);

    let result = match (site_slug, domain) {
        (Some(slug), _) => {
            sqlx::query(
                "UPDATE websites SET ssl_enabled = 1
                 WHERE site_slug = ?1 AND node_id = ?2",
            )
            .bind(slug)
            .bind(node_id.to_string())
            .execute(&state.db)
            .await
        }
        (None, Some(domain)) => {
            sqlx::query(
                "UPDATE websites SET ssl_enabled = 1
                 WHERE domain = ?1 AND node_id = ?2",
            )
            .bind(domain)
            .bind(node_id.to_string())
            .execute(&state.db)
            .await
        }
        (None, None) => return,
    };
    if let Err(err) = result {
        tracing::error!(%job_id, error = %err, "failed to mirror agent SSL success");
    }
}

/// `POST /api/v1/nodes/:node_id/revoke` — Admin only, revokes an Agent's credentials.
pub async fn revoke_agent(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(node_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    principal.require(Permission::ManageEnrollment)?;
    let now_str = Utc::now().to_rfc3339();

    let res = sqlx::query(
        "UPDATE agent_credentials SET revoked_at = ?1 WHERE node_id = ?2 AND revoked_at IS NULL",
    )
    .bind(&now_str)
    .bind(node_id.to_string())
    .execute(&state.db)
    .await?;

    if res.rows_affected() == 0 {
        return Err(ApiError::NotFound(
            "Active agent credentials not found for node.".to_string(),
        ));
    }

    sqlx::query("UPDATE nodes SET status = 'offline' WHERE id = ?1")
        .bind(node_id.to_string())
        .execute(&state.db)
        .await?;

    red_union_audit::record_event(
        &state.db,
        &principal.username,
        Some(node_id),
        "agent.revoke",
        &serde_json::json!({"node_id": node_id}),
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(serde_json::json!({"revoked": true})))
}

async fn load_active_agent_key(
    state: &AppState,
    node_id: Uuid,
) -> Result<ed25519_dalek::VerifyingKey, ApiError> {
    let row = sqlx::query(
        "SELECT public_key_b64 FROM agent_credentials
         WHERE node_id = ?1 AND revoked_at IS NULL
         LIMIT 1",
    )
    .bind(node_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::Unauthorized("Unknown or revoked Agent credentials.".to_string()))?;

    let pk_b64: String = row.try_get("public_key_b64")?;
    decode_verifying_key(&pk_b64)
        .map_err(|_| ApiError::Internal("corrupt agent public key".to_string()))
}
