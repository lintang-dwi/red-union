//! Append-only audit logging with automatic secret redaction for Red Union.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::{Row, SqlitePool};
use thiserror::Error;
use uuid::Uuid;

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

    sqlx::query(
        "INSERT INTO audit_events (id, actor, node_id, operation, sanitized_params_json, outcome, details, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(id.to_string())
    .bind(actor)
    .bind(node_id.map(|u| u.to_string()))
    .bind(operation)
    .bind(&sanitized_str)
    .bind(outcome)
    .bind(details)
    .bind(created_at.to_rfc3339())
    .execute(pool)
    .await?;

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
