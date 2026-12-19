//! Fleet resource snapshot aggregation and threshold alerting (Phase 5).

use red_union_operation_executor::{execute_os_command, AllowedBinary, CommandSpec};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::time::Duration;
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

#[derive(Debug, Clone, Copy)]
pub struct LocalHostMetrics {
    pub cpu_usage_pct: f64,
    pub memory_used_mb: i64,
    pub memory_total_mb: i64,
    pub disk_used_gb: i64,
    pub disk_total_gb: i64,
}

fn read_proc_stat_cpu() -> Option<(u64, u64)> {
    let content = std::fs::read_to_string("/proc/stat").ok()?;
    let line = content.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "cpu" {
        return None;
    }
    let vals: Vec<u64> = parts.filter_map(|s| s.parse::<u64>().ok()).collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
    let total: u64 = vals.iter().sum();
    Some((idle, total))
}

fn read_proc_meminfo() -> (i64, i64) {
    let Ok(content) = std::fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    let mut total_kb: u64 = 0;
    let mut avail_kb: u64 = 0;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        }
    }
    let total_mb = (total_kb / 1024) as i64;
    let used_mb = (total_kb.saturating_sub(avail_kb) / 1024) as i64;
    (used_mb, total_mb)
}

async fn read_root_disk_gb() -> (i64, i64) {
    let spec = CommandSpec {
        binary: AllowedBinary::Df,
        args: vec!["-BG".into(), "--output=size,used".into(), "/".into()],
        timeout: Duration::from_secs(10),
    };
    let Ok(output) = execute_os_command(&spec, None).await else {
        return (0, 0);
    };
    if output.exit_code != 0 {
        return (0, 0);
    }
    let Some(line) = output.stdout.lines().nth(1) else {
        return (0, 0);
    };
    let mut cols = line.split_whitespace();
    let total_gb = cols
        .next()
        .and_then(|s| s.trim_end_matches('G').parse::<i64>().ok())
        .unwrap_or(0);
    let used_gb = cols
        .next()
        .and_then(|s| s.trim_end_matches('G').parse::<i64>().ok())
        .unwrap_or(0);
    (used_gb, total_gb)
}

/// Collects CPU, memory, and root disk metrics from the local Linux host.
pub async fn collect_local_metrics() -> LocalHostMetrics {
    let cpu_first = read_proc_stat_cpu();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let cpu_second = read_proc_stat_cpu();

    let cpu_usage_pct = match (cpu_first, cpu_second) {
        (Some((idle1, total1)), Some((idle2, total2))) => {
            let total_delta = total2.saturating_sub(total1);
            let idle_delta = idle2.saturating_sub(idle1);
            if total_delta > 0 {
                let busy = total_delta.saturating_sub(idle_delta) as f64;
                ((busy / total_delta as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    };

    let (memory_used_mb, memory_total_mb) = read_proc_meminfo();
    let (disk_used_gb, disk_total_gb) = read_root_disk_gb().await;

    LocalHostMetrics {
        cpu_usage_pct,
        memory_used_mb,
        memory_total_mb,
        disk_used_gb,
        disk_total_gb,
    }
}

/// Collects local host metrics and upserts the snapshot for the `master` node.
pub async fn record_master_snapshot(pool: &SqlitePool) -> Result<(), MonitoringError> {
    let row = sqlx::query("SELECT id FROM nodes WHERE role = 'master' LIMIT 1")
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else {
        return Ok(());
    };
    let node_id: String = row.try_get("id")?;
    let metrics = collect_local_metrics().await;

    sqlx::query(
        "INSERT INTO node_snapshots (
            node_id, cpu_usage_pct, memory_used_mb, memory_total_mb,
            disk_used_gb, disk_total_gb, active_services_json, recorded_at
         ) VALUES (?, ?, ?, ?, ?, ?, '[]', datetime('now'))
         ON CONFLICT(node_id) DO UPDATE SET
            cpu_usage_pct = excluded.cpu_usage_pct,
            memory_used_mb = excluded.memory_used_mb,
            memory_total_mb = excluded.memory_total_mb,
            disk_used_gb = excluded.disk_used_gb,
            disk_total_gb = excluded.disk_total_gb,
            recorded_at = excluded.recorded_at",
    )
    .bind(node_id)
    .bind(metrics.cpu_usage_pct)
    .bind(metrics.memory_used_mb)
    .bind(metrics.memory_total_mb)
    .bind(metrics.disk_used_gb)
    .bind(metrics.disk_total_gb)
    .execute(pool)
    .await?;

    Ok(())
}
