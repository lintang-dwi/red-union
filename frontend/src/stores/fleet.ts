import { computed, ref } from "vue";
import { defineStore } from "pinia";
import { controlPlaneApi, setUnauthorizedHandler } from "@/services/apiClient";
import type {
  AuditEvent,
  CreateJobRequest,
  CreateJobResponse,
  HealthResponse,
  JobSummary,
  NodeSummary,
  PackageManifest,
  Principal,
  WebsiteRecord,
} from "@/types/api";

const TOKEN_STORAGE_KEY = "red_union_session_token";

export const useFleetStore = defineStore("fleet", () => {
  const health = ref<HealthResponse | null>(null);
  const nodes = ref<NodeSummary[]>([]);
  const jobs = ref<JobSummary[]>([]);
  const manifests = ref<PackageManifest[]>([]);
  const websites = ref<WebsiteRecord[]>([]);
  const auditEvents = ref<AuditEvent[]>([]);
  const selectedNodeId = ref<string>("all");
  const loading = ref<boolean>(false);
  const error = ref<string | null>(null);
  const sseConnected = ref<boolean>(false);
  const needsSetup = ref<boolean>(false);

  const authToken = ref<string | null>(
    typeof window !== "undefined" ? window.localStorage.getItem(TOKEN_STORAGE_KEY) : null,
  );
  const currentUser = ref<Principal | null>(null);

  let eventSource: { close: () => void } | null = null;

  const selectedNode = computed<NodeSummary | null>(() => {
    if (selectedNodeId.value === "all") return null;
    return nodes.value.find((n) => n.id === selectedNodeId.value) ?? null;
  });

  const targetNodeForAction = computed<NodeSummary | null>(() => {
    if (selectedNode.value) return selectedNode.value;
    return nodes.value.find((n) => n.role === "master") ?? nodes.value[0] ?? null;
  });

  const filteredJobs = computed<JobSummary[]>(() => {
    if (selectedNodeId.value === "all") return jobs.value;
    return jobs.value.filter((j) => j.node_id === selectedNodeId.value);
  });

  const onlineNodesCount = computed(
    () => nodes.value.filter((n) => n.status === "online").length,
  );

  const activeJobsCount = computed(
    () =>
      filteredJobs.value.filter((j) =>
        ["queued", "dispatched", "running", "waiting_retry"].includes(j.state),
      ).length,
  );

  async function refreshAll(): Promise<void> {
    loading.value = true;
    error.value = null;

    try {
      const [healthRes, setupRes] = await Promise.all([
        controlPlaneApi.getHealth(),
        controlPlaneApi.getSetupStatus(),
      ]);
      health.value = healthRes;
      needsSetup.value = Boolean(setupRes.needs_setup);

      if (!authToken.value) {
        currentUser.value = null;
        nodes.value = [];
        jobs.value = [];
        manifests.value = [];
        websites.value = [];
        auditEvents.value = [];
        return;
      }

      const token = authToken.value;
      try {
        currentUser.value = await controlPlaneApi.me(token);
      } catch {
        logout();
        return;
      }

      const [nodesRes, jobsRes, manifestsRes, websitesRes] = await Promise.all([
        controlPlaneApi.listNodes(token),
        controlPlaneApi.listJobs(token, 50),
        controlPlaneApi.listManifests(token),
        controlPlaneApi.listWebsites(token),
      ]);
      nodes.value = nodesRes.nodes;
      jobs.value = jobsRes.jobs;
      manifests.value = manifestsRes.manifests;
      websites.value = websitesRes.websites;
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : "Unable to reach the Red Union Control Plane API.";
    } finally {
      loading.value = false;
    }
  }

  async function completeSession(token: string, user: Principal): Promise<void> {
    authToken.value = token;
    currentUser.value = user;
    needsSetup.value = false;
    window.localStorage.setItem(TOKEN_STORAGE_KEY, token);
    await refreshAll();
    connectJobStream();
  }

  async function login(username: string, password: string): Promise<void> {
    const res = await controlPlaneApi.login(username, password);
    await completeSession(res.token, res.user);
  }

  async function initializeSetup(username: string, password: string): Promise<void> {
    const res = await controlPlaneApi.initializeSetup(username, password);
    await completeSession(res.token, res.user);
  }

  function logout(): void {
    authToken.value = null;
    currentUser.value = null;
    nodes.value = [];
    jobs.value = [];
    manifests.value = [];
    websites.value = [];
    auditEvents.value = [];
    disconnectJobStream();
    window.localStorage.removeItem(TOKEN_STORAGE_KEY);
  }

  setUnauthorizedHandler(() => {
    logout();
  });

  async function dispatchJob(req: CreateJobRequest): Promise<CreateJobResponse> {
    if (!authToken.value) {
      throw new Error("Sign in as an Operator or Admin in Settings before dispatching jobs.");
    }
    const res = await controlPlaneApi.createJob(authToken.value, req);
    const existingIdx = jobs.value.findIndex((j) => j.id === res.job.id);
    if (existingIdx >= 0) {
      jobs.value[existingIdx] = res.job;
    } else {
      jobs.value.unshift(res.job);
    }
    return res;
  }

  async function loadAuditEvents(): Promise<void> {
    if (!authToken.value) return;
    const res = await controlPlaneApi.listAuditEvents(authToken.value, 50);
    auditEvents.value = res.events;
  }

  function connectJobStream(): void {
    if (eventSource || !authToken.value) return;
    eventSource = controlPlaneApi.subscribeJobsStream(
      (ev) => {
        const idx = jobs.value.findIndex((j) => j.id === ev.job_id);
        if (idx >= 0) {
          jobs.value[idx] = {
            ...jobs.value[idx],
            state: ev.state,
            error_summary: ev.error_summary,
          };
        } else {
          void refreshAll();
        }
      },
      (connected) => {
        sseConnected.value = connected;
      },
      authToken.value,
    );
  }

  function disconnectJobStream(): void {
    if (eventSource) {
      eventSource.close();
      eventSource = null;
      sseConnected.value = false;
    }
  }

  return {
    health,
    nodes,
    jobs,
    manifests,
    websites,
    auditEvents,
    selectedNodeId,
    selectedNode,
    targetNodeForAction,
    filteredJobs,
    onlineNodesCount,
    activeJobsCount,
    loading,
    error,
    sseConnected,
    needsSetup,
    authToken,
    currentUser,
    refreshAll,
    login,
    initializeSetup,
    logout,
    dispatchJob,
    loadAuditEvents,
    connectJobStream,
    disconnectJobStream,
  };
});
