export type NodeRole = "master" | "agent";
export type NodeStatus = "online" | "degraded" | "offline";
export type UserRole = "admin" | "operator" | "viewer";
export type TrustTier = "official" | "vendor" | "community" | "custom";

export type JobState =
  | "queued"
  | "dispatched"
  | "running"
  | "succeeded"
  | "failed"
  | "waiting_retry"
  | "cancelled";

export interface HealthResponse {
  status: string;
  service: string;
  version: string;
  database: string;
}

export interface NodeSummary {
  id: string;
  hostname: string;
  role: NodeRole;
  status: NodeStatus;
  os_name: string;
  os_version: string;
  agent_version: string | null;
  last_heartbeat_at: string | null;
  created_at: string;
}

export interface JobSummary {
  id: string;
  idempotency_key: string;
  node_id: string;
  operation: string;
  state: JobState;
  actor: string;
  created_at: string;
  completed_at: string | null;
  error_summary: string | null;
}

export interface JobStreamEvent {
  job_id: string;
  node_id: string;
  operation: string;
  state: JobState;
  error_summary: string | null;
  timestamp: string;
}

export interface Principal {
  user_id: string;
  username: string;
  role: UserRole;
}

export interface LoginResponse {
  token: string;
  user: Principal;
}

export interface PackageManifest {
  package: {
    id: string;
    name: string;
    category: string;
    version: string;
  };
  source: {
    type: string;
    trust_tier: TrustTier;
    publisher: string;
    repository_profile: string;
    repository_url: string;
    keyring_path: string | null;
    supported_ubuntu: string[];
  };
  install: {
    packages: string[];
  };
  service: {
    name: string;
  } | null;
}

export interface AuditEvent {
  id: string;
  actor: string;
  node_id: string | null;
  operation: string;
  sanitized_params: Record<string, unknown>;
  outcome: string;
  details: string | null;
  created_at: string;
}

export interface CreateJobRequest {
  node_id: string;
  idempotency_key?: string;
  operation: string;
  parameters: Record<string, unknown>;
}

export interface CreateJobResponse {
  job: JobSummary;
  created: boolean;
  execution_target: "master_local" | "remote_agent";
}

export interface CreateEnrollmentTokenResponse {
  enrollment_token: string;
  expires_at: string;
}

export interface NodesListResponse {
  nodes: NodeSummary[];
}

export interface JobsListResponse {
  jobs: JobSummary[];
}

export interface ManifestsListResponse {
  manifests: PackageManifest[];
}

export interface AuditListResponse {
  events: AuditEvent[];
}

export interface WebsiteRecord {
  id: string;
  node_id: string;
  domain: string;
  site_slug: string;
  linux_user: string;
  document_root: string;
  webserver: "nginx" | "apache";
  php_version: string | null;
  fpm_socket: string | null;
  ssl_enabled: boolean;
  status: string;
  created_at: string;
}

export interface WebsitesListResponse {
  websites: WebsiteRecord[];
}

export interface CreateWebsiteRequest {
  node_id: string;
  domain: string;
  site_slug: string;
  webserver: "nginx" | "apache";
  php_version: string | null;
}

export interface WebsiteActionResponse {
  website: WebsiteRecord;
  job: JobSummary;
}

export interface ApiErrorBody {
  error?: {
    code?: string;
    message?: string;
  };
}

export interface SetupStatusResponse {
  needs_setup: boolean;
}

export interface InstalledSoftwareResponse {
  node_id: string;
  hostname: string;
  node_role: NodeRole;
  execution_target: "master_local" | "remote_agent";
  host_discovery_supported: boolean;
  installed_manifests: string[];
  system_installed_manifests: string[];
  installed_php_versions: string[];
}

export interface NodeMetricSnapshot {
  node_id: string;
  hostname: string;
  role: string;
  status: string;
  cpu_usage_pct: number;
  memory_used_mb: number;
  memory_total_mb: number;
  disk_used_gb: number;
  disk_total_gb: number;
  recorded_at: string | null;
  alerts: string[];
}

export interface MonitoringResponse {
  snapshots: NodeMetricSnapshot[];
}

export interface ApplicationCapabilities {
  service_control: boolean;
  reload: boolean;
  startup_control: boolean;
  version_switch: boolean;
  configuration: boolean;
  config_validation: boolean;
  config_rollback: boolean;
  error_logs: boolean;
  access_logs: boolean;
  optimization: boolean;
  health_check: boolean;
  alarm: boolean;
  watchdog: boolean;
  port_management: boolean;
  user_management: boolean;
  persistence: boolean;
  public_access: boolean;
}

export interface ApplicationStatusResponse {
  id: string;
  node_id: string;
  hostname: string;
  node_role: NodeRole;
  execution_target: "master_local" | "remote_agent";
  data_source: string;
  service_name: string | null;
  state: string;
  health: string;
  version: string | null;
  config_available: boolean;
  error_log_available: boolean;
  access_log_available: boolean;
  discovered_at: string;
  pid: number | null;
  startup_enabled: boolean | null;
  active_since: string | null;
}

export interface ApplicationConfigResponse {
  id: string;
  node_id: string;
  hostname: string;
  path: string;
  content: string;
}

export interface ApplicationLogsResponse {
  id: string;
  node_id: string;
  hostname: string;
  path: string;
  lines: string[];
}

export interface ConfigValidationResponse {
  id: string;
  node_id: string;
  execution_target: "master_local" | "remote_agent";
  job_id: string | null;
  valid: boolean;
  output: string;
}

export interface ConfigHistoryResponse {
  id: string;
  node_id: string;
  backups: string[];
}

export interface NodeCapabilitiesPayload {
  roles: string[];
  php_versions: string[];
  web_servers: string[];
  databases: string[];
}

export interface RedisInfoResponse {
  node_id: string;
  hostname: string;
  available: boolean;
  redis_version: string | null;
  uptime_in_seconds: number | null;
  role: string | null;
  tcp_port: number | null;
  connected_clients: number | null;
  blocked_clients: number | null;
  used_memory_human: string | null;
  used_memory_peak_human: string | null;
  mem_fragmentation_ratio: number | null;
  rdb_last_bgsave_status: string | null;
  rdb_changes_since_last_save: number | null;
  aof_enabled: boolean | null;
  aof_last_write_status: string | null;
  evicted_keys: number | null;
  message: string | null;
}
