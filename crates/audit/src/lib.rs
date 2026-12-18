//! Append-only audit logging with automatic secret redaction for Red Union.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::{Row, SqlitePool};
use thiserror::Error;
use uuid::Uuid;

/// Genesis hash for the first row in the tamper-evident audit chain.
pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Keys whose values must always be redacted before writing audit records.
const SECRET_KEYS: &[&str] = &[
    "password",
    "secret",
    "token",
    "private_key",
    "enrollment_token",
    "api_key",
    "passphrase",
];

/// Errors returned by the audit subsystem.
#[derive(Debug, Error)]
pub enum AuditError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Immutable audit event persisted to `audit_events`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: Uuid,
    pub actor: String,
    pub node_id: Option<Uuid>,
    pub operation: String,
    pub sanitized_params: Value,
    pub outcome: String,
    pub details: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Recursively redacts any JSON fields whose keys indicate secret material.
#[must_use]
pub fn sanitize_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut clean = Map::with_capacity(map.len());
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if SECRET_KEYS.iter().any(|sk| lower.contains(sk)) {
                    clean.insert(k.clone(), Value::String("[REDACTED]".to_string()));
                } else {
                    clean.insert(k.clone(), sanitize_json(v));
                }
            }
            Value::Object(clean)
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_json).collect()),
        other => other.clone(),
    }
}

/// Appends an immutable audit record to SQLite.
pub async fn record_event(
    pool: &SqlitePool,
    actor: &str,
    node_id: Option<Uuid>,
    operation: &str,
    raw_params: &Value,
    outcome: &str,
    details: Option<&str>,
) -> Result<AuditEvent, AuditError> {
    let id = Uuid::new_v4();
    let created_at = Utc::now();
    let sanitized = sanitize_json(raw_params);
    let sanitized_str = serde_json::to_string(&sanitized)?;

    let mut attempt = 0u32;
    loop {
        match try_record_event_tx(
            pool,
            id,
            created_at,
            actor,
            node_id,
            operation,
            &sanitized_str,
            outcome,
            details,
        )
        .await
        {
            Ok(()) => break,
            Err(err) if is_sqlite_busy(&err) && attempt < 5 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(15 * u64::from(attempt)));
            }
            Err(err) => return Err(err),
        }
    }

    Ok(AuditEvent {
        id,
        actor: actor.to_string(),
        node_id,
        operation: operation.to_string(),
        sanitized_params: sanitized,
        outcome: outcome.to_string(),
        details: details.map(str::to_string),
        created_at,
    })
}

fn is_sqlite_busy(err: &AuditError) -> bool {
    let msg = err.to_string();
    msg.contains("database is locked") || msg.contains("SQLITE_BUSY")
}

#[allow(clippy::too_many_arguments)]
async fn try_record_event_tx(
    pool: &SqlitePool,
    id: Uuid,
    created_at: DateTime<Utc>,
    actor: &str,
    node_id: Option<Uuid>,
    operation: &str,
    sanitized_str: &str,
    outcome: &str,
    details: Option<&str>,
) -> Result<(), AuditError> {
    let mut tx = pool.begin().await?;
    let prev: Option<(String,)> =
        sqlx::query_as("SELECT row_hash FROM audit_events ORDER BY rowid DESC LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?;
    let prev_hash = prev
        .map(|(h,)| h)
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| GENESIS_HASH.to_string());

    let created_str = created_at.to_rfc3339();
    let row_hash = compute_audit_hash(
        &prev_hash,
        &created_str,
        actor,
        node_id.map(|u| u.to_string()).as_deref(),
        operation,
        sanitized_str,
        outcome,
    );

    sqlx::query(
        "INSERT INTO audit_events (id, actor, node_id, operation, sanitized_params_json, outcome, details, created_at, prev_hash, row_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )
    .bind(id.to_string())
    .bind(actor)
    .bind(node_id.map(|u| u.to_string()))
    .bind(operation)
    .bind(sanitized_str)
    .bind(outcome)
    .bind(details)
    .bind(&created_str)
    .bind(&prev_hash)
    .bind(&row_hash)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Lists recent audit events newest first.
pub async fn list_events(pool: &SqlitePool, limit: i64) -> Result<Vec<AuditEvent>, AuditError> {
    let rows = sqlx::query(
        "SELECT id, actor, node_id, operation, sanitized_params_json, outcome, details, created_at
         FROM audit_events
         ORDER BY created_at DESC
         LIMIT ?1",
    )
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await?;

    let mut events = Vec::with_capacity(rows.len());
    for row in rows {
        let id_str: String = row.try_get("id")?;
        let node_str: Option<String> = row.try_get("node_id")?;
        let params_str: String = row.try_get("sanitized_params_json")?;
        let created_str: String = row.try_get("created_at")?;

        let id = Uuid::parse_str(&id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let node_id = node_str
            .as_deref()
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let sanitized_params: Value = serde_json::from_str(&params_str)?;
        let created_at = DateTime::parse_from_rfc3339(&created_str)
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;

        events.push(AuditEvent {
            id,
            actor: row.try_get("actor")?,
            node_id,
            operation: row.try_get("operation")?,
            sanitized_params,
            outcome: row.try_get("outcome")?,
            details: row.try_get("details")?,
            created_at,
        });
    }

    Ok(events)
}

fn compute_audit_hash(
    prev_hash: &str,
    created_at: &str,
    actor: &str,
    node_id: Option<&str>,
    operation: &str,
    sanitized_params: &str,
    outcome: &str,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(b"|");
    hasher.update(created_at.as_bytes());
    hasher.update(b"|");
    hasher.update(actor.as_bytes());
    hasher.update(b"|");
    hasher.update(node_id.unwrap_or("").as_bytes());
    hasher.update(b"|");
    hasher.update(operation.as_bytes());
    hasher.update(b"|");
    hasher.update(sanitized_params.as_bytes());
    hasher.update(b"|");
    hasher.update(outcome.as_bytes());
    hasher.finalize().to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::sanitize_json;
    use serde_json::json;

    #[test]
    fn sanitize_json_redacts_secrets_recursively() {
        let input = json!({
            "username": "app_user",
            "db_password": "super-secret-value",
            "nested": {
                "enrollment_token": "ru_enr_123",
                "port": 3306
            }
        });
        let clean = sanitize_json(&input);
        assert_eq!(clean["username"], "app_user");
        assert_eq!(clean["db_password"], "[REDACTED]");
        assert_eq!(clean["nested"]["enrollment_token"], "[REDACTED]");
        assert_eq!(clean["nested"]["port"], 3306);
    }
}
