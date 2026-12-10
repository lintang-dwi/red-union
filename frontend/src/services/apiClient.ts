import type {
  ApiErrorBody,
  AuditListResponse,
  CreateEnrollmentTokenResponse,
  CreateJobRequest,
  CreateJobResponse,
  CreateWebsiteRequest,
  HealthResponse,
  JobsListResponse,
  JobStreamEvent,
  JobSummary,
  LoginResponse,
  ManifestsListResponse,
  NodesListResponse,
  Principal,
  WebsiteActionResponse,
  WebsitesListResponse,
} from "@/types/api";

const API_BASE = "/api/v1";

export class ApiClientError extends Error {
  constructor(
    message: string,
    public readonly status?: number,
  ) {
    super(message);
    this.name = "ApiClientError";
  }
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
    try {
      const body = (await response.json()) as ApiErrorBody;
      if (body.error?.message) {
        safeMessage = body.error.message;
      }
    } catch {
      // Preserve fallback message if body is not JSON.
    }
    throw new ApiClientError(safeMessage, response.status);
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
  listNodes: (signal?: AbortSignal) => requestJson<NodesListResponse>("/nodes", { signal }),
  listJobs: (limit = 50, signal?: AbortSignal) =>
    requestJson<JobsListResponse>(`/jobs?limit=${limit}`, { signal }),
  listManifests: (signal?: AbortSignal) =>
    requestJson<ManifestsListResponse>("/manifests", { signal }),
  login: (username: string, password: string) =>
    requestJson<LoginResponse>("/auth/login", {
      method: "POST",
      body: { username, password },
    }),
  me: (token: string) => requestJson<Principal>("/auth/me", { token }),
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
    requestJson<{ revoked: boolean }>(`/nodes/${nodeId}/revoke`, {
      method: "POST",
      token,
    }),
  listAuditEvents: (token: string, limit = 50) =>
    requestJson<AuditListResponse>(`/audit?limit=${limit}`, { token }),
  listWebsites: (signal?: AbortSignal) =>
    requestJson<WebsitesListResponse>("/websites", { signal }),
  createWebsite: (token: string, req: CreateWebsiteRequest) =>
    requestJson<WebsiteActionResponse>("/websites", {
      method: "POST",
      body: req,
      token,
    }),
  issueWebsiteSsl: (token: string, websiteId: string, email: string) =>
    requestJson<JobSummary>(`/websites/${websiteId}/ssl`, {
      method: "POST",
      body: { email },
      token,
    }),
  checkWebsiteHealth: (token: string, websiteId: string) =>
    requestJson<JobSummary>(`/websites/${websiteId}/health`, {
      method: "POST",
      token,
    }),
  getNodeCapabilities: (nodeId: string) =>
    requestJson<{ capabilities: { roles: string[]; php_versions: string[]; web_servers: string[]; databases: string[] } }>(
      `/nodes/${encodeURIComponent(nodeId)}/capabilities`,
    ),
  updateNodeCapabilities: (
    token: string,
    nodeId: string,
    payload: { roles: string[]; php_versions: string[]; web_servers: string[]; databases: string[] },
  ) =>
    requestJson<{ capabilities: { roles: string[]; php_versions: string[]; web_servers: string[]; databases: string[] } }>(
      `/nodes/${encodeURIComponent(nodeId)}/capabilities`,
      { method: "PUT", body: payload, token },
    ),
  listDnsZones: () =>
    requestJson<{ zones: Array<{ id: string; node_id: string; zone: string; primary_ns: string; admin_email: string; ttl: number; sync_status: string }> }>(
      "/dns/zones",
    ),
  createDnsZone: (
    token: string,
    payload: { node_id: string; zone: string; primary_ns: string; admin_email: string; ttl: number },
  ) =>
    requestJson<{ id: string }>("/dns/zones", {
      method: "POST",
      body: payload,
      token,
    }),
  listDnsRecords: (zoneId: string) =>
    requestJson<{ records: Array<{ id: string; zone_id: string; name: string; record_type: string; value: string; ttl: number }> }>(
      `/dns/zones/${encodeURIComponent(zoneId)}/records`,
    ),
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
            if (response.status === 401 || response.status === 403) return;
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
