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
