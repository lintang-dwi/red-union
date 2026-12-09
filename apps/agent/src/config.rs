//! Configuration for the remote Red Union Agent daemon.

use std::path::PathBuf;

/// Runtime configuration parsed from environment variables.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub master_url: String,
    pub hostname: String,
    pub journal_db_url: String,
    pub manifests_dir: PathBuf,
    pub enrollment_token: Option<String>,
    pub heartbeat_interval_secs: u64,
}

impl AgentConfig {
    pub fn from_env() -> Self {
        let master_url = std::env::var("RED_UNION_MASTER_URL")
            .unwrap_or_else(|_| "https://127.0.0.1:8080".to_string());
        let hostname = std::env::var("RED_UNION_AGENT_HOSTNAME")
            .unwrap_or_else(|_| "agent-node-01".to_string());
        let journal_db_url = std::env::var("RED_UNION_AGENT_JOURNAL_URL")
            .unwrap_or_else(|_| "sqlite://./data/agent-journal.db?mode=rwc".to_string());
        let manifests_dir = PathBuf::from(
            std::env::var("RED_UNION_MANIFESTS_DIR").unwrap_or_else(|_| "./manifests".to_string()),
        );
        let enrollment_token = std::env::var("RED_UNION_ENROLLMENT_TOKEN").ok();
        let heartbeat_interval_secs = std::env::var("RED_UNION_HEARTBEAT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(15);

        Self {
            master_url,
            hostname,
            journal_db_url,
            manifests_dir,
            enrollment_token,
            heartbeat_interval_secs,
        }
    }
}
