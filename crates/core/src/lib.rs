//! Shared domain types and business invariants for Red Union.
//!
//! Both the Control Plane (`apps/control-plane`) and remote Agents (`apps/agent`)
//! depend on these definitions to keep Master-local and remote execution aligned.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Role of a managed Linux node in the Red Union fleet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeRole {
    /// Central Control Plane node that also hosts workloads via `local_node`.
    Master,
    /// Remote VPS running `apps/agent`.
    Agent,
}

impl NodeRole {
    /// Stable string representation stored in SQLite.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Master => "master",
            Self::Agent => "agent",
        }
    }
}

/// Observed operational health state of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeStatus {
    Online,
    Degraded,
    Offline,
}

impl NodeStatus {
    /// Stable string representation stored in SQLite.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Degraded => "degraded",
            Self::Offline => "offline",
        }
    }
}

/// Explicit state machine for every Red Union operational job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Dispatched,
    Running,
    Succeeded,
    Failed,
    WaitingRetry,
    Cancelled,
}

impl JobState {
    /// Returns `true` when the job has reached a terminal state.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }

    /// Validates allowed state transitions per the job engine specification.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Queued, Self::Dispatched | Self::Cancelled)
                | (
                    Self::Dispatched,
                    Self::Running | Self::WaitingRetry | Self::Failed | Self::Cancelled
                )
                | (
                    Self::Running,
                    Self::Succeeded | Self::Failed | Self::WaitingRetry | Self::Cancelled
                )
                | (
                    Self::WaitingRetry,
                    Self::Dispatched | Self::Failed | Self::Cancelled
                )
        )
    }
}

/// Summary record of a registered hosting node (Master or Agent).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeSummary {
    pub id: Uuid,
    pub hostname: String,
    pub role: NodeRole,
    pub status: NodeStatus,
    pub os_name: String,
    pub os_version: String,
    pub agent_version: Option<String>,
    pub last_heartbeat_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Summary record of a tracked job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobSummary {
    pub id: Uuid,
    pub idempotency_key: String,
    pub node_id: Uuid,
    pub operation: String,
    pub state: JobState,
    pub actor: String,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub error_summary: Option<String>,
}

/// Domain-level errors shared across crates.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid job state transition from {from:?} to {to:?}")]
    InvalidJobTransition { from: JobState, to: JobState },

    #[error("validation failed: {0}")]
    Validation(String),
}

#[cfg(test)]
mod tests {
    use super::JobState;

    #[test]
    fn valid_job_state_transitions() {
        assert!(JobState::Queued.can_transition_to(JobState::Dispatched));
        assert!(JobState::Dispatched.can_transition_to(JobState::Running));
        assert!(JobState::Running.can_transition_to(JobState::Succeeded));
        assert!(JobState::Running.can_transition_to(JobState::WaitingRetry));
        assert!(JobState::WaitingRetry.can_transition_to(JobState::Dispatched));
    }

    #[test]
    fn invalid_job_state_transitions_are_rejected() {
        assert!(!JobState::Queued.can_transition_to(JobState::Succeeded));
        assert!(!JobState::Succeeded.can_transition_to(JobState::Running));
        assert!(!JobState::Cancelled.can_transition_to(JobState::Queued));
        assert!(JobState::Succeeded.is_terminal());
        assert!(JobState::Failed.is_terminal());
        assert!(JobState::Cancelled.is_terminal());
        assert!(!JobState::Running.is_terminal());
    }

    #[test]
    fn node_capabilities_validate_roles_and_runtimes() {
        use crate::{NodeCapabilities, ServiceRole};
        let caps = NodeCapabilities {
            roles: vec![ServiceRole::Web, ServiceRole::Database],
            php_versions: vec!["8.3".to_string()],
            web_servers: vec!["nginx".to_string()],
            databases: vec!["mariadb".to_string()],
        };
        assert!(caps.supports_role(ServiceRole::Web));
        assert!(caps.supports_role(ServiceRole::Database));
        assert!(!caps.supports_role(ServiceRole::Dns));
    }
}

/// Service roles a hosting node can fulfill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceRole {
    Web,
    Database,
    Dns,
    Mail,
    Backup,
}

/// Declared capabilities of a Master or Agent hosting node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeCapabilities {
    pub roles: Vec<ServiceRole>,
    pub php_versions: Vec<String>,
    pub web_servers: Vec<String>,
    pub databases: Vec<String>,
}

impl NodeCapabilities {
    /// Returns `true` if the node advertises the given service role.
    pub fn supports_role(&self, role: ServiceRole) -> bool {
        self.roles.contains(&role)
    }
}
