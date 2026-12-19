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

export interface RedisKeyEntry {
  key: string;
  value: string;
  type: string;
  ttl: number;
}

export interface RedisKeysResponse {
  db: number;
  keys: RedisKeyEntry[];
}

export interface SetRedisKeyRequest {
  db: number;
  key: string;
  value: string;
  ttl: number | null;
}

/* ------------------------------------------------------------------ */
/* File Manager (aaPanel-style Files module)                           */
/* ------------------------------------------------------------------ */

export type FileEntryType = "dir" | "file";

export interface FileRoot {
  id: string;
  label: string;
  path: string;
  writable?: boolean;
  protected?: boolean;
}

export interface FileRootsResponse {
  roots: FileRoot[];
}

export interface FileEntry {
  name: string;
  path: string;
  entry_type: FileEntryType;
  protected: boolean;
  mode: string;
  owner: string;
  group?: string;
  size_bytes: number | null;
  modified_at: string;
  description?: string | null;
  is_symlink?: boolean;
}

export interface FileListResponse {
  node_id: string;
  path: string;
  parent_path: string | null;
  entries: FileEntry[];
  total_directories: number;
  total_files: number;
  total_size_bytes: number | null;
}

export interface FileSizeResponse {
  path: string;
  size_bytes: number;
}

export interface FileContentResponse {
  path: string;
  content: string;
  truncated: boolean;
  size_bytes: number;
  is_binary: boolean;
}

export interface FileSearchMatch {
  path: string;
  name: string;
  line_number: number | null;
  preview: string | null;
}

export interface FileSearchResponse {
  path: string;
  query: string;
  matches: FileSearchMatch[];
  truncated?: boolean;
}

export interface FileRecycleEntry {
  id: string;
  original_path: string;
  name: string;
  entry_type: FileEntryType;
  size_bytes: number | null;
  deleted_at: string;
}

export interface FileRecycleResponse {
  entries: FileRecycleEntry[];
}

export interface FileFavorite {
  id?: string;
  path: string;
  label: string;
}

export interface FileFavoritesResponse {
  favorites: FileFavorite[];
}

export interface FileMutationResponse {
  path?: string;
  deleted?: boolean;
}

/* ------------------------------------------------------------------ */
/* Site modification settings (aaPanel-style dialog)                   */
/* ------------------------------------------------------------------ */

export interface WebsiteDomainEntry {
  id?: string;
  domain: string;
  port: number;
  wildcard?: boolean;
  primary?: boolean;
  operable?: boolean;
}

export interface SiteDirectorySettings {
  site_directory: string;
  subdirectory: string;
  running_directory: string;
  effective_document_root: string;
  anti_xss: boolean;
  write_access_log: boolean;
  session_isolation: boolean;
}

export interface SiteLimitAccessEntry {
  id: string;
  name: string;
  path: string;
  auth_user?: string;
  created_at?: string;
}

export interface SiteRewriteTemplate {
  name: string;
  content: string;
  updated_at: string;
}

export interface SiteRewriteState {
  template: string;
  rules: string;
  templates: SiteRewriteTemplate[];
}

export interface SiteRedirectRule {
  id: string;
  source: string;
  target: string;
  kind: "domain" | "404";
  status: number;
  enabled: boolean;
}

export interface SiteRedirectsState {
  redirects: SiteRedirectRule[];
  redirect_404?: string;
}

export interface SiteReverseProxyRule {
  id: string;
  name: string;
  proxy_dir: string;
  target_url: string;
  cache: boolean;
  enabled: boolean;
}

export interface SiteHotlinkSettings {
  enabled: boolean;
  url_suffixes: string;
  access_domains: string;
  response_code: number;
  allow_empty_referer: boolean;
}

export interface SiteMaintenanceSettings {
  enabled: boolean;
  template: "default" | "custom";
  title: string;
  heading: string;
  text1: string;
  text2: string;
  social_links: string;
  auto_recovery_minutes: number;
}

export interface SiteGitSettings {
  connected: boolean;
  repo_url: string;
  branch: string;
  run_composer: boolean;
  supports_branch_listing: boolean;
  note: string;
}

export interface SiteGitDeployResult {
  git: SiteGitSettings;
  operation_summary: string | null;
}

export interface SiteComposerSettings {
  php_version: string | null;
  document_root: string;
  no_dev: boolean;
  supports_execute: boolean;
  note: string;
}

export interface SiteComposerInstallResult {
  composer: SiteComposerSettings;
  operation_summary: string | null;
}

export interface SitePhpState {
  php_version: string | null;
  fpm_socket: string | null;
  session_isolation: boolean;
  available_php_versions: string[];
}

export interface SiteWebServerState {
  webserver: "nginx" | "apache";
  available_webservers: string[];
}

export interface SiteSslState {
  enabled: boolean;
  status: string;
  certificate_path: string | null;
  key_path: string | null;
  issuer: string | null;
  note: string;
  certificate_present?: boolean;
  not_before?: string | null;
  not_after?: string | null;
  days_remaining?: number | null;
  covered_domains?: string[];
  renewable?: boolean;
}

export interface SiteSslRenewResponse {
  id?: string;
  job_id?: string | null;
  queued?: boolean;
  summary?: string | null;
  execution_target?: string | null;
}

export interface SiteSettings {
  website_id: string;
  domains: WebsiteDomainEntry[];
  directory: SiteDirectorySettings;
  limit_access: SiteLimitAccessEntry[];
  url_rewrite: string;
  url_rewrite_template: string;
  url_rewrite_templates: SiteRewriteTemplate[];
  default_documents: string[];
  config: string;
  config_path: string;
  config_read_only: boolean;
  config_note: string;
  ssl_enabled: boolean;
  ssl_status: string;
  ssl_certificate_path: string | null;
  ssl_key_path: string | null;
  ssl_issuer: string | null;
  ssl_note: string;
  ssl_certificate_present?: boolean;
  ssl_not_before?: string | null;
  ssl_not_after?: string | null;
  ssl_days_remaining?: number | null;
  ssl_covered_domains?: string[];
  ssl_renewable?: boolean;
  php_version: string | null;
  fpm_socket: string | null;
  session_isolation: boolean;
  available_php_versions: string[];
  webserver: "nginx" | "apache";
  available_webservers: string[];
  git: SiteGitSettings;
  composer: SiteComposerSettings;
  redirects: SiteRedirectRule[];
  redirect_404: string;
  reverse_proxies: SiteReverseProxyRule[];
  hotlink: SiteHotlinkSettings;
  maintenance: SiteMaintenanceSettings;
}

export interface SiteLogResponse {
  path: string;
  lines: string[];
  exists?: boolean;
  returned_lines?: number;
}

export interface SiteDirectoryUpdateRequest {
  subdirectory?: string;
  running_directory?: string;
  anti_xss?: boolean;
  write_access_log?: boolean;
  session_isolation?: boolean;
}

export interface SiteLimitAccessRequest {
  name: string;
  path: string;
  auth_user: string;
  password: string;
}

export interface SiteGitUpdateRequest {
  repo_url: string;
  branch: string;
  run_composer: boolean;
}

export interface SiteRedirectRequest {
  source: string;
  target: string;
  kind: "domain" | "404";
  status: number;
}

export interface SiteReverseProxyRequest {
  name: string;
  proxy_dir: string;
  target_url: string;
  cache: boolean;
}
