import type {
  ApiErrorBody,
  ApplicationCapabilities,
  ApplicationConfigResponse,
  ApplicationLogsResponse,
  ApplicationStatusResponse,
  AuditListResponse,
  ConfigHistoryResponse,
  ConfigValidationResponse,
  CreateEnrollmentTokenResponse,
  CreateJobRequest,
  CreateJobResponse,
  CreateWebsiteRequest,
  HealthResponse,
  InstalledSoftwareResponse,
  JobsListResponse,
  JobStreamEvent,
  JobSummary,
  LoginResponse,
  ManifestsListResponse,
  MonitoringResponse,
  NodeCapabilitiesPayload,
  NodesListResponse,
  Principal,
  RedisInfoResponse,
  SetupStatusResponse,
  WebsiteActionResponse,
  WebsitesListResponse,
} from "@/types/api";

const API_BASE = "/api/v1";

export class ApiClientError extends Error {
  constructor(
    message: string,
    public readonly status?: number,
    public readonly code?: string,
  ) {
    super(message);
    this.name = "ApiClientError";
  }

  get isUnauthorized(): boolean {
    return this.status === 401;
  }

  get isForbidden(): boolean {
    return this.status === 403;
  }

  get isUnavailable(): boolean {
    return this.status === 503;
  }
}

let unauthorizedHandler: (() => void) | null = null;

export function setUnauthorizedHandler(handler: (() => void) | null): void {
  unauthorizedHandler = handler;
}

function buildQuery(params: Record<string, string | number | undefined | null>): string {
  const sp = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && String(v).length > 0) {
      sp.set(k, String(v));
    }
  }
  const qs = sp.toString();
  return qs ? `?${qs}` : "";
}

async function requestJson<T>(
  path: string,
  options: {
    method?: string;
    body?: unknown;
    token?: string | null;
    signal?: AbortSignal;
  } = {},
): Promise<T> {
  const headers: Record<string, string> = { Accept: "application/json" };
  if (options.body !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  if (options.token) {
    headers.Authorization = `Bearer ${options.token}`;
  }

  const response = await fetch(`${API_BASE}${path}`, {
    method: options.method ?? "GET",
    headers,
    body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
    signal: options.signal,
  });

  if (!response.ok) {
    let safeMessage = `Request failed with status ${response.status}.`;
    let errorCode: string | undefined;
    const contentType = response.headers.get("content-type") ?? "";
    if (contentType.includes("application/json")) {
      try {
        const body = (await response.json()) as ApiErrorBody;
        if (body.error?.message) safeMessage = body.error.message;
        if (body.error?.code) errorCode = body.error.code;
      } catch {
        // Preserve fallback message if JSON error body is malformed.
      }
    }
    if (response.status === 401 && options.token && unauthorizedHandler) {
      unauthorizedHandler();
    }
    throw new ApiClientError(safeMessage, response.status, errorCode);
  }

  if (response.status === 204) {
    return undefined as T;
  }

  const text = await response.text();
  if (!text) {
    return undefined as T;
  }
  return JSON.parse(text) as T;
}

export const controlPlaneApi = {
  getHealth: (signal?: AbortSignal) => requestJson<HealthResponse>("/health", { signal }),
  getSetupStatus: (signal?: AbortSignal) =>
    requestJson<SetupStatusResponse>("/setup/status", { signal }),
  initializeSetup: (username: string, password: string) =>
    requestJson<LoginResponse>("/setup/initialize", {
      method: "POST",
      body: { username, password },
    }),
  login: (username: string, password: string) =>
    requestJson<LoginResponse>("/auth/login", {
      method: "POST",
      body: { username, password },
    }),
  me: (token: string, signal?: AbortSignal) =>
    requestJson<Principal>("/auth/me", { token, signal }),

  listNodes: (token: string, signal?: AbortSignal) =>
    requestJson<NodesListResponse>("/nodes", { token, signal }),
  listJobs: (token: string, limit = 50, signal?: AbortSignal) =>
    requestJson<JobsListResponse>(`/jobs${buildQuery({ limit })}`, { token, signal }),
  listManifests: (token: string, signal?: AbortSignal) =>
    requestJson<ManifestsListResponse>("/manifests", { token, signal }),
  getInstalledSoftware: (token: string, nodeId?: string, signal?: AbortSignal) =>
    requestJson<InstalledSoftwareResponse>(
      `/software/installed${buildQuery({ node_id: nodeId })}`,
      { token, signal },
    ),
  getMonitoring: (token: string, signal?: AbortSignal) =>
    requestJson<MonitoringResponse>("/monitoring", { token, signal }),

  createJob: (token: string, req: CreateJobRequest) =>
    requestJson<CreateJobResponse>("/jobs", {
      method: "POST",
      body: req,
      token,
    }),
  createEnrollmentToken: (token: string) =>
    requestJson<CreateEnrollmentTokenResponse>("/enrollment-tokens", {
      method: "POST",
      token,
    }),
  revokeNode: (token: string, nodeId: string) =>
    requestJson<{ revoked: boolean }>(`/nodes/${encodeURIComponent(nodeId)}/revoke`, {
      method: "POST",
      token,
    }),
  listAuditEvents: (token: string, limit = 50, signal?: AbortSignal) =>
    requestJson<AuditListResponse>(`/audit${buildQuery({ limit })}`, { token, signal }),

  listWebsites: (token: string, signal?: AbortSignal) =>
    requestJson<WebsitesListResponse>("/websites", { token, signal }),
  createWebsite: (token: string, req: CreateWebsiteRequest) =>
    requestJson<WebsiteActionResponse>("/websites", {
      method: "POST",
      body: req,
      token,
    }),
  issueWebsiteSsl: (token: string, websiteId: string, email: string) =>
    requestJson<JobSummary>(`/websites/${encodeURIComponent(websiteId)}/ssl`, {
      method: "POST",
      body: { email },
      token,
    }),
  checkWebsiteHealth: (token: string, websiteId: string) =>
    requestJson<JobSummary>(`/websites/${encodeURIComponent(websiteId)}/health`, {
      method: "POST",
      token,
    }),

  getNodeCapabilities: (token: string, nodeId: string, signal?: AbortSignal) =>
    requestJson<{ node_id: string; capabilities: NodeCapabilitiesPayload }>(
      `/nodes/${encodeURIComponent(nodeId)}/capabilities`,
      { token, signal },
    ),
  updateNodeCapabilities: (token: string, nodeId: string, payload: NodeCapabilitiesPayload) =>
    requestJson<{ node_id: string; capabilities: NodeCapabilitiesPayload }>(
      `/nodes/${encodeURIComponent(nodeId)}/capabilities`,
      { method: "PUT", body: payload, token },
    ),

  getApplicationCapabilities: (token: string, appId: string, signal?: AbortSignal) =>
    requestJson<ApplicationCapabilities>(
      `/applications/${encodeURIComponent(appId)}/capabilities`,
      { token, signal },
    ),
  getRedisInfo: (token: string, nodeId?: string, signal?: AbortSignal) =>
    requestJson<RedisInfoResponse>(
      `/applications/redis-server/info${buildQuery({ node_id: nodeId })}`,
      { token, signal },
    ),
  getApplicationStatus: (token: string, appId: string, nodeId?: string, signal?: AbortSignal) =>
    requestJson<ApplicationStatusResponse>(
      `/applications/${encodeURIComponent(appId)}/status${buildQuery({ node_id: nodeId })}`,
      { token, signal },
    ),
  getApplicationConfig: (token: string, appId: string, nodeId?: string, signal?: AbortSignal) =>
    requestJson<ApplicationConfigResponse>(
      `/applications/${encodeURIComponent(appId)}/config${buildQuery({ node_id: nodeId })}`,
      { token, signal },
    ),
  getApplicationLogs: (
    token: string,
    appId: string,
    params: { node_id?: string; type?: string; q?: string },
    signal?: AbortSignal,
  ) =>
    requestJson<ApplicationLogsResponse>(
      `/applications/${encodeURIComponent(appId)}/logs${buildQuery(params)}`,
      { token, signal },
    ),
  listApplicationConfigHistory: (
    token: string,
    appId: string,
    nodeId?: string,
    signal?: AbortSignal,
  ) =>
    requestJson<ConfigHistoryResponse>(
      `/applications/${encodeURIComponent(appId)}/config/history${buildQuery({ node_id: nodeId })}`,
      { token, signal },
    ),
  saveApplicationConfig: (token: string, appId: string, content: string, nodeId?: string) =>
    requestJson<ConfigValidationResponse>(
      `/applications/${encodeURIComponent(appId)}/config`,
      { method: "PUT", body: { node_id: nodeId, content }, token },
    ),
  validateApplicationConfig: (token: string, appId: string, nodeId?: string) =>
    requestJson<ConfigValidationResponse>(
      `/applications/${encodeURIComponent(appId)}/config/validate${buildQuery({ node_id: nodeId })}`,
      { method: "POST", token },
    ),
  restoreApplicationConfig: (
    token: string,
    appId: string,
    backupName: string,
    nodeId?: string,
  ) =>
    requestJson<ConfigValidationResponse>(
      `/applications/${encodeURIComponent(appId)}/config/restore`,
      { method: "POST", body: { node_id: nodeId, backup_name: backupName }, token },
    ),

  listDnsZones: (token: string, signal?: AbortSignal) =>
    requestJson<{
      zones: Array<{
        id: string;
        node_id: string;
        zone: string;
        primary_ns: string;
        admin_email: string;
        ttl: number;
        sync_status: string;
      }>;
    }>("/dns/zones", { token, signal }),
  createDnsZone: (
    token: string,
    payload: {
      node_id: string;
      zone: string;
      primary_ns: string;
      admin_email: string;
      ttl: number;
    },
  ) =>
    requestJson<{ id: string }>("/dns/zones", {
      method: "POST",
      body: payload,
      token,
    }),
  listDnsRecords: (token: string, zoneId: string, signal?: AbortSignal) =>
    requestJson<{
      records: Array<{
        id: string;
        zone_id: string;
        name: string;
        record_type: string;
        value: string;
        ttl: number;
      }>;
    }>(`/dns/zones/${encodeURIComponent(zoneId)}/records`, { token, signal }),
  createDnsRecord: (
    token: string,
    zoneId: string,
    payload: { name: string; record_type: string; value: string; ttl: number },
  ) =>
    requestJson<{ id: string }>(`/dns/zones/${encodeURIComponent(zoneId)}/records`, {
      method: "POST",
      body: payload,
      token,
    }),
  deleteDnsRecord: (token: string, zoneId: string, recordId: string) =>
    requestJson<{ deleted: boolean }>(
      `/dns/zones/${encodeURIComponent(zoneId)}/records/${encodeURIComponent(recordId)}`,
      {
        method: "DELETE",
        token,
      },
    ),

  subscribeJobsStream: (
    onEvent: (ev: JobStreamEvent) => void,
    onStatusChange?: (connected: boolean) => void,
    token?: string | null,
  ): { close: () => void } => {
    const controller = new AbortController();
    let closed = false;
    let attempt = 0;

    const connect = async (): Promise<void> => {
      while (!closed && !controller.signal.aborted) {
        try {
          const headers: Record<string, string> = { Accept: "text/event-stream" };
          if (token) headers.Authorization = `Bearer ${token}`;

          const response = await fetch(`${API_BASE}/jobs/stream`, {
            headers,
            signal: controller.signal,
          });
          if (!response.ok || !response.body) {
            onStatusChange?.(false);
            if (response.status === 401 || response.status === 403) {
              if (response.status === 401 && token && unauthorizedHandler) {
                unauthorizedHandler();
              }
              return;
            }
            throw new Error(`SSE HTTP ${response.status}`);
          }

          attempt = 0;
          onStatusChange?.(true);
          const reader = response.body.getReader();
          const decoder = new TextDecoder();
          let buffer = "";

          while (!closed && !controller.signal.aborted) {
            const { value, done } = await reader.read();
            if (done) break;
            buffer += decoder.decode(value, { stream: true });
            const frames = buffer.split("\n\n");
            buffer = frames.pop() ?? "";
            for (const frame of frames) {
              const dataLines = frame
                .split("\n")
                .filter((line) => line.startsWith("data:"))
                .map((line) => line.slice(5).trim());
              if (dataLines.length === 0) continue;
              try {
                onEvent(JSON.parse(dataLines.join("\n")) as JobStreamEvent);
              } catch {
                // Ignore malformed SSE payload.
              }
            }
          }
        } catch {
          onStatusChange?.(false);
        }

        if (closed || controller.signal.aborted || attempt >= 5) break;
        const delayMs = Math.min(1000 * 2 ** attempt, 16000);
        attempt += 1;
        await new Promise((resolve) => setTimeout(resolve, delayMs));
      }
    };

    void connect();
    return {
      close: () => {
        closed = true;
        controller.abort();
      },
    };
  },
};
