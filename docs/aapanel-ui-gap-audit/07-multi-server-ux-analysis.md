# 07 — Multi-Server UX Analysis

## aaPanel
Single-server panel by default; multi-node exists as the separate `Node` module (`/node`, `mod/project/node`: `nodeutil`, `filetransfer`, `task_flow`, `dbutil`) — a "Node" is a remote aaPanel instance. The App Store itself is not node-scoped (verified: `soft.js` has no node selector). Therefore aaPanel offers no direct parity target for node-aware app management; Red Union's requirement is *stricter*.

## Red Union requirements vs. reality
| Requirement | Status | Evidence |
|---|---|---|
| Select a node | PARTIAL | `fleet.selectedNodeId` / `targetNodeForAction`; defaults to first node when "all" |
| See apps installed per node | MISSING | `/software/installed` has no `node_id` |
| Install on selected node | FULL (design) | `package.install` job carries `node_id`; Master-local vs Agent routing in `jobs.rs` |
| Open management page for a specific node | MISSING | `/applications/*` has no `node_id`; modal has no node header |
| Distinguish Master vs Worker data | MISSING | all read endpoints execute on the Control Plane host; UI never labels the data source |
| Per-node service state | PARTIAL | `crates/monitoring` has node snapshots but not services |
| Remote execution | PARTIAL | service control via jobs OK; config/log/status reads cannot reach Agents |
| Offline nodes | UNVERIFIED | no UI handling found for queued jobs to offline Agents |

## Safety conclusion
Currently a Worker node can be selected and the Manage dialog will display and *edit* the **Master's** files. This breaks the invariant "UI must never present Master application information as Worker data" and is the highest-priority correctness bug found.

## Required design
- All application reads (status, config, logs, health) become TypedOperations with `node_id`, executed by `local_node` on Master or by the Agent via RUAP; results returned through the job result channel (or a short-lived read cache table keyed by node/app).
- Modal header shows node hostname + role badge (Master local / Worker).
- Disable app actions when the node is offline (heartbeat stale), and show last-seen.
