import type {
  SiteComposerInstallResult,
  SiteComposerSettings,
  SiteDirectorySettings,
  SiteGitDeployResult,
  SiteGitSettings,
  SiteHotlinkSettings,
  SiteLimitAccessEntry,
  SiteLogResponse,
  SiteMaintenanceSettings,
  SitePhpState,
  SiteRedirectsState,
  SiteReverseProxyRule,
  SiteRewriteState,
  SiteRewriteTemplate,
  SiteSettings,
  SiteSslState,
  SiteWebServerState,
  WebsiteDomainEntry,
} from "@/types/api";
import type { BackendOperationResponse } from "./fileApiMappers";

export const REDIRECT_404_RULE_ID = "redirect-404";

/* Raw DTOs mirroring apps/control-plane/src/api/site_tabs.rs. */

export interface BackendDomainRecord {
  id: string;
  domain: string;
  port: number;
  wildcard: boolean;
  is_primary: boolean;
  operable: boolean;
  created_at: string;
}

export interface BackendDomainsResponse {
  website_id: string;
  primary_domain: string;
  domains: BackendDomainRecord[];
}

export interface BackendDomainMutationResponse {
  operation: BackendOperationResponse;
  domains: BackendDomainsResponse;
}

export interface BackendDirectoryResponse {
  website_id: string;
  site_directory: string;
  subdirectory: string;
  running_directory: string;
  effective_document_root: string;
  anti_xss: boolean;
  write_access_log: boolean;
  session_isolation: boolean;
}

export interface BackendDirectoryMutationResponse {
  operation: BackendOperationResponse;
  directory: BackendDirectoryResponse;
}

export interface BackendLimitAccessRecord {
  id: string;
  name: string;
  path: string;
  auth_user: string;
  created_at: string;
}

export interface BackendLimitAccessListResponse {
  website_id: string;
  entries: BackendLimitAccessRecord[];
}

export interface BackendLimitAccessMutationResponse {
  operation: BackendOperationResponse;
  entries: BackendLimitAccessRecord[];
}

export interface BackendRewriteTemplateRecord {
  name: string;
  content: string;
  updated_at: string;
}

export interface BackendRewriteResponse {
  website_id: string;
  template: string;
  rules: string;
  templates: BackendRewriteTemplateRecord[];
}

export interface BackendRewriteMutationResponse {
  operation: BackendOperationResponse;
  rewrite: BackendRewriteResponse;
}

export interface BackendDefaultDocumentsResponse {
  website_id: string;
  documents: string[];
}

export interface BackendDefaultDocumentsMutationResponse {
  operation: BackendOperationResponse;
  documents: string[];
}

export interface BackendConfigPreviewResponse {
  website_id: string;
  webserver: string;
  config_path: string;
  content: string;
  managed_by_red_union: boolean;
  read_only: boolean;
  note: string;
}

export interface BackendSslStatusResponse {
  website_id: string;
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

export interface BackendSslMutationResponse {
  operation?: BackendOperationResponse;
  ssl: BackendSslStatusResponse;
}

export interface BackendPhpStatusResponse {
  website_id: string;
  php_version: string | null;
  fpm_socket: string | null;
  session_isolation: boolean;
  available_versions: string[];
}

export interface BackendPhpMutationResponse {
  operation: BackendOperationResponse;
  php: BackendPhpStatusResponse;
}

export interface BackendWebServerStatusResponse {
  website_id: string;
  webserver: string;
  available_webservers: string[];
}

export interface BackendWebServerMutationResponse {
  operation: BackendOperationResponse;
  webserver: BackendWebServerStatusResponse;
}

export interface BackendGitConfigResponse {
  website_id: string;
  repo_url: string;
  branch: string;
  run_composer: boolean;
  supports_branch_listing: boolean;
  note: string;
}

export interface BackendGitConfigMutationResponse {
  git: BackendGitConfigResponse;
}

export interface BackendGitDeployResponse {
  operation: BackendOperationResponse;
  git: BackendGitConfigResponse;
}

export interface BackendComposerConfigResponse {
  website_id: string;
  php_version: string | null;
  document_root: string;
  no_dev: boolean;
  supports_execute: boolean;
  note: string;
}

export interface BackendComposerMutationResponse {
  operation: BackendOperationResponse | null;
  composer: BackendComposerConfigResponse;
}

export interface BackendRedirectRecord {
  id: string;
  source: string;
  target: string;
  redirect_type: string;
  enabled: boolean;
  created_at: string;
}

export interface BackendRedirectsResponse {
  website_id: string;
  redirects: BackendRedirectRecord[];
  redirect_404: string;
}

export interface BackendRedirectMutationResponse {
  operation: BackendOperationResponse;
  redirects: BackendRedirectsResponse;
}

export interface BackendReverseProxyRecord {
  id: string;
  name: string;
  proxy_dir: string;
  target_url: string;
  cache_enabled: boolean;
  enabled: boolean;
  created_at: string;
}

export interface BackendReverseProxiesResponse {
  website_id: string;
  proxies: BackendReverseProxyRecord[];
}

export interface BackendReverseProxyMutationResponse {
  operation: BackendOperationResponse;
  proxies: BackendReverseProxiesResponse;
}

export interface BackendHotlinkSpec {
  enabled: boolean;
  suffixes: string[];
  allow_empty_referer: boolean;
  access_domains: string[];
  response: string;
}

export interface BackendHotlinkResponse {
  website_id: string;
  hotlink: BackendHotlinkSpec;
}

export interface BackendHotlinkMutationResponse {
  operation: BackendOperationResponse;
  hotlink: BackendHotlinkResponse;
}

export interface BackendMaintenanceSpec {
  enabled: boolean;
  template: string;
  title: string;
  heading: string;
  text1: string;
  text2: string;
  social_links: string[];
  auto_recovery_minutes: number;
}

export interface BackendMaintenanceResponse {
  website_id: string;
  maintenance: BackendMaintenanceSpec;
}

export interface BackendMaintenanceMutationResponse {
  operation: BackendOperationResponse;
  maintenance: BackendMaintenanceResponse;
}

export interface BackendSiteLogsResponse {
  website_id: string;
  log_type: string;
  path: string;
  exists: boolean;
  lines: string[];
  returned_lines: number;
}

function asWebServer(value: string): "nginx" | "apache" {
  return value === "apache" ? "apache" : "nginx";
}

export function mapDomains(res: BackendDomainsResponse): WebsiteDomainEntry[] {
  return res.domains.map((d) => ({
    id: d.id,
    domain: d.domain,
    port: d.port,
    wildcard: d.wildcard,
    primary: d.is_primary,
    operable: d.operable,
  }));
}

export function mapDirectory(res: BackendDirectoryResponse): SiteDirectorySettings {
  return {
    site_directory: res.site_directory,
    subdirectory: res.subdirectory,
    running_directory: res.running_directory,
    effective_document_root: res.effective_document_root,
    anti_xss: res.anti_xss,
    write_access_log: res.write_access_log,
    session_isolation: res.session_isolation,
  };
}

export function mapLimitAccessRecords(records: BackendLimitAccessRecord[]): SiteLimitAccessEntry[] {
  return records.map((e) => ({
    id: e.id,
    name: e.name,
    path: e.path,
    auth_user: e.auth_user,
    created_at: e.created_at,
  }));
}

export function mapRewrite(res: BackendRewriteResponse): SiteRewriteState {
  return {
    template: res.template,
    rules: res.rules,
    templates: res.templates.map(mapRewriteTemplate),
  };
}

export function mapRewriteTemplate(record: BackendRewriteTemplateRecord): SiteRewriteTemplate {
  return { name: record.name, content: record.content, updated_at: record.updated_at };
}

export function mapSsl(res: BackendSslStatusResponse): SiteSslState {
  return {
    enabled: res.enabled,
    status: res.status,
    certificate_path: res.certificate_path,
    key_path: res.key_path,
    issuer: res.issuer,
    note: res.note,
    certificate_present:
      res.certificate_present ?? (Boolean(res.certificate_path) || res.enabled),
    not_before: res.not_before ?? null,
    not_after: res.not_after ?? null,
    days_remaining: res.days_remaining ?? null,
    covered_domains: res.covered_domains ?? [],
    renewable: res.renewable ?? res.enabled,
  };
}

export function mapPhp(res: BackendPhpStatusResponse): SitePhpState {
  return {
    php_version: res.php_version,
    fpm_socket: res.fpm_socket,
    session_isolation: res.session_isolation,
    available_php_versions: res.available_versions,
  };
}

export function mapWebServer(res: BackendWebServerStatusResponse): SiteWebServerState {
  return {
    webserver: asWebServer(res.webserver),
    available_webservers: res.available_webservers,
  };
}

export function mapGit(res: BackendGitConfigResponse): SiteGitSettings {
  return {
    connected: res.repo_url.trim().length > 0,
    repo_url: res.repo_url,
    branch: res.branch,
    run_composer: res.run_composer,
    supports_branch_listing: res.supports_branch_listing,
    note: res.note,
  };
}

export function mapGitDeploy(res: BackendGitDeployResponse): SiteGitDeployResult {
  return {
    git: mapGit(res.git),
    operation_summary: res.operation.summary ?? null,
  };
}

export function mapComposer(res: BackendComposerConfigResponse): SiteComposerSettings {
  return {
    php_version: res.php_version,
    document_root: res.document_root,
    no_dev: res.no_dev,
    supports_execute: res.supports_execute,
    note: res.note,
  };
}

export function mapComposerInstall(res: BackendComposerMutationResponse): SiteComposerInstallResult {
  return {
    composer: mapComposer(res.composer),
    operation_summary: res.operation?.summary ?? null,
  };
}

export function mapRedirects(res: BackendRedirectsResponse): SiteRedirectsState {
  const redirects: SiteRedirectsState["redirects"] = res.redirects.map((r) => ({
    id: r.id,
    source: r.source,
    target: r.target,
    kind: "domain",
    status: Number(r.redirect_type) === 302 ? 302 : 301,
    enabled: r.enabled,
  }));
  const target404 = res.redirect_404.trim();
  if (target404) {
    redirects.push({
      id: REDIRECT_404_RULE_ID,
      source: "404",
      target: target404,
      kind: "404",
      status: 404,
      enabled: true,
    });
  }
  return { redirects, redirect_404: res.redirect_404 };
}

export function mapReverseProxies(res: BackendReverseProxiesResponse): SiteReverseProxyRule[] {
  return res.proxies.map((p) => ({
    id: p.id,
    name: p.name,
    proxy_dir: p.proxy_dir,
    target_url: p.target_url,
    cache: p.cache_enabled,
    enabled: p.enabled,
  }));
}

export function mapHotlink(spec: BackendHotlinkSpec): SiteHotlinkSettings {
  const code = Number(spec.response);
  return {
    enabled: spec.enabled,
    url_suffixes: spec.suffixes.join(","),
    access_domains: spec.access_domains.join("\n"),
    response_code: code === 403 ? 403 : 404,
    allow_empty_referer: spec.allow_empty_referer,
  };
}

export function hotlinkToBackend(hotlink: SiteHotlinkSettings): BackendHotlinkSpec {
  const suffixes = hotlink.url_suffixes
    .split(/[,\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  const accessDomains = hotlink.access_domains
    .split(/[\r\n,]+/)
    .map((d) => d.trim())
    .filter(Boolean);
  return {
    enabled: hotlink.enabled,
    suffixes,
    allow_empty_referer: hotlink.allow_empty_referer,
    access_domains: accessDomains,
    response: hotlink.response_code === 403 ? "403" : "404",
  };
}

export function mapMaintenance(spec: BackendMaintenanceSpec): SiteMaintenanceSettings {
  return {
    enabled: spec.enabled,
    template: spec.template === "custom" ? "custom" : "default",
    title: spec.title,
    heading: spec.heading,
    text1: spec.text1,
    text2: spec.text2,
    social_links: spec.social_links.join("\n"),
    auto_recovery_minutes: spec.auto_recovery_minutes,
  };
}

export function maintenanceToBackend(maintenance: SiteMaintenanceSettings): BackendMaintenanceSpec {
  const socialLinks = maintenance.social_links
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);
  return {
    enabled: maintenance.enabled,
    template: maintenance.template,
    title: maintenance.title,
    heading: maintenance.heading,
    text1: maintenance.text1,
    text2: maintenance.text2,
    social_links: socialLinks,
    auto_recovery_minutes: Math.max(0, Math.trunc(maintenance.auto_recovery_minutes || 0)),
  };
}

export function mapSiteLogs(res: BackendSiteLogsResponse): SiteLogResponse {
  return {
    path: res.path,
    lines: res.lines,
    exists: res.exists,
    returned_lines: res.returned_lines,
  };
}

export function composeSiteSettings(parts: {
  websiteId: string;
  domains: BackendDomainsResponse;
  directory: BackendDirectoryResponse;
  limitAccess: BackendLimitAccessListResponse;
  rewrite: BackendRewriteResponse;
  documents: BackendDefaultDocumentsResponse;
  config: BackendConfigPreviewResponse;
  ssl: BackendSslStatusResponse;
  php: BackendPhpStatusResponse;
  webServer: BackendWebServerStatusResponse;
  git: BackendGitConfigResponse;
  composer: BackendComposerConfigResponse;
  redirects: BackendRedirectsResponse;
  proxies: BackendReverseProxiesResponse;
  hotlink: BackendHotlinkResponse;
  maintenance: BackendMaintenanceResponse;
}): SiteSettings {
  const rewrite = mapRewrite(parts.rewrite);
  const ssl = mapSsl(parts.ssl);
  const php = mapPhp(parts.php);
  const webServer = mapWebServer(parts.webServer);
  const redirects = mapRedirects(parts.redirects);
  return {
    website_id: parts.websiteId,
    domains: mapDomains(parts.domains),
    directory: mapDirectory(parts.directory),
    limit_access: mapLimitAccessRecords(parts.limitAccess.entries),
    url_rewrite: rewrite.rules,
    url_rewrite_template: rewrite.template,
    url_rewrite_templates: rewrite.templates,
    default_documents: parts.documents.documents,
    config: parts.config.content,
    config_path: parts.config.config_path,
    config_read_only: parts.config.read_only,
    config_note: parts.config.note,
    ssl_enabled: ssl.enabled,
    ssl_status: ssl.status,
    ssl_certificate_path: ssl.certificate_path,
    ssl_key_path: ssl.key_path,
    ssl_issuer: ssl.issuer,
    ssl_note: ssl.note,
    ssl_certificate_present: ssl.certificate_present,
    ssl_not_before: ssl.not_before ?? null,
    ssl_not_after: ssl.not_after ?? null,
    ssl_days_remaining: ssl.days_remaining ?? null,
    ssl_covered_domains: ssl.covered_domains ?? [],
    ssl_renewable: ssl.renewable,
    php_version: php.php_version,
    fpm_socket: php.fpm_socket,
    session_isolation: php.session_isolation,
    available_php_versions: php.available_php_versions,
    webserver: webServer.webserver,
    available_webservers: webServer.available_webservers,
    git: mapGit(parts.git),
    composer: mapComposer(parts.composer),
    redirects: redirects.redirects,
    redirect_404: redirects.redirect_404 ?? "",
    reverse_proxies: mapReverseProxies(parts.proxies),
    hotlink: mapHotlink(parts.hotlink.hotlink),
    maintenance: mapMaintenance(parts.maintenance.maintenance),
  };
}
