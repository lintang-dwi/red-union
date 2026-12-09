//! Job routing boundary between Master-local execution and remote Agent dispatch.
//!
//! Full job queueing, locking, and retry orchestration will be implemented in
//! `crates/job-engine` during Phase 1.

use red_union_core::NodeRole;

/// Execution target selected by the Control Plane job dispatcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionTarget {
    /// Execute directly on Master via `crate::local_node` (never a loopback Agent daemon).
    MasterLocal,
    /// Dispatch over RUAP to an enrolled remote Agent VPS.
    RemoteAgent,
}

impl ExecutionTarget {
    /// Maps a node's role to its required execution path.
    #[must_use]
    pub const fn for_node_role(role: NodeRole) -> Self {
        match role {
            NodeRole::Master => Self::MasterLocal,
            NodeRole::Agent => Self::RemoteAgent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ExecutionTarget;
    use red_union_core::NodeRole;

    #[test]
    fn master_routes_locally_and_agent_routes_remotely() {
        assert_eq!(
            ExecutionTarget::for_node_role(NodeRole::Master),
            ExecutionTarget::MasterLocal
        );
        assert_eq!(
            ExecutionTarget::for_node_role(NodeRole::Agent),
            ExecutionTarget::RemoteAgent
        );
    }
}
