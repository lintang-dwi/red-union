import { computed, inject, ref, type ComputedRef, type InjectionKey } from "vue";
import { ApiClientError, controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type {
  SiteComposerInstallResult,
  SiteDirectoryUpdateRequest,
  SiteGitDeployResult,
  SiteHotlinkSettings,
  SiteLimitAccessRequest,
  SiteLogResponse,
  SiteMaintenanceSettings,
  SitePhpState,
  SiteRedirectRequest,
  SiteRedirectsState,
  SiteReverseProxyRequest,
  SiteRewriteState,
  SiteSslState,
  SiteWebServerState,
  SiteSettings,
  WebsiteDomainEntry,
  WebsiteRecord,
} from "@/types/api";
import {
  buildFallbackSiteSettings,
  describeSiteError,
  type ParsedDomain,
} from "./siteModify";

export interface SiteFeedback {
  kind: "success" | "error";
  message: string;
}

export function useSiteSettings(getSite: () => WebsiteRecord) {
  const fleet = useFleetStore();
  const settings = ref<SiteSettings | null>(null);
  const loading = ref(false);
  const pendingAction = ref<string | null>(null);
  const feedback = ref<SiteFeedback | null>(null);
  const fallbackNotice = ref<string | null>(null);
  const usingFallback = ref(false);
  const dirty = ref(false);

  const site = computed(getSite);
  const busy = computed(() => pendingAction.value !== null);

  function notify(kind: SiteFeedback["kind"], message: string): void {
    feedback.value = { kind, message };
  }

  function clearFeedback(): void {
    feedback.value = null;
  }

  async function load(): Promise<void> {
    loading.value = true;
    clearFeedback();
    fallbackNotice.value = null;
    usingFallback.value = false;
    const token = fleet.authToken;
    if (!token) {
      settings.value = buildFallbackSiteSettings(site.value);
      usingFallback.value = true;
      fallbackNotice.value =
        "You are not signed in. Values are derived from the site record; saving changes requires an Operator or Admin session.";
      loading.value = false;
      return;
    }
    try {
      settings.value = await controlPlaneApi.getWebsiteSettings(token, site.value.id);
    } catch (err) {
      settings.value = buildFallbackSiteSettings(site.value);
      usingFallback.value = true;
      const detail = describeSiteError(err, "Unable to load full site settings.");
      fallbackNotice.value = `Full site settings could not be loaded from the backend, so values below are derived from the saved site record. Saving attempts the real endpoint and reports any failure. (${detail})`;
    } finally {
      loading.value = false;
    }
  }

  async function commit<T>(
    label: string,
    request: (token: string, websiteId: string) => Promise<T>,
    apply: (current: SiteSettings, result: T) => SiteSettings,
    successMessage?: (result: T) => string,
  ): Promise<boolean> {
    const token = fleet.authToken;
    if (!token) {
      notify("error", "Sign in as Operator or Admin in Settings to save changes.");
      return false;
    }
    const current = settings.value ?? buildFallbackSiteSettings(site.value);
    pendingAction.value = label;
    clearFeedback();
    try {
      const res = await request(token, site.value.id);
      settings.value = apply(current, res);
      dirty.value = true;
      usingFallback.value = false;
      fallbackNotice.value = null;
      notify("success", successMessage ? successMessage(res) : `${label} saved.`);
      return true;
    } catch (err) {
      notify("error", describeSiteError(err, `${label} failed.`));
      return false;
    } finally {
      pendingAction.value = null;
    }
  }

  async function addDomains(entries: ParsedDomain[]): Promise<boolean> {
    if (entries.length === 0) return false;
    for (const entry of entries) {
      const ok = await commit(
        `Add domain ${entry.domain}:${entry.port}`,
        (token, id) => controlPlaneApi.addWebsiteDomain(token, id, entry.domain, entry.port),
        (cur, domains: WebsiteDomainEntry[]) => ({ ...cur, domains }),
      );
      if (!ok) return false;
    }
    if (entries.length > 1) {
      notify("success", `${entries.length} domains added.`);
    }
    return true;
  }

  async function removeDomains(entries: WebsiteDomainEntry[]): Promise<boolean> {
    if (entries.length === 0) return false;
    const label =
      entries.length === 1
        ? `Delete domain ${entries[0].domain}:${entries[0].port}`
        : `Delete ${entries.length} domains`;
    return commit(
      label,
      (token, id) => controlPlaneApi.removeWebsiteDomains(token, id, entries),
      (cur, domains: WebsiteDomainEntry[]) => ({ ...cur, domains }),
    );
  }

  async function updateDirectory(patch: SiteDirectoryUpdateRequest, label: string): Promise<boolean> {
    return commit(
      label,
      (token, id) => controlPlaneApi.updateWebsiteDirectory(token, id, patch),
      (cur, directory) => ({ ...cur, directory }),
    );
  }

  async function addLimitAccess(payload: SiteLimitAccessRequest): Promise<boolean> {
    return commit(
      "Limit access",
      (token, id) => controlPlaneApi.addSiteLimitAccess(token, id, payload),
      (cur, limitAccess) => ({ ...cur, limit_access: limitAccess }),
    );
  }

  async function removeLimitAccess(entryId: string): Promise<boolean> {
    return commit(
      "Remove access rule",
      (token, id) => controlPlaneApi.removeSiteLimitAccess(token, id, entryId),
      (cur, limitAccess) => ({ ...cur, limit_access: limitAccess }),
    );
  }

  async function saveRewrite(content: string, templateName?: string): Promise<boolean> {
    return commit(
      "URL rewrite",
      (token, id) =>
        controlPlaneApi.saveSiteRewrite(token, id, {
          rules: content,
          template: templateName || undefined,
        }),
      (cur, res: SiteRewriteState) => ({
        ...cur,
        url_rewrite: res.rules,
        url_rewrite_template: res.template,
        url_rewrite_templates: res.templates,
      }),
    );
  }

  async function saveRewriteTemplate(name: string, content: string): Promise<boolean> {
    return commit(
      `Save template ${name}`,
      (token, id) => controlPlaneApi.saveSiteRewriteTemplate(token, id, name, content),
      (cur, saved) => {
        const exists = cur.url_rewrite_templates.some((t) => t.name === saved.name);
        const templates = exists
          ? cur.url_rewrite_templates.map((t) => (t.name === saved.name ? saved : t))
          : [...cur.url_rewrite_templates, saved];
        return { ...cur, url_rewrite_templates: templates };
      },
      (saved) => `Rewrite template "${saved.name}" saved.`,
    );
  }

  async function saveDefaultDocuments(documents: string[]): Promise<boolean> {
    return commit(
      "Default document",
      (token, id) => controlPlaneApi.saveSiteDefaultDocuments(token, id, documents),
      (cur, saved) => ({ ...cur, default_documents: Array.isArray(saved) ? saved : documents }),
    );
  }

  function applyPhp(current: SiteSettings, state: SitePhpState): SiteSettings {
    return {
      ...current,
      php_version: state.php_version,
      fpm_socket: state.fpm_socket,
      session_isolation: state.session_isolation,
      available_php_versions: state.available_php_versions,
    };
  }

  async function savePhpVersion(phpVersion: string | null): Promise<boolean> {
    return commit(
      "PHP version",
      (token, id) => controlPlaneApi.saveSitePhpVersion(token, id, phpVersion),
      applyPhp,
    );
  }

  async function saveSessionIsolation(enabled: boolean): Promise<boolean> {
    return commit(
      "Session isolation",
      (token, id) => controlPlaneApi.saveSiteSessionIsolation(token, id, enabled),
      applyPhp,
    );
  }

  async function saveWebServer(webserver: "nginx" | "apache"): Promise<boolean> {
    return commit(
      "Web server",
      (token, id) => controlPlaneApi.saveSiteWebServer(token, id, webserver),
      (cur, state: SiteWebServerState) => ({
        ...cur,
        webserver: state.webserver,
        available_webservers: state.available_webservers,
      }),
    );
  }

  function applySsl(current: SiteSettings, state: SiteSslState): SiteSettings {
    return {
      ...current,
      ssl_enabled: state.enabled,
      ssl_status: state.status,
      ssl_certificate_path: state.certificate_path,
      ssl_key_path: state.key_path,
      ssl_issuer: state.issuer,
      ssl_note: state.note,
      ssl_certificate_present:
        state.certificate_present ?? (Boolean(state.certificate_path) || state.enabled),
      ssl_not_before: state.not_before ?? null,
      ssl_not_after: state.not_after ?? null,
      ssl_days_remaining: state.days_remaining ?? null,
      ssl_covered_domains: state.covered_domains ?? [],
      ssl_renewable: state.renewable ?? state.enabled,
    };
  }

  async function saveSslEnabled(enabled: boolean): Promise<boolean> {
    return commit(
      enabled ? "Enable SSL" : "Disable SSL",
      (token, id) => controlPlaneApi.saveSiteSsl(token, id, enabled),
      applySsl,
    );
  }

  async function refreshSsl(): Promise<void> {
    const token = fleet.authToken;
    if (!token) return;
    try {
      const fresh = await controlPlaneApi.getWebsiteSettings(token, site.value.id);
      settings.value = fresh;
    } catch {
      // Non-fatal: keep current settings if the refresh fails.
    }
  }

  function summarizeRenewResult(res: {
    id?: string;
    job_id?: string | null;
    queued?: boolean;
    summary?: string | null;
  }): string {
    const jobId = res.id || res.job_id || "";
    if (jobId) return `SSL renewal queued (job ${jobId}).`;
    if (res.summary) return `SSL renewal requested: ${res.summary}`;
    if (res.queued) return "SSL renewal queued.";
    return "SSL renewal requested.";
  }

  async function issueLetsEncrypt(email: string, domains?: string[]): Promise<boolean> {
    const token = fleet.authToken;
    if (!token) {
      notify("error", "Sign in as Operator or Admin in Settings to issue SSL.");
      return false;
    }
    pendingAction.value = "Apply Let's Encrypt";
    clearFeedback();
    try {
      const job = await controlPlaneApi.issueWebsiteSsl(token, site.value.id, email, domains);
      dirty.value = true;
      await refreshSsl();
      notify(
        "success",
        job && job.id
          ? `Queued Let's Encrypt SSL issuance (job ${job.id}). Certificate status refreshes when the job completes.`
          : "Let's Encrypt SSL issuance queued. Certificate status refreshes when the job completes.",
      );
      return true;
    } catch (err) {
      notify("error", describeSiteError(err, "Applying Let's Encrypt SSL failed."));
      return false;
    } finally {
      pendingAction.value = null;
    }
  }

  async function renewSsl(): Promise<boolean> {
    const token = fleet.authToken;
    if (!token) {
      notify("error", "Sign in as Operator or Admin in Settings to renew SSL.");
      return false;
    }
    pendingAction.value = "Renew SSL";
    clearFeedback();
    try {
      try {
        const res = await controlPlaneApi.renewWebsiteSsl(token, site.value.id);
        dirty.value = true;
        await refreshSsl();
        notify("success", summarizeRenewResult(res));
      } catch (err) {
        if (err instanceof ApiClientError && (err.status === 404 || err.status === 405)) {
          const res = await fleet.dispatchJob({
            node_id: site.value.node_id,
            operation: "website.renew_ssl",
            parameters: { domain: site.value.domain },
          });
          dirty.value = true;
          await refreshSsl();
          notify("success", `Queued SSL renewal (job ${res.job.id}).`);
        } else {
          throw err;
        }
      }
      return true;
    } catch (err) {
      notify("error", describeSiteError(err, "Renewing SSL failed."));
      return false;
    } finally {
      pendingAction.value = null;
    }
  }

  async function saveGit(
    repoUrl: string,
    branch: string,
    runComposer = false,
  ): Promise<boolean> {
    return commit(
      "Git repository",
      async (token, id) => {
        await controlPlaneApi.saveSiteGit(token, id, {
          repo_url: repoUrl,
          branch,
          run_composer: runComposer,
        });
        return controlPlaneApi.deploySiteGit(token, id, {
          repo_url: repoUrl,
          branch,
          run_composer: runComposer,
        });
      },
      (cur, res: SiteGitDeployResult) => ({ ...cur, git: res.git }),
      (res) =>
        res.operation_summary
          ? `Git repository saved and deployed: ${res.operation_summary}`
          : "Git repository saved and deployed.",
    );
  }

  async function deployGit(
    repoUrl?: string,
    branch?: string,
    runComposer?: boolean,
  ): Promise<boolean> {
    return commit(
      "Git deploy",
      (token, id) =>
        controlPlaneApi.deploySiteGit(token, id, {
          repo_url: repoUrl,
          branch,
          run_composer: runComposer,
        }),
      (cur, res: SiteGitDeployResult) => ({ ...cur, git: res.git }),
      (res) =>
        res.operation_summary
          ? `Git deployment completed: ${res.operation_summary}`
          : "Git deployment completed.",
    );
  }

  async function installComposer(noDev: boolean): Promise<boolean> {
    return commit(
      "Composer install",
      (token, id) => controlPlaneApi.installSiteComposer(token, id, noDev),
      (cur, res: SiteComposerInstallResult) => ({ ...cur, composer: res.composer }),
      (res) =>
        res.operation_summary
          ? `Composer install completed: ${res.operation_summary}`
          : "Composer install completed.",
    );
  }

  function applyRedirects(current: SiteSettings, res: SiteRedirectsState): SiteSettings {
    return {
      ...current,
      redirects: res.redirects,
      redirect_404: res.redirect_404 ?? "",
    };
  }

  async function addRedirect(payload: SiteRedirectRequest): Promise<boolean> {
    return commit(
      "Add redirect",
      (token, id) => controlPlaneApi.addSiteRedirect(token, id, payload),
      applyRedirects,
    );
  }

  async function removeRedirect(redirectId: string): Promise<boolean> {
    return commit(
      "Delete redirect",
      (token, id) => controlPlaneApi.removeSiteRedirect(token, id, redirectId),
      applyRedirects,
    );
  }

  async function addReverseProxy(payload: SiteReverseProxyRequest): Promise<boolean> {
    return commit(
      "Add reverse proxy",
      (token, id) => controlPlaneApi.addSiteReverseProxy(token, id, payload),
      (cur, proxies) => ({ ...cur, reverse_proxies: proxies }),
    );
  }

  async function removeReverseProxy(proxyId: string): Promise<boolean> {
    return commit(
      "Delete reverse proxy",
      (token, id) => controlPlaneApi.removeSiteReverseProxy(token, id, proxyId),
      (cur, proxies) => ({ ...cur, reverse_proxies: proxies }),
    );
  }

  async function toggleReverseProxy(proxyId: string, enabled: boolean): Promise<boolean> {
    return commit(
      enabled ? "Enable reverse proxy" : "Disable reverse proxy",
      (token, id) => controlPlaneApi.toggleSiteReverseProxy(token, id, proxyId, enabled),
      (cur, proxies) => ({ ...cur, reverse_proxies: proxies }),
    );
  }

  async function saveHotlink(payload: SiteHotlinkSettings): Promise<boolean> {
    return commit(
      "Hotlink protection",
      (token, id) => controlPlaneApi.saveSiteHotlinkProtection(token, id, payload),
      (cur, hotlink) => ({ ...cur, hotlink }),
    );
  }

  async function saveMaintenance(payload: SiteMaintenanceSettings): Promise<boolean> {
    return commit(
      payload.enabled ? "Enable maintenance mode" : "Disable maintenance mode",
      (token, id) => controlPlaneApi.saveSiteMaintenanceMode(token, id, payload),
      (cur, maintenance) => ({ ...cur, maintenance }),
    );
  }

  async function fetchLogs(
    type: "access" | "error",
    lines: number,
  ): Promise<{ ok: true; data: SiteLogResponse } | { ok: false; message: string }> {
    const token = fleet.authToken;
    if (!token) {
      return { ok: false, message: "Sign in as Operator or Admin in Settings to read logs." };
    }
    try {
      const data = await controlPlaneApi.getWebsiteLogs(token, site.value.id, type, lines);
      return { ok: true, data };
    } catch (err) {
      return { ok: false, message: describeSiteError(err, "Unable to load site logs.") };
    }
  }

  return {
    site,
    settings,
    loading,
    pendingAction,
    busy,
    feedback,
    fallbackNotice,
    usingFallback,
    dirty,
    load,
    notify,
    clearFeedback,
    addDomains,
    removeDomains,
    updateDirectory,
    addLimitAccess,
    removeLimitAccess,
    saveRewrite,
    saveRewriteTemplate,
    saveDefaultDocuments,
    savePhpVersion,
    saveSessionIsolation,
    saveWebServer,
    saveSslEnabled,
    issueLetsEncrypt,
    renewSsl,
    saveGit,
    deployGit,
    installComposer,
    addRedirect,
    removeRedirect,
    addReverseProxy,
    removeReverseProxy,
    toggleReverseProxy,
    saveHotlink,
    saveMaintenance,
    fetchLogs,
  };
}

export type SiteSettingsContext = ReturnType<typeof useSiteSettings>;

export const SITE_SETTINGS_KEY: InjectionKey<SiteSettingsContext> = Symbol("site-settings");

export function useSiteSettingsContext(): SiteSettingsContext {
  const ctx = inject(SITE_SETTINGS_KEY);
  if (!ctx) throw new Error("Site settings context is not provided.");
  return ctx;
}

export const SITE_PHP_VERSIONS_KEY: InjectionKey<ComputedRef<string[]>> = Symbol("site-php-versions");

export function useSitePhpVersions(): ComputedRef<string[]> {
  return inject(
    SITE_PHP_VERSIONS_KEY,
    computed(() => [] as string[]),
  );
}
