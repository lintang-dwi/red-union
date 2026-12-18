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
  FileFavoritesResponse,
  FileListResponse,
  FileMutationResponse,
  FileRecycleResponse,
  FileRootsResponse,
  FileSearchResponse,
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
  SiteComposerInstallResult,
  SiteComposerSettings,
  SiteDirectorySettings,
  SiteDirectoryUpdateRequest,
  SiteGitDeployResult,
  SiteGitSettings,
  SiteGitUpdateRequest,
  SiteHotlinkSettings,
  SiteLimitAccessEntry,
  SiteLimitAccessRequest,
  SiteLogResponse,
  SiteMaintenanceSettings,
  SitePhpState,
  SiteRedirectRequest,
  SiteRedirectsState,
  SiteReverseProxyRequest,
  SiteReverseProxyRule,
  SiteRewriteState,
  SiteRewriteTemplate,
  SiteSettings,
  SiteSslRenewResponse,
  SiteSslState,
  SiteWebServerState,
  WebsiteActionResponse,
  WebsiteDomainEntry,
  WebsitesListResponse,
} from "@/types/api";
import {
  fileToBase64,
  fileNameFromPath,
  filenameFromUrl,
  joinRemotePathClient,
  mapContentSearchMatches,
  mapDirListing,
  mapDirSize,
  mapFavorites,
  mapFilePreview,
  mapFileRoots,
  mapNameSearchResult,
  mapRecycleItem,
  type BackendContentSearchResult,
  type BackendDeleteFilesResponse,
  type BackendDirListing,
  type BackendDirSize,
  type BackendFavoriteRecord,
  type BackendFileFavoriteResponse,
  type BackendFileFavoritesResponse,
  type BackendFilePreview,
  type BackendNameSearchResult,
  type BackendOperationResponse,
  type BackendRecycleBinResponse,
  type BackendRootsResponse,
  type BackendUploadResponse,
} from "./fileApiMappers";
import {
  composeSiteSettings,
  hotlinkToBackend,
  maintenanceToBackend,
  mapComposer,
  mapComposerInstall,
  mapDirectory,
  mapDomains,
  mapGit,
  mapGitDeploy,
  mapHotlink,
  mapLimitAccessRecords,
  mapMaintenance,
  mapPhp,
  mapRedirects,
  mapReverseProxies,
  mapRewrite,
  mapRewriteTemplate,
  mapSiteLogs,
  mapSsl,
  mapWebServer,
  REDIRECT_404_RULE_ID,
  type BackendComposerConfigResponse,
  type BackendComposerMutationResponse,
  type BackendConfigPreviewResponse,
  type BackendDefaultDocumentsMutationResponse,
  type BackendDefaultDocumentsResponse,
  type BackendDirectoryMutationResponse,
  type BackendDirectoryResponse,
  type BackendDomainMutationResponse,
  type BackendDomainsResponse,
  type BackendGitConfigMutationResponse,
  type BackendGitConfigResponse,
  type BackendGitDeployResponse,
  type BackendHotlinkMutationResponse,
  type BackendHotlinkResponse,
  type BackendLimitAccessListResponse,
  type BackendLimitAccessMutationResponse,
  type BackendMaintenanceMutationResponse,
  type BackendMaintenanceResponse,
  type BackendPhpMutationResponse,
  type BackendPhpStatusResponse,
  type BackendRedirectMutationResponse,
  type BackendRedirectsResponse,
  type BackendReverseProxiesResponse,
  type BackendReverseProxyMutationResponse,
  type BackendRewriteMutationResponse,
  type BackendRewriteResponse,
  type BackendRewriteTemplateRecord,
  type BackendSiteLogsResponse,
  type BackendSslMutationResponse,
  type BackendSslStatusResponse,
  type BackendWebServerMutationResponse,
  type BackendWebServerStatusResponse,
} from "./siteApiMappers";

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

async function toApiError(response: Response, token?: string | null): Promise<ApiClientError> {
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
  if (response.status === 401 && token && unauthorizedHandler) {
    unauthorizedHandler();
  }
  return new ApiClientError(safeMessage, response.status, errorCode);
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
    throw await toApiError(response, options.token);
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

async function requestBlob(path: string, token: string): Promise<Blob> {
  const response = await fetch(`${API_BASE}${path}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw await toApiError(response, token);
  }
  return response.blob();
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
  issueWebsiteSsl: (token: string, websiteId: string, email: string, domains?: string[]) =>
    requestJson<JobSummary>(`/websites/${encodeURIComponent(websiteId)}/ssl`, {
      method: "POST",
      body: domains && domains.length > 0 ? { email, domains } : { email },
      token,
    }),
  renewWebsiteSsl: (token: string, websiteId: string) =>
    requestJson<SiteSslRenewResponse>(
      `/websites/${encodeURIComponent(websiteId)}/ssl/renew`,
      { method: "POST", body: {}, token },
    ),
  checkWebsiteHealth: (token: string, websiteId: string) =>
    requestJson<JobSummary>(`/websites/${encodeURIComponent(websiteId)}/health`, {
      method: "POST",
      token,
    }),

  /* ---- File manager (aaPanel-style Files module) ---- */
  listFileRoots: async (token: string, nodeId?: string, signal?: AbortSignal) => {
    const res = await requestJson<BackendRootsResponse>(
      `/files/roots${buildQuery({ node_id: nodeId })}`,
      { token, signal },
    );
    const response: FileRootsResponse = { roots: mapFileRoots(res.roots) };
    return response;
  },
  listFiles: async (
    token: string,
    params: {
      node_id: string;
      path: string;
      search?: string;
      include_subdirs?: boolean;
    },
    signal?: AbortSignal,
  ): Promise<FileListResponse> => {
    const search = params.search?.trim();
    if (search) {
      const res = await requestJson<BackendNameSearchResult>(
        `/files/search${buildQuery({
          node_id: params.node_id,
          path: params.path,
          q: search,
          mode: "name",
          include_subdirs: params.include_subdirs ? "true" : undefined,
          limit: 200,
        })}`,
        { token, signal },
      );
      return mapNameSearchResult(res, params.path, params.node_id);
    }
    const perPage = 500;
    const entries: BackendDirListing["entries"] = [];
    let first: BackendDirListing | null = null;
    let page = 1;
    while (page <= 40) {
      const res = await requestJson<BackendDirListing>(
        `/files${buildQuery({
          node_id: params.node_id,
          path: params.path,
          page,
          per_page: perPage,
        })}`,
        { token, signal },
      );
      if (!first) first = res;
      entries.push(...res.entries);
      if (res.entries.length === 0 || entries.length >= res.total) break;
      page += 1;
    }
    const combined: BackendDirListing = {
      ...(first as BackendDirListing),
      entries,
    };
    return mapDirListing(combined, params.node_id);
  },
  calculateDirectorySize: async (token: string, nodeId: string, path: string) => {
    const res = await requestJson<BackendDirSize>(
      `/files/size${buildQuery({ node_id: nodeId, path })}`,
      { token },
    );
    return mapDirSize(res);
  },
  readFileContent: async (token: string, nodeId: string, path: string, signal?: AbortSignal) => {
    const res = await requestJson<BackendFilePreview>(
      `/files/content${buildQuery({ node_id: nodeId, path })}`,
      { token, signal },
    );
    return mapFilePreview(res);
  },
  writeFileContent: async (
    token: string,
    nodeId: string,
    path: string,
    content: string,
    options?: { overwrite?: boolean; create_parents?: boolean },
  ): Promise<FileMutationResponse> => {
    await requestJson<BackendOperationResponse>("/files/write", {
      method: "POST",
      body: {
        node_id: nodeId,
        path,
        content,
        overwrite: options?.overwrite ?? true,
        create_parents: options?.create_parents ?? false,
      },
      token,
    });
    return { path };
  },
  createDirectory: async (token: string, nodeId: string, path: string) => {
    await requestJson<BackendOperationResponse>("/files/mkdir", {
      method: "POST",
      body: { node_id: nodeId, path },
      token,
    });
    return { path };
  },
  renameFileEntry: async (token: string, nodeId: string, path: string, newName: string) => {
    const trimmed = path.replace(/\/+$/, "");
    const parent = trimmed.slice(0, trimmed.lastIndexOf("/")) || "/";
    const to = joinRemotePathClient(parent, newName);
    await requestJson<BackendOperationResponse>("/files/rename", {
      method: "POST",
      body: { node_id: nodeId, from: path, to },
      token,
    });
    return { path: to };
  },
  copyFileEntries: async (token: string, nodeId: string, sourcePaths: string[], targetDir: string) => {
    for (const source of sourcePaths) {
      const to = joinRemotePathClient(targetDir, fileNameFromPath(source));
      await requestJson<BackendOperationResponse>("/files/copy", {
        method: "POST",
        body: { node_id: nodeId, from: source, to },
        token,
      });
    }
    return { path: targetDir };
  },
  moveFileEntries: async (token: string, nodeId: string, sourcePaths: string[], targetDir: string) => {
    for (const source of sourcePaths) {
      const to = joinRemotePathClient(targetDir, fileNameFromPath(source));
      await requestJson<BackendOperationResponse>("/files/move", {
        method: "POST",
        body: { node_id: nodeId, from: source, to },
        token,
      });
    }
    return { path: targetDir };
  },
  deleteFileEntries: async (
    token: string,
    nodeId: string,
    paths: string[],
    permanent = false,
  ) => {
    await requestJson<BackendDeleteFilesResponse>("/files/delete", {
      method: "POST",
      body: { node_id: nodeId, paths, recycle: !permanent },
      token,
    });
    return { deleted: true };
  },
  chmodFileEntry: async (
    token: string,
    nodeId: string,
    path: string,
    mode: string,
    protect: boolean,
  ) => {
    await requestJson<BackendOperationResponse>("/files/chmod", {
      method: "POST",
      body: { node_id: nodeId, path, mode },
      token,
    });
    await requestJson<BackendOperationResponse>("/files/protect", {
      method: "POST",
      body: { node_id: nodeId, path, protected: protect },
      token,
    });
    return { path };
  },
  searchFileContent: async (
    token: string,
    params: {
      node_id: string;
      path: string;
      query: string;
      include_subdirs?: boolean;
      suffixes?: string;
    },
    signal?: AbortSignal,
  ): Promise<FileSearchResponse> => {
    const res = await requestJson<BackendContentSearchResult>(
      `/files/search${buildQuery({
        node_id: params.node_id,
        path: params.path,
        q: params.query,
        mode: "content",
        include_subdirs: params.include_subdirs ? "true" : undefined,
        limit: 200,
      })}`,
      { token, signal },
    );
    const mapped = mapContentSearchMatches(res, params.suffixes);
    return {
      path: params.path,
      query: params.query,
      matches: mapped.matches,
      truncated: mapped.truncated,
    };
  },
  listFileRecycleBin: async (token: string, nodeId: string, signal?: AbortSignal) => {
    const res = await requestJson<BackendRecycleBinResponse>(
      `/files/recycle-bin${buildQuery({ node_id: nodeId })}`,
      { token, signal },
    );
    const response: FileRecycleResponse = { entries: res.items.map(mapRecycleItem) };
    return response;
  },
  restoreFileRecycleEntries: async (token: string, nodeId: string, entryIds: string[]) => {
    for (const id of entryIds) {
      await requestJson<BackendOperationResponse>("/files/recycle-bin/restore", {
        method: "POST",
        body: { node_id: nodeId, id },
        token,
      });
    }
    return { deleted: false };
  },
  purgeFileRecycleEntries: async (token: string, nodeId: string, entryIds?: string[]) => {
    if (entryIds && entryIds.length > 0) {
      for (const id of entryIds) {
        await requestJson<BackendOperationResponse>(
          `/files/recycle-bin/${encodeURIComponent(id)}${buildQuery({ node_id: nodeId })}`,
          { method: "DELETE", token },
        );
      }
      return { deleted: true };
    }
    await requestJson<BackendOperationResponse>("/files/recycle-bin/empty", {
      method: "POST",
      body: { node_id: nodeId },
      token,
    });
    return { deleted: true };
  },
  listFileFavorites: async (token: string, _nodeId: string, signal?: AbortSignal) => {
    const res = await requestJson<BackendFileFavoritesResponse>("/files/favorites", {
      token,
      signal,
    });
    const response: FileFavoritesResponse = { favorites: mapFavorites(res.favorites) };
    return response;
  },
  addFileFavorite: async (token: string, _nodeId: string, path: string) => {
    await requestJson<BackendFileFavoriteResponse>("/files/favorites", {
      method: "POST",
      body: { path },
      token,
    });
    const res = await requestJson<BackendFileFavoritesResponse>("/files/favorites", { token });
    const response: FileFavoritesResponse = { favorites: mapFavorites(res.favorites) };
    return response;
  },
  removeFileFavorite: async (token: string, _nodeId: string, path: string) => {
    const list = await requestJson<BackendFileFavoritesResponse>("/files/favorites", { token });
    const matches = list.favorites.filter((f: BackendFavoriteRecord) => f.path === path);
    for (const fav of matches) {
      await requestJson<{ deleted: boolean }>(
        `/files/favorites/${encodeURIComponent(fav.id)}`,
        { method: "DELETE", token },
      );
    }
    return { deleted: matches.length > 0 };
  },
  remoteDownloadFile: async (
    token: string,
    payload: { node_id: string; url: string; target_dir: string; filename?: string },
  ) => {
    const filename = payload.filename?.trim() || filenameFromUrl(payload.url);
    await requestJson<BackendOperationResponse>("/files/remote-download", {
      method: "POST",
      body: {
        node_id: payload.node_id,
        url: payload.url,
        directory: payload.target_dir,
        filename,
      },
      token,
    });
    return { path: joinRemotePathClient(payload.target_dir, filename) };
  },
  uploadFiles: async (token: string, nodeId: string, path: string, files: File[]) => {
    let uploadedPath: string | undefined;
    for (const file of files) {
      const contentBase64 = await fileToBase64(file);
      const res = await requestJson<BackendUploadResponse>("/files/upload", {
        method: "POST",
        body: {
          node_id: nodeId,
          directory: path,
          filename: file.name,
          content_base64: contentBase64,
          overwrite: true,
        },
        token,
      });
      uploadedPath = res.path;
    }
    return { path: uploadedPath };
  },
  downloadFile: (token: string, nodeId: string, path: string) =>
    requestBlob(`/files/download${buildQuery({ node_id: nodeId, path })}`, token),

  /* ---- Site modification settings (aaPanel-style dialog) ---- */
  getWebsiteSettings: async (
    token: string,
    websiteId: string,
    signal?: AbortSignal,
  ): Promise<SiteSettings> => {
    const base = `/websites/${encodeURIComponent(websiteId)}`;
    const get = <T>(suffix: string) => requestJson<T>(`${base}${suffix}`, { token, signal });
    const [
      domains,
      directory,
      limitAccess,
      rewrite,
      documents,
      config,
      ssl,
      php,
      webServer,
      git,
      composer,
      redirects,
      proxies,
      hotlink,
      maintenance,
    ] = await Promise.all([
      get<BackendDomainsResponse>("/domains"),
      get<BackendDirectoryResponse>("/directory"),
      get<BackendLimitAccessListResponse>("/limit-access"),
      get<BackendRewriteResponse>("/rewrite"),
      get<BackendDefaultDocumentsResponse>("/default-documents"),
      get<BackendConfigPreviewResponse>("/config"),
      get<BackendSslStatusResponse>("/ssl"),
      get<BackendPhpStatusResponse>("/php"),
      get<BackendWebServerStatusResponse>("/webserver"),
      get<BackendGitConfigResponse>("/git"),
      get<BackendComposerConfigResponse>("/composer"),
      get<BackendRedirectsResponse>("/redirects"),
      get<BackendReverseProxiesResponse>("/reverse-proxies"),
      get<BackendHotlinkResponse>("/hotlink"),
      get<BackendMaintenanceResponse>("/maintenance"),
    ]);
    return composeSiteSettings({
      websiteId,
      domains,
      directory,
      limitAccess,
      rewrite,
      documents,
      config,
      ssl,
      php,
      webServer,
      git,
      composer,
      redirects,
      proxies,
      hotlink,
      maintenance,
    });
  },
  updateWebsiteDirectory: async (
    token: string,
    websiteId: string,
    payload: SiteDirectoryUpdateRequest,
  ): Promise<SiteDirectorySettings> => {
    const res = await requestJson<BackendDirectoryMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/directory`,
      { method: "PUT", body: payload, token },
    );
    return mapDirectory(res.directory);
  },
  addWebsiteDomain: async (
    token: string,
    websiteId: string,
    domain: string,
    port: number,
  ): Promise<WebsiteDomainEntry[]> => {
    const res = await requestJson<BackendDomainMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/domains`,
      { method: "POST", body: { domain, port, wildcard: domain.startsWith("*.") }, token },
    );
    return mapDomains(res.domains);
  },
  removeWebsiteDomains: async (
    token: string,
    websiteId: string,
    entries: Array<Pick<WebsiteDomainEntry, "domain" | "port"> & { id?: string }>,
  ): Promise<WebsiteDomainEntry[]> => {
    if (entries.length === 0) return [];
    let lastDomains: WebsiteDomainEntry[] = [];
    for (const entry of entries) {
      if (!entry.id) {
        throw new ApiClientError(
          `Domain id is unavailable for ${entry.domain}:${entry.port}. Reload the dialog and retry.`,
          400,
        );
      }
      const res = await requestJson<BackendDomainMutationResponse>(
        `/websites/${encodeURIComponent(websiteId)}/domains/${encodeURIComponent(entry.id)}`,
        { method: "DELETE", token },
      );
      lastDomains = mapDomains(res.domains);
    }
    return lastDomains;
  },
  addSiteLimitAccess: async (
    token: string,
    websiteId: string,
    payload: SiteLimitAccessRequest,
  ): Promise<SiteLimitAccessEntry[]> => {
    const res = await requestJson<BackendLimitAccessMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/limit-access`,
      {
        method: "POST",
        body: {
          name: payload.name,
          path: payload.path,
          auth_user: payload.auth_user,
          password: payload.password,
        },
        token,
      },
    );
    return mapLimitAccessRecords(res.entries);
  },
  removeSiteLimitAccess: async (
    token: string,
    websiteId: string,
    entryId: string,
  ): Promise<SiteLimitAccessEntry[]> => {
    const res = await requestJson<BackendLimitAccessMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/limit-access/${encodeURIComponent(entryId)}`,
      { method: "DELETE", token },
    );
    return mapLimitAccessRecords(res.entries);
  },
  saveSiteRewrite: async (
    token: string,
    websiteId: string,
    payload: { rules: string; template?: string },
  ): Promise<SiteRewriteState> => {
    const res = await requestJson<BackendRewriteMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/rewrite`,
      { method: "PUT", body: payload, token },
    );
    return mapRewrite(res.rewrite);
  },
  saveSiteRewriteTemplate: async (
    token: string,
    websiteId: string,
    name: string,
    content: string,
  ): Promise<SiteRewriteTemplate> => {
    const res = await requestJson<BackendRewriteTemplateRecord>(
      `/websites/${encodeURIComponent(websiteId)}/rewrite/templates`,
      { method: "POST", body: { name, content }, token },
    );
    return mapRewriteTemplate(res);
  },
  saveSiteDefaultDocuments: async (
    token: string,
    websiteId: string,
    documents: string[],
  ): Promise<string[]> => {
    const res = await requestJson<BackendDefaultDocumentsMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/default-documents`,
      { method: "PUT", body: { documents }, token },
    );
    return res.documents;
  },
  saveSitePhpVersion: async (
    token: string,
    websiteId: string,
    phpVersion: string | null,
  ): Promise<SitePhpState> => {
    const res = await requestJson<BackendPhpMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/php`,
      { method: "PUT", body: { php_version: phpVersion ?? "none" }, token },
    );
    return mapPhp(res.php);
  },
  saveSiteSessionIsolation: async (
    token: string,
    websiteId: string,
    enabled: boolean,
  ): Promise<SitePhpState> => {
    const res = await requestJson<BackendPhpMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/php`,
      { method: "PUT", body: { session_isolation: enabled }, token },
    );
    return mapPhp(res.php);
  },
  saveSiteWebServer: async (
    token: string,
    websiteId: string,
    webserver: "nginx" | "apache",
  ): Promise<SiteWebServerState> => {
    const res = await requestJson<BackendWebServerMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/webserver`,
      { method: "PUT", body: { webserver }, token },
    );
    return mapWebServer(res.webserver);
  },
  saveSiteSsl: async (
    token: string,
    websiteId: string,
    enabled: boolean,
  ): Promise<SiteSslState> => {
    const res = await requestJson<BackendSslMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/ssl`,
      { method: "PUT", body: { enabled }, token },
    );
    return mapSsl(res.ssl);
  },
  saveSiteGit: async (
    token: string,
    websiteId: string,
    payload: SiteGitUpdateRequest,
  ): Promise<SiteGitSettings> => {
    const res = await requestJson<BackendGitConfigMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/git`,
      {
        method: "PUT",
        body: {
          repo_url: payload.repo_url,
          branch: payload.branch,
          run_composer: payload.run_composer,
        },
        token,
      },
    );
    return mapGit(res.git);
  },
  deploySiteGit: async (
    token: string,
    websiteId: string,
    payload?: Partial<SiteGitUpdateRequest>,
  ): Promise<SiteGitDeployResult> => {
    const res = await requestJson<BackendGitDeployResponse>(
      `/websites/${encodeURIComponent(websiteId)}/git/deploy`,
      {
        method: "POST",
        body: {
          repo_url: payload?.repo_url,
          branch: payload?.branch,
          run_composer: payload?.run_composer,
        },
        token,
      },
    );
    return mapGitDeploy(res);
  },
  saveSiteComposer: async (
    token: string,
    websiteId: string,
    noDev: boolean,
  ): Promise<SiteComposerSettings> => {
    const res = await requestJson<BackendComposerMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/composer`,
      { method: "PUT", body: { no_dev: noDev }, token },
    );
    return mapComposer(res.composer);
  },
  installSiteComposer: async (
    token: string,
    websiteId: string,
    noDev: boolean,
  ): Promise<SiteComposerInstallResult> => {
    const res = await requestJson<BackendComposerMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/composer/install`,
      { method: "POST", body: { no_dev: noDev }, token },
    );
    return mapComposerInstall(res);
  },
  addSiteRedirect: async (
    token: string,
    websiteId: string,
    payload: SiteRedirectRequest,
  ): Promise<SiteRedirectsState> => {
    const base = `/websites/${encodeURIComponent(websiteId)}/redirects`;
    if (payload.kind === "404") {
      const res = await requestJson<BackendRedirectMutationResponse>(`${base}/404`, {
        method: "PUT",
        body: { target: payload.target },
        token,
      });
      return mapRedirects(res.redirects);
    }
    const res = await requestJson<BackendRedirectMutationResponse>(base, {
      method: "POST",
      body: {
        source: payload.source,
        target: payload.target,
        redirect_type: payload.status === 302 ? "302" : "301",
        enabled: true,
      },
      token,
    });
    return mapRedirects(res.redirects);
  },
  removeSiteRedirect: async (
    token: string,
    websiteId: string,
    redirectId: string,
  ): Promise<SiteRedirectsState> => {
    const base = `/websites/${encodeURIComponent(websiteId)}/redirects`;
    if (redirectId === REDIRECT_404_RULE_ID) {
      const res = await requestJson<BackendRedirectMutationResponse>(`${base}/404`, {
        method: "PUT",
        body: { target: "" },
        token,
      });
      return mapRedirects(res.redirects);
    }
    const res = await requestJson<BackendRedirectMutationResponse>(
      `${base}/${encodeURIComponent(redirectId)}`,
      { method: "DELETE", token },
    );
    return mapRedirects(res.redirects);
  },
  addSiteReverseProxy: async (
    token: string,
    websiteId: string,
    payload: SiteReverseProxyRequest,
  ): Promise<SiteReverseProxyRule[]> => {
    const res = await requestJson<BackendReverseProxyMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/reverse-proxies`,
      {
        method: "POST",
        body: {
          name: payload.name,
          proxy_dir: payload.proxy_dir,
          target_url: payload.target_url,
          cache_enabled: payload.cache,
          enabled: true,
        },
        token,
      },
    );
    return mapReverseProxies(res.proxies);
  },
  removeSiteReverseProxy: async (
    token: string,
    websiteId: string,
    proxyId: string,
  ): Promise<SiteReverseProxyRule[]> => {
    const res = await requestJson<BackendReverseProxyMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/reverse-proxies/${encodeURIComponent(proxyId)}`,
      { method: "DELETE", token },
    );
    return mapReverseProxies(res.proxies);
  },
  toggleSiteReverseProxy: async (
    token: string,
    websiteId: string,
    proxyId: string,
    enabled: boolean,
  ): Promise<SiteReverseProxyRule[]> => {
    const res = await requestJson<BackendReverseProxyMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/reverse-proxies/${encodeURIComponent(proxyId)}`,
      { method: "PUT", body: { enabled }, token },
    );
    return mapReverseProxies(res.proxies);
  },
  saveSiteHotlinkProtection: async (
    token: string,
    websiteId: string,
    payload: SiteHotlinkSettings,
  ): Promise<SiteHotlinkSettings> => {
    const res = await requestJson<BackendHotlinkMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/hotlink`,
      { method: "PUT", body: hotlinkToBackend(payload), token },
    );
    return mapHotlink(res.hotlink.hotlink);
  },
  saveSiteMaintenanceMode: async (
    token: string,
    websiteId: string,
    payload: SiteMaintenanceSettings,
  ): Promise<SiteMaintenanceSettings> => {
    const res = await requestJson<BackendMaintenanceMutationResponse>(
      `/websites/${encodeURIComponent(websiteId)}/maintenance`,
      { method: "PUT", body: maintenanceToBackend(payload), token },
    );
    return mapMaintenance(res.maintenance.maintenance);
  },
  getWebsiteLogs: async (
    token: string,
    websiteId: string,
    type: "access" | "error",
    lines: number,
    signal?: AbortSignal,
  ): Promise<SiteLogResponse> => {
    const res = await requestJson<BackendSiteLogsResponse>(
      `/websites/${encodeURIComponent(websiteId)}/logs${buildQuery({ type, lines })}`,
      { token, signal },
    );
    return mapSiteLogs(res);
  },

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
