# 12 — Red Union UX Proposal

- Preserve Red Union's flat red/black brutalist minimalism and `design-system/tokens.css`.
- Move application management to node-scoped `/software/:nodeId/:appId` (or node-badged modal) driven by backend capability descriptors.
- Keep **Service Startup** (`systemd` enable/disable) strictly separate from **Data Persistence** (Redis RDB/AOF, DB durability).
- Hide unsupported tabs based on registered `TypedOperation`s rather than static booleans.
