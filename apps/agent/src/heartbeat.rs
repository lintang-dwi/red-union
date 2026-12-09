//! Signed outbound heartbeat reporting from Agent to Master Control Plane.

use anyhow::Context;
use ed25519_dalek::SigningKey;
use red_union_protocol::{HeartbeatPayload, SignedRuapMessage};
use uuid::Uuid;

/// Sends a signed RUAP heartbeat to the Control Plane.
pub async fn send_heartbeat(
    client: &reqwest::Client,
    master_url: &str,
    node_id: Uuid,
    signing_key: &SigningKey,
) -> anyhow::Result<()> {
    let payload = HeartbeatPayload {
        node_id,
        agent_version: env!("CARGO_PKG_VERSION").to_string(),
        cpu_usage_pct: 0.0,
        memory_used_mb: 0,
        memory_total_mb: 0,
        disk_used_gb: 0,
        disk_total_gb: 0,
        active_services: Vec::new(),
    };

    let signed = SignedRuapMessage::seal(node_id.to_string(), signing_key, payload)
        .context("failed to sign heartbeat")?;

    let url = format!(
        "{}/api/v1/agent/heartbeat",
        master_url.trim_end_matches('/')
    );
    client
        .post(&url)
        .json(&signed)
        .send()
        .await
        .context("failed to send heartbeat")?
        .error_for_status()
        .context("Master rejected heartbeat")?;

    Ok(())
}
