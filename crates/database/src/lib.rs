//! SQLite persistence layer for the Red Union Control Plane.
//!
//! Enforces WAL mode, foreign keys, and an explicit `busy_timeout` on every
//! connection so short metadata transactions remain safe under concurrent reads.

use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, Utc};
use red_union_core::{
    JobState, JobSummary, NodeCapabilities, NodeRole, NodeStatus, NodeSummary, ServiceRole,
};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use thiserror::Error;
use uuid::Uuid;

/// Errors returned by the SQLite database layer.
#[derive(Debug, Error)]
pub enum DatabaseError {
    #[error("invalid sqlite connection url: {0}")]
    InvalidUrl(String),

    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("migration failed: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("corrupt enum or timestamp in database: {0}")]
    CorruptRecord(String),
}

/// Opens a SQLite connection pool configured with WAL mode, `foreign_keys = ON`,
/// and a 5000ms `busy_timeout`, then runs embedded forward migrations.
pub async fn connect_and_migrate(database_url: &str) -> Result<SqlitePool, DatabaseError> {
    let options = SqliteConnectOptions::from_str(database_url)
        .map_err(|err| DatabaseError::InvalidUrl(err.to_string()))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_millis(5000));

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(options)
        .await?;

    sqlx::migrate!("../../migrations/sqlite").run(&pool).await?;

    tracing::info!("sqlite pool initialized with WAL mode and migrations applied");
    Ok(pool)
}

/// Ensures the Master hosting node is registered in `nodes` without enrolling a separate Agent daemon.
pub async fn ensure_master_node(
    pool: &SqlitePool,
    hostname: &str,
    os_name: &str,
    os_version: &str,
) -> Result<NodeSummary, DatabaseError> {
    let existing = sqlx::query(
        "SELECT id, hostname, role, status, os_name, os_version, agent_version, last_heartbeat_at, created_at
         FROM nodes
         WHERE role = 'master'
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    if let Some(row) = existing {
        return row_to_node_summary(&row);
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let now_str = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO nodes (id, hostname, role, status, os_name, os_version, agent_version, last_heartbeat_at, created_at)
         VALUES (?1, ?2, 'master', 'online', ?3, ?4, NULL, ?5, ?5)",
    )
    .bind(id.to_string())
    .bind(hostname)
    .bind(os_name)
    .bind(os_version)
    .bind(&now_str)
    .execute(pool)
    .await?;

    Ok(NodeSummary {
        id,
        hostname: hostname.to_string(),
        role: NodeRole::Master,
        status: NodeStatus::Online,
        os_name: os_name.to_string(),
        os_version: os_version.to_string(),
        agent_version: None,
        last_heartbeat_at: Some(now),
        created_at: now,
    })
}

/// Lists all registered nodes (Master + enrolled Agents).
pub async fn list_nodes(pool: &SqlitePool) -> Result<Vec<NodeSummary>, DatabaseError> {
    let rows = sqlx::query(
        "SELECT id, hostname, role, status, os_name, os_version, agent_version, last_heartbeat_at, created_at
         FROM nodes
         ORDER BY CASE role WHEN 'master' THEN 0 ELSE 1 END, hostname ASC",
    )
    .fetch_all(pool)
    .await?;

    rows.iter().map(row_to_node_summary).collect()
}

/// Fetches declared service capabilities for a node, returning defaults if none are stored yet.
pub async fn get_node_capabilities(
    pool: &SqlitePool,
    node_id: Uuid,
) -> Result<NodeCapabilities, DatabaseError> {
    let row = sqlx::query(
        "SELECT roles_json, php_versions_json, web_servers_json, databases_json
         FROM node_capabilities
         WHERE node_id = ?1",
    )
    .bind(node_id.to_string())
    .fetch_optional(pool)
    .await?;

    if let Some(row) = row {
        let roles: Vec<ServiceRole> = serde_json::from_str(row.try_get::<&str, _>("roles_json")?)
            .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;
        let php_versions: Vec<String> =
            serde_json::from_str(row.try_get::<&str, _>("php_versions_json")?)
                .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;
        let web_servers: Vec<String> =
            serde_json::from_str(row.try_get::<&str, _>("web_servers_json")?)
                .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;
        let databases: Vec<String> =
            serde_json::from_str(row.try_get::<&str, _>("databases_json")?)
                .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;
        Ok(NodeCapabilities {
            roles,
            php_versions,
            web_servers,
            databases,
        })
    } else {
        Ok(NodeCapabilities {
            roles: vec![ServiceRole::Web, ServiceRole::Database],
            php_versions: vec![],
            web_servers: vec!["nginx".to_string()],
            databases: vec!["mariadb".to_string()],
        })
    }
}

/// Persists service capabilities for a node.
pub async fn upsert_node_capabilities(
    pool: &SqlitePool,
    node_id: Uuid,
    caps: &NodeCapabilities,
) -> Result<(), DatabaseError> {
    let now = Utc::now().to_rfc3339();
    let roles_json = serde_json::to_string(&caps.roles)
        .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;
    let php_json = serde_json::to_string(&caps.php_versions)
        .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;
    let web_json = serde_json::to_string(&caps.web_servers)
        .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;
    let db_json = serde_json::to_string(&caps.databases)
        .map_err(|e| DatabaseError::CorruptRecord(e.to_string()))?;

    sqlx::query(
        "INSERT INTO node_capabilities (node_id, roles_json, php_versions_json, web_servers_json, databases_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(node_id) DO UPDATE SET
           roles_json = excluded.roles_json,
           php_versions_json = excluded.php_versions_json,
           web_servers_json = excluded.web_servers_json,
           databases_json = excluded.databases_json,
           updated_at = excluded.updated_at",
    )
    .bind(node_id.to_string())
    .bind(roles_json)
    .bind(php_json)
    .bind(web_json)
    .bind(db_json)
    .bind(now)
    .execute(pool)
    .await?;

    Ok(())
}

/// Lists recent jobs ordered newest first.
pub async fn list_jobs(pool: &SqlitePool, limit: i64) -> Result<Vec<JobSummary>, DatabaseError> {
    let rows = sqlx::query(
        "SELECT id, idempotency_key, node_id, operation, state, actor, created_at, completed_at, error_summary
         FROM jobs
         ORDER BY created_at DESC
         LIMIT ?1",
    )
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await?;

    rows.iter().map(row_to_job_summary).collect()
}

fn parse_uuid(value: &str) -> Result<Uuid, DatabaseError> {
    Uuid::parse_str(value).map_err(|err| DatabaseError::CorruptRecord(err.to_string()))
}

fn parse_timestamp(value: &str) -> Result<DateTime<Utc>, DatabaseError> {
    DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| DatabaseError::CorruptRecord(err.to_string()))
}

fn row_to_node_summary(row: &sqlx::sqlite::SqliteRow) -> Result<NodeSummary, DatabaseError> {
    let id_str: String = row.try_get("id")?;
    let role_str: String = row.try_get("role")?;
    let status_str: String = row.try_get("status")?;
    let created_str: String = row.try_get("created_at")?;
    let heartbeat_str: Option<String> = row.try_get("last_heartbeat_at")?;

    let role = match role_str.as_str() {
        "master" => NodeRole::Master,
        "agent" => NodeRole::Agent,
        other => {
            return Err(DatabaseError::CorruptRecord(format!(
                "unknown role: {other}"
            )))
        }
    };

    let status = match status_str.as_str() {
        "online" => NodeStatus::Online,
        "degraded" => NodeStatus::Degraded,
        "offline" => NodeStatus::Offline,
        other => {
            return Err(DatabaseError::CorruptRecord(format!(
                "unknown status: {other}"
            )))
        }
    };

    Ok(NodeSummary {
        id: parse_uuid(&id_str)?,
        hostname: row.try_get("hostname")?,
        role,
        status,
        os_name: row.try_get("os_name")?,
        os_version: row.try_get("os_version")?,
        agent_version: row.try_get("agent_version")?,
        last_heartbeat_at: heartbeat_str.as_deref().map(parse_timestamp).transpose()?,
        created_at: parse_timestamp(&created_str)?,
    })
}

fn row_to_job_summary(row: &sqlx::sqlite::SqliteRow) -> Result<JobSummary, DatabaseError> {
    let id_str: String = row.try_get("id")?;
    let node_id_str: String = row.try_get("node_id")?;
    let state_str: String = row.try_get("state")?;
    let created_str: String = row.try_get("created_at")?;
    let completed_str: Option<String> = row.try_get("completed_at")?;

    let state = match state_str.as_str() {
        "queued" => JobState::Queued,
        "dispatched" => JobState::Dispatched,
        "running" => JobState::Running,
        "succeeded" => JobState::Succeeded,
        "failed" => JobState::Failed,
        "waiting_retry" => JobState::WaitingRetry,
        "cancelled" => JobState::Cancelled,
        other => {
            return Err(DatabaseError::CorruptRecord(format!(
                "unknown job state: {other}"
            )))
        }
    };

    Ok(JobSummary {
        id: parse_uuid(&id_str)?,
        idempotency_key: row.try_get("idempotency_key")?,
        node_id: parse_uuid(&node_id_str)?,
        operation: row.try_get("operation")?,
        state,
        actor: row.try_get("actor")?,
        created_at: parse_timestamp(&created_str)?,
        completed_at: completed_str.as_deref().map(parse_timestamp).transpose()?,
        error_summary: row.try_get("error_summary")?,
    })
}

#[cfg(test)]
mod tests {
    use super::{connect_and_migrate, ensure_master_node, list_jobs, list_nodes};
    use red_union_core::NodeRole;
    use sqlx::Row;

    #[tokio::test]
    async fn sqlite_wal_migrations_and_master_registration_work() {
        let temp_dir =
            std::env::temp_dir().join(format!("red-union-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let db_path = temp_dir.join("test.db");
        let db_url = format!("sqlite://{}?mode=rwc", db_path.display());

        let pool = connect_and_migrate(&db_url)
            .await
            .expect("connect and migrate");

        let mode_row = sqlx::query("PRAGMA journal_mode;")
            .fetch_one(&pool)
            .await
            .expect("query journal_mode");
        let mode: String = mode_row.try_get(0).expect("read journal_mode");
        assert_eq!(mode.to_lowercase(), "wal");

        let master = ensure_master_node(&pool, "master-01", "Ubuntu", "24.04 LTS")
            .await
            .expect("register master");
        assert_eq!(master.role, NodeRole::Master);

        // Idempotent second call returns the same Master record.
        let master_again = ensure_master_node(&pool, "master-01", "Ubuntu", "24.04 LTS")
            .await
            .expect("idempotent master");
        assert_eq!(master.id, master_again.id);

        let nodes = list_nodes(&pool).await.expect("list nodes");
        assert_eq!(nodes.len(), 1);

        let jobs = list_jobs(&pool, 20).await.expect("list jobs");
        assert!(jobs.is_empty());

        pool.close().await;
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
