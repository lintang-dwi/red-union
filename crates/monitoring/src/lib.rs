//! Fleet resource snapshot aggregation and threshold alerting (Phase 5).

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum MonitoringError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeMetricSnapshot {
    pub node_id: Uuid,
    pub hostname: String,
    pub role: String,
    pub status: String,
    pub cpu_usage_pct: f64,
    pub memory_used_mb: i64,
    pub memory_total_mb: i64,
    pub disk_used_gb: i64,
    pub disk_total_gb: i64,
    pub recorded_at: Option<String>,
    pub alerts: Vec<String>,
}

/// Evaluates deterministic threshold alerts (CPU > 90%, Memory > 90%, Disk > 85%).
#[must_use]
pub fn evaluate_alerts(
    cpu_pct: f64,
    mem_used: i64,
    mem_total: i64,
    disk_used: i64,
    disk_total: i64,
) -> Vec<String> {
    let mut alerts = Vec::new();
    if cpu_pct >= 90.0 {
        alerts.push(format!("High CPU usage: {cpu_pct:.1}%"));
    }
    if mem_total > 0 && (mem_used as f64 / mem_total as f64) >= 0.90 {
        alerts.push("High memory usage (>= 90%)".to_string());
    }
    if disk_total > 0 && (disk_used as f64 / disk_total as f64) >= 0.85 {
        alerts.push("High disk usage (>= 85%)".to_string());
    }
    alerts
}

/// Lists latest aggregated node snapshots and active threshold alerts.
pub async fn list_fleet_snapshots(
    pool: &SqlitePool,
) -> Result<Vec<NodeMetricSnapshot>, MonitoringError> {
    let rows = sqlx::query(
        "SELECT n.id, n.hostname, n.role, n.status,
                COALESCE(s.cpu_usage_pct, 0.0) AS cpu_usage_pct,
                COALESCE(s.memory_used_mb, 0) AS memory_used_mb,
                COALESCE(s.memory_total_mb, 0) AS memory_total_mb,
                COALESCE(s.disk_used_gb, 0) AS disk_used_gb,
                COALESCE(s.disk_total_gb, 0) AS disk_total_gb,
                s.recorded_at
         FROM nodes n
         LEFT JOIN node_snapshots s ON s.node_id = n.id
         ORDER BY CASE n.role WHEN 'master' THEN 0 ELSE 1 END, n.hostname ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id_str: String = row.try_get("id")?;
        let node_id = Uuid::parse_str(&id_str).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let cpu: f64 = row.try_get("cpu_usage_pct")?;
        let mem_u: i64 = row.try_get("memory_used_mb")?;
        let mem_t: i64 = row.try_get("memory_total_mb")?;
        let disk_u: i64 = row.try_get("disk_used_gb")?;
        let disk_t: i64 = row.try_get("disk_total_gb")?;
        let alerts = evaluate_alerts(cpu, mem_u, mem_t, disk_u, disk_t);

        out.push(NodeMetricSnapshot {
            node_id,
            hostname: row.try_get("hostname")?,
            role: row.try_get("role")?,
            status: row.try_get("status")?,
            cpu_usage_pct: cpu,
            memory_used_mb: mem_u,
            memory_total_mb: mem_t,
            disk_used_gb: disk_u,
            disk_total_gb: disk_t,
            recorded_at: row.try_get("recorded_at")?,
            alerts,
        });
    }

    Ok(out)
}
