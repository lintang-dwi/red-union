//! Entrypoint for the remote Red Union Agent daemon (`apps/agent`).
//!
//! Deployed ONLY to additional managed VPSs—never to the Master VPS.

mod config;
mod enrollment;
mod heartbeat;
mod runner;

use std::time::Duration;

use anyhow::Context;
use red_union_operation_executor::OsCommandRunner;
use red_union_protocol::{DispatchedJob, SignedRuapMessage};
use red_union_security::{generate_keypair, ReplayGuard};
use red_union_system_adapter::parse_os_release;
use tracing_subscriber::EnvFilter;

use crate::config::AgentConfig;
use crate::enrollment::enroll_with_master;
use crate::heartbeat::send_heartbeat;
use crate::runner::{verify_and_execute_signed_job, AgentExecutionContext, AgentJournal};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,red_union_agent=debug"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let cfg = AgentConfig::from_env();
    let journal = AgentJournal::connect(&cfg.journal_db_url)
        .await
        .context("failed to initialize Agent SQLite journal")?;

    let token = match cfg.enrollment_token.as_deref() {
        Some(t) if !t.is_empty() => t,
        _ => {
            tracing::warn!("RED_UNION_ENROLLMENT_TOKEN not set; Agent is idle until configured");
            journal.close().await;
            return Ok(());
        }
    };

    let (signing_key, _) = generate_keypair();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .context("failed to build HTTPS client")?;

    let os_info = std::fs::read_to_string("/etc/os-release")
        .map(|s| parse_os_release(&s))
        .unwrap_or_else(|_| parse_os_release("ID=ubuntu\nVERSION_ID=\"24.04\"\n"));

    let identity = enroll_with_master(
        &client,
        &cfg.master_url,
        token,
        &cfg.hostname,
        &os_info.id,
        &os_info.version_id,
        &signing_key,
    )
    .await?;

    tracing::info!(node_id = %identity.node_id, "Agent enrolled with Master");

    let replay_guard = ReplayGuard::new(120);
    let os_runner = OsCommandRunner;
    let interval = Duration::from_secs(
        cfg.heartbeat_interval_secs
            .max(identity.heartbeat_interval_secs)
            .max(5),
    );

    loop {
        if let Err(err) =
            send_heartbeat(&client, &cfg.master_url, identity.node_id, &signing_key).await
        {
            tracing::warn!(error = %err, "heartbeat failed; local hosting services remain autonomous");
        }

        // Poll for signed jobs queued for this Agent with Ed25519 request auth.
        let pull_url = format!(
            "{}/api/v1/agent/jobs/{}",
            cfg.master_url.trim_end_matches('/'),
            identity.node_id
        );
        let ts = chrono::Utc::now().to_rfc3339();
        let nonce = uuid::Uuid::new_v4().to_string();
        let canonical = format!("{}:{}:{}", identity.node_id, ts, nonce);
        let sig = red_union_security::sign_payload(&signing_key, &canonical).unwrap_or_default();

        if let Ok(resp) = client
            .get(&pull_url)
            .header("x-ruap-timestamp", &ts)
            .header("x-ruap-nonce", &nonce)
            .header("x-ruap-signature", &sig)
            .send()
            .await
        {
            if let Ok(jobs) = resp.json::<Vec<SignedRuapMessage<DispatchedJob>>>().await {
                for signed_job in jobs {
                    let ctx = AgentExecutionContext {
                        agent_node_id: identity.node_id,
                        master_verifying_key: &identity.master_verifying_key,
                        replay_guard: &replay_guard,
                        journal: &journal,
                        runner: &os_runner,
                        manifests_dir: &cfg.manifests_dir,
                        os_info: &os_info,
                    };
                    match verify_and_execute_signed_job(&ctx, &signed_job).await {
                        Ok(report) => {
                            let report_url = format!(
                                "{}/api/v1/agent/jobs/{}/report",
                                cfg.master_url.trim_end_matches('/'),
                                report.job_id
                            );
                            if let Ok(signed_report) = SignedRuapMessage::seal(
                                identity.node_id.to_string(),
                                &signing_key,
                                report,
                            ) {
                                let _ = client.post(&report_url).json(&signed_report).send().await;
                            }
                        }
                        Err(err) => {
                            tracing::warn!(error = %err, "rejected dispatched job");
                        }
                    }
                }
            }
        }

        tokio::time::sleep(interval).await;
    }
}
