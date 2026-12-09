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

  return (await response.json()) as T;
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
  subscribeJobsStream: (
    onEvent: (ev: JobStreamEvent) => void,
    onStatusChange?: (connected: boolean) => void,
  ): EventSource => {
    const source = new EventSource(`${API_BASE}/jobs/stream`);
    source.onopen = () => onStatusChange?.(true);
    source.onerror = () => onStatusChange?.(false);
    source.addEventListener("job_update", (msg) => {
      try {
        const parsed = JSON.parse((msg as MessageEvent).data) as JobStreamEvent;
        onEvent(parsed);
      } catch {
        // Ignore malformed SSE payload.
      }
    });
    return source;
  },
};
