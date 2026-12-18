import { ApiClientError } from "@/services/apiClient";
import type {
  SiteSettings,
  WebsiteDomainEntry,
  WebsiteRecord,
} from "@/types/api";

export type SiteTabId =
  | "domain"
  | "directory"
  | "limit-access"
  | "rewrite"
  | "default-document"
  | "config"
  | "ssl"
  | "php"
  | "web-server"
  | "git"
  | "composer"
  | "redirect"
  | "reverse-proxy"
  | "hotlink"
  | "maintenance"
  | "logs";

export interface SiteTab {
  id: SiteTabId;
  label: string;
}

export const SITE_MODIFY_TABS: SiteTab[] = [
  { id: "domain", label: "Domain Manager" },
  { id: "directory", label: "Directory" },
  { id: "limit-access", label: "Limit access" },
  { id: "rewrite", label: "URL rewrite" },
  { id: "default-document", label: "Default document" },
  { id: "config", label: "Config" },
  { id: "ssl", label: "SSL" },
  { id: "php", label: "PHP version" },
  { id: "web-server", label: "Web Server" },
  { id: "git", label: "Git Manager" },
  { id: "composer", label: "Composer" },
  { id: "redirect", label: "Redirect" },
  { id: "reverse-proxy", label: "Reverse proxy" },
  { id: "hotlink", label: "Hotlink Protection" },
  { id: "maintenance", label: "Maintenance Mode" },
  { id: "logs", label: "Response log" },
];

export const DOMAIN_HINT_LINES = [
  "A domain per line, the default port is 80",
  "Wildcard domain format: *.domain.com",
  "To add another port, the format is www.domain.com:88",
];

const HOSTNAME_RE =
  /^(?=.{1,253}$)(?:[a-zA-Z0-9_](?:[a-zA-Z0-9_-]{0,61}[a-zA-Z0-9_])?\.)*[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?$/;

export interface ParsedDomain {
  domain: string;
  port: number;
}

export interface DomainParseResult {
  entries: ParsedDomain[];
  errors: string[];
}

/** Validates a single hostname (optionally wildcard-prefixed as `*.domain.tld`). */
export function normalizeAndValidateHostname(raw: string): string | null {
  const host = raw.trim().toLowerCase();
  if (!host) return "Domain cannot be empty.";
  if (host.length > 253) return "Domain must be 253 characters or fewer.";
  if (host.includes("://")) return "Enter a bare domain without http:// or https://.";
  if (/[/?#\s@]/.test(host)) return "Domain cannot contain spaces, paths, or query characters.";
  let wildcard = false;
  let candidate = host;
  if (candidate.startsWith("*.")) {
    wildcard = true;
    candidate = candidate.slice(2);
  }
  if (wildcard && !candidate.includes(".")) {
    return "Wildcard domain must look like *.domain.com.";
  }
  if (!wildcard && !candidate.includes(".") && candidate !== "localhost") {
    return "Domain must include a top-level domain (for example example.com).";
  }
  if (!HOSTNAME_RE.test(candidate)) {
    return "Domain contains invalid characters or an invalid label.";
  }
  if (wildcard && candidate.split(".").some((label) => label === "*")) {
    return "Wildcard '*' is only allowed as the left-most label.";
  }
  return null;
}

/** Parses a single `domain[:port]` token. */
export function parseDomainToken(
  raw: string,
): { value?: ParsedDomain; error?: string } {
  const token = raw.trim();
  if (!token) return { error: "Domain cannot be empty." };
  if (token.includes("://")) {
    return { error: "Remove the scheme (http:// or https://) from the domain." };
  }
  if (/[/?#\s]/.test(token)) {
    return { error: "Domain cannot contain spaces, paths, or query characters." };
  }
  const parts = token.split(":");
  if (parts.length > 2) {
    return { error: "Use the format domain.com or domain.com:port." };
  }
  const hostError = normalizeAndValidateHostname(parts[0]);
  if (hostError) return { error: hostError };
  const domain = parts[0].trim().toLowerCase();
  let port = 80;
  if (parts.length === 2) {
    const portText = parts[1].trim();
    if (!/^\d{1,5}$/.test(portText)) {
      return { error: `Port "${portText}" must be a number between 1 and 65535.` };
    }
    port = Number(portText);
    if (port < 1 || port > 65535) {
      return { error: `Port ${port} must be between 1 and 65535.` };
    }
  }
  return { value: { domain, port } };
}

/** Parses a multi-line textarea of domains, flagging invalid and duplicate rows. */
export function parseDomainInput(
  input: string,
  existing: Array<Pick<WebsiteDomainEntry, "domain" | "port">> = [],
): DomainParseResult {
  const entries: ParsedDomain[] = [];
  const errors: string[] = [];
  const seen = new Set(existing.map((e) => `${e.domain.toLowerCase()}:${e.port}`));
  const lines = input.split(/\r?\n/);
  lines.forEach((line, idx) => {
    const trimmed = line.trim();
    if (!trimmed) return;
    const lineNo = idx + 1;
    const parsed = parseDomainToken(trimmed);
    if (parsed.error || !parsed.value) {
      errors.push(`Line ${lineNo}: ${parsed.error ?? "Invalid domain."}`);
      return;
    }
    const key = `${parsed.value.domain}:${parsed.value.port}`;
    if (seen.has(key)) {
      errors.push(`Line ${lineNo}: ${parsed.value.domain}:${parsed.value.port} is already listed.`);
      return;
    }
    seen.add(key);
    entries.push(parsed.value);
  });
  return { entries, errors };
}

export function domainKey(entry: Pick<WebsiteDomainEntry, "domain" | "port">): string {
  return `${entry.domain.toLowerCase()}:${entry.port}`;
}

/** Falls back to honest defaults derived from the real site record. */
export function buildFallbackSiteSettings(site: WebsiteRecord): SiteSettings {
  return {
    website_id: site.id,
    domains: [{ domain: site.domain, port: 80, primary: true, operable: false }],
    directory: {
      site_directory: site.document_root,
      subdirectory: "",
      running_directory: "/",
      effective_document_root: site.document_root,
      anti_xss: false,
      write_access_log: true,
      session_isolation: false,
    },
    limit_access: [],
    url_rewrite: "",
    url_rewrite_template: "",
    url_rewrite_templates: [],
    default_documents: ["index.php", "index.html", "index.htm"],
    config: "",
    config_path: "",
    config_read_only: true,
    config_note: "",
    ssl_enabled: site.ssl_enabled,
    ssl_status: site.ssl_enabled ? "enabled" : "disabled",
    ssl_certificate_path: null,
    ssl_key_path: null,
    ssl_issuer: null,
    ssl_note: "",
    ssl_certificate_present: false,
    ssl_not_before: null,
    ssl_not_after: null,
    ssl_days_remaining: null,
    ssl_covered_domains: [],
    ssl_renewable: false,
    php_version: site.php_version,
    fpm_socket: site.fpm_socket,
    session_isolation: false,
    available_php_versions: [],
    webserver: site.webserver,
    available_webservers: ["nginx", "apache"],
    git: {
      connected: false,
      repo_url: "",
      branch: "",
      run_composer: false,
      supports_branch_listing: false,
      note: "",
    },
    composer: {
      php_version: site.php_version,
      document_root: site.document_root,
      no_dev: true,
      supports_execute: true,
      note: "",
    },
    redirects: [],
    redirect_404: "",
    reverse_proxies: [],
    hotlink: {
      enabled: false,
      url_suffixes: "jpg,jpeg,png,gif,webp,svg",
      access_domains: "",
      response_code: 404,
      allow_empty_referer: true,
    },
    maintenance: {
      enabled: false,
      template: "default",
      title: `${site.domain} is under maintenance`,
      heading: "",
      text1: "We are performing scheduled maintenance and will be back shortly.",
      text2: "",
      social_links: "",
      auto_recovery_minutes: 0,
    },
  };
}

/** Deterministic `YYYY-MM-DD HH:MM:SS` rendering of an ISO timestamp. */
export function formatSiteAddedAt(value: string): string {
  const normalized = value.trim().replace("T", " ");
  if (!normalized) return "-";
  return normalized.slice(0, 19);
}

export function formatSiteModifyTitle(site: Pick<WebsiteRecord, "domain" | "created_at">): string {
  return `Site modification [${site.domain}] -- Time added [${formatSiteAddedAt(site.created_at)}]`;
}

export function describeSiteError(err: unknown, fallback: string): string {
  if (err instanceof ApiClientError) {
    if (err.isForbidden) {
      return err.message || "You do not have permission to change this site.";
    }
    if (err.isUnauthorized) {
      return "Your session expired. Sign in again to save website changes.";
    }
    if (err.status === 404 || err.status === 405 || err.status === 501) {
      return `${err.message} — this endpoint is not available on the backend yet.`;
    }
    if (err.isUnavailable) {
      return `${err.message} — the control plane is temporarily unavailable.`;
    }
    return err.message || fallback;
  }
  if (err instanceof TypeError) {
    return "Unable to reach the control plane. Changes were not saved.";
  }
  if (err instanceof Error && err.message) return err.message;
  return fallback;
}
