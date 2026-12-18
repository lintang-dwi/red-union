<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";

type ProjectTab = "php" | "nodejs" | "proxy" | "go" | "python" | "all";

const fleet = useFleetStore();
const activeTab = ref<ProjectTab>("php");
const searchQuery = ref("");
const categoryFilter = ref("all");
const showAddModal = ref(false);

const domain = ref("");
const siteSlug = ref("");
const description = ref("");
const websitePath = ref("/opt/red-union/wwwroot");
const applySsl = ref(false);
const ftpOption = ref("none");
const dbOption = ref("none");
const siteCategory = ref("default");
const addModalTab = ref<"create" | "oneclick" | "git" | "batch" | "backup">("create");
const webserver = ref<"nginx" | "apache">("nginx");
const installedPhpVersions = ref<string[]>([]);
const phpVersion = ref("none");

onMounted(async () => {
  if (!fleet.authToken) return;
  try {
    const data = await controlPlaneApi.getInstalledSoftware(
      fleet.authToken,
      fleet.targetNodeForAction?.id,
    );
    installedPhpVersions.value = data.installed_php_versions;
    if (data.installed_php_versions.length > 0) {
      phpVersion.value = data.installed_php_versions[data.installed_php_versions.length - 1];
    }
  } catch {
    // Leave default PHP version selector when inspection is unavailable.
  }
});
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);
const busy = ref(false);

const vhostSite = ref<{ slug: string; domain: string } | null>(null);
const vhostEngine = ref<"nginx" | "apache" | "rewrite">("nginx");
const vhostContent = ref("");

const aliasSite = ref<{ slug: string; domain: string } | null>(null);
const aliasDomainInput = ref("");

const logsSite = ref<{ slug: string; domain: string } | null>(null);
const logsType = ref<"access" | "error">("access");
const logsLines = ref<string[]>([]);
const logsTruncated = ref(false);
const logsLoading = ref(false);
const logsError = ref<string | null>(null);

const deleteSite = ref<{ slug: string; domain: string; webserver: string } | null>(null);

async function openVhostEditor(slug: string, domainName: string): Promise<void> {
  vhostSite.value = { slug, domain: domainName };
  await loadVhostContent();
}

async function loadVhostContent(): Promise<void> {
  if (!vhostSite.value) return;
  try {
    const res = await fetch(
      `/api/v1/websites/${encodeURIComponent(vhostSite.value.slug)}/vhost?engine=${vhostEngine.value}`,
    );
    if (!res.ok) return;
    const data = (await res.json()) as { content?: string };
    vhostContent.value = data.content ?? "";
  } catch {
    // Ignore transient errors.
  }
}

async function saveVhostContent(): Promise<void> {
  if (!vhostSite.value) return;
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fetch(
      `/api/v1/websites/${encodeURIComponent(vhostSite.value.slug)}/vhost`,
      {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ engine: vhostEngine.value, content: vhostContent.value }),
      },
    );
    if (!res.ok) {
      const err = (await res.json()) as { error?: string };
      errorMsg.value = err.error ?? "Vhost validation failed (rolled back).";
      return;
    }
    feedback.value = `Saved ${vhostEngine.value} config for ${vhostSite.value.domain}.`;
    vhostSite.value = null;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to save vhost.";
  }
}

async function openLogsModal(slug: string, domainName: string): Promise<void> {
  logsSite.value = { slug, domain: domainName };
  await loadWebsiteLogs();
}

async function loadWebsiteLogs(): Promise<void> {
  if (!logsSite.value) return;
  const targetSlug = logsSite.value.slug;
  logsLoading.value = true;
  logsError.value = null;
  try {
    const res = await fetch(
      `/api/v1/websites/${encodeURIComponent(targetSlug)}/logs?type=${logsType.value}&limit=100`,
      {
        headers: fleet.authToken ? { Authorization: `Bearer ${fleet.authToken}` } : {},
      },
    );
    if (logsSite.value?.slug !== targetSlug) return;
    if (!res.ok) {
      logsError.value = `Failed to load logs (HTTP ${res.status}).`;
      logsLines.value = [];
      return;
    }
    const data = (await res.json()) as { lines?: string[]; truncated?: boolean };
    logsLines.value = data.lines ?? [];
    logsTruncated.value = Boolean(data.truncated);
  } catch (err) {
    logsError.value = err instanceof Error ? err.message : "Failed to load logs.";
  } finally {
    logsLoading.value = false;
  }
}

async function submitAlias(op: "website.alias_add" | "website.alias_remove"): Promise<void> {
  if (!aliasSite.value || !aliasDomainInput.value.trim()) return;
  await runSiteAction(op, {
    site_slug: aliasSite.value.slug,
    alias_domain: aliasDomainInput.value.trim().toLowerCase(),
  });
  aliasDomainInput.value = "";
  aliasSite.value = null;
}

async function confirmDeleteWebsite(): Promise<void> {
  if (!deleteSite.value) return;
  await runSiteAction("website.remove", {
    site_slug: deleteSite.value.slug,
    domain: deleteSite.value.domain,
    webserver: deleteSite.value.webserver,
  });
  deleteSite.value = null;
  await fleet.refreshAll();
}

const projectTabs: Array<{ id: ProjectTab; label: string }> = [
  { id: "php", label: "PHP Project" },
  { id: "nodejs", label: "Node.js Project" },
  { id: "proxy", label: "Proxy Project" },
  { id: "go", label: "Go Project" },
  { id: "python", label: "Python Project" },
  { id: "all", label: "All Projects" },
];

const visibleWebsites = computed(() => {
  let list =
    fleet.selectedNodeId === "all"
      ? fleet.websites
      : fleet.websites.filter((w) => w.node_id === fleet.selectedNodeId);

  if (activeTab.value === "php") {
    list = list.filter((w) => Boolean(w.php_version));
  }

  const q = searchQuery.value.trim().toLowerCase();
  if (q) {
    list = list.filter(
      (w) =>
        w.domain.toLowerCase().includes(q) ||
        w.site_slug.toLowerCase().includes(q) ||
        w.document_root.toLowerCase().includes(q),
    );
  }
  return list;
});

async function submitCreateWebsite(): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node available.";
    return;
  }
  if (!fleet.authToken) {
    errorMsg.value = "Sign in as Operator or Admin in Settings before provisioning websites.";
    return;
  }

  busy.value = true;
  feedback.value = null;
  errorMsg.value = null;

  try {
    const res = await controlPlaneApi.createWebsite(fleet.authToken, {
      node_id: target.id,
      domain: domain.value.trim().toLowerCase(),
      site_slug: siteSlug.value.trim().toLowerCase(),
      webserver: webserver.value,
      php_version: phpVersion.value === "none" ? null : phpVersion.value,
    });
    feedback.value = `Provisioning ${res.website.domain} (user: ${res.website.linux_user}, job: ${res.job.id}) on ${target.hostname}.`;
    domain.value = "";
    siteSlug.value = "";
    showAddModal.value = false;
    await fleet.refreshAll();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to provision website.";
  } finally {
    busy.value = false;
  }
}

async function runSiteAction(operation: string, parameters: Record<string, unknown>): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node available.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation,
      parameters,
    });
    feedback.value = `Queued ${operation} (job ${res.job.id}) on ${target.hostname}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch website job.";
  }
}
</script>

<template>
  <section class="ru-page">
    <nav class="ru-project-tabs" aria-label="Website project types">
      <button
        v-for="tab in projectTabs"
        :key="tab.id"
        type="button"
        class="ru-project-tab"
        :class="{ 'ru-project-tab--active': activeTab === tab.id }"
        @click="activeTab = tab.id"
      >
        {{ tab.label }}
      </button>
    </nav>

    <div class="ru-toolbar">
      <div class="ru-row-actions">
        <button type="button" class="ru-btn ru-btn--primary" @click="showAddModal = true">
          + Add site
        </button>
        <button type="button" class="ru-btn ru-btn--secondary" @click="fleet.refreshAll()">
          Advanced Setup
        </button>
        <span class="ru-badge ru-badge--healthy">
          <span class="ru-badge__dot" aria-hidden="true" />
          Nginx
        </span>
      </div>

      <div class="ru-row-actions">
        <select v-model="categoryFilter" class="ru-select" aria-label="Category filter">
          <option value="all">All categories</option>
          <option value="php">PHP Sites</option>
          <option value="static">Static Sites</option>
        </select>
        <input
          v-model="searchQuery"
          type="text"
          class="ru-input"
          placeholder="Domain or Remarks"
        />
      </div>
    </div>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div v-if="visibleWebsites.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No websites found</p>
      <p class="ru-state-box__desc">
        Click <strong>+ Add site</strong> to provision an isolated website with dedicated Linux user and PHP-FPM pool.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Site name</th>
            <th>Status</th>
            <th>Backup / Restore</th>
            <th>Quick action</th>
            <th>Expiration</th>
            <th>SSL</th>
            <th>Requests</th>
            <th>Operate</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="site in visibleWebsites" :key="site.id">
            <td>
              <div class="ru-site-name">{{ site.domain }}</div>
              <div class="ru-mono ru-site-meta">{{ site.document_root }}</div>
            </td>
            <td>
              <span
                class="ru-badge"
                :class="site.status === 'active' ? 'ru-badge--healthy' : 'ru-badge--warning'"
              >
                <span class="ru-badge__dot" aria-hidden="true" />
                {{ site.status }}
              </span>
            </td>
            <td class="ru-site-meta">0 Backup</td>
            <td class="ru-mono">{{ site.php_version ?? "Static" }}</td>
            <td class="ru-site-meta">Perpetual</td>
            <td>
              <span class="ru-badge" :class="site.ssl_enabled ? 'ru-badge--healthy' : ''">
                {{ site.ssl_enabled ? "Active" : "Not Set" }}
              </span>
            </td>
            <td class="ru-mono">0</td>
            <td>
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="openVhostEditor(site.site_slug, site.domain)"
                >
                  Conf
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="openLogsModal(site.site_slug, site.domain)"
                >
                  Logs
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="aliasSite = { slug: site.site_slug, domain: site.domain }"
                >
                  Alias
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="runSiteAction(site.status === 'suspended' ? 'website.unsuspend' : 'website.suspend', { site_slug: site.site_slug, domain: site.domain })"
                >
                  {{ site.status === "suspended" ? "Unsuspend" : "Suspend" }}
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="deleteSite = { slug: site.site_slug, domain: site.domain, webserver: site.webserver }"
                >
                  Delete
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="runSiteAction('site.backup', { site_slug: site.site_slug })"
                >
                  Backup
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--dark"
                  @click="runSiteAction('site.issue_ssl', { site_slug: site.site_slug, domain: site.domain, email: 'admin@' + site.domain })"
                >
                  SSL
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div
      v-if="showAddModal"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Add site"
      @click.self="showAddModal = false"
    >
      <div class="ru-surface ru-modal ru-modal--wide">
        <header class="ru-modal__header">
          <strong>Add site - Support batch site building</strong>
          <button type="button" class="ru-btn ru-btn--secondary" @click="showAddModal = false">
            Close
          </button>
        </header>
        <nav class="ru-project-tabs ru-modal__tabs" aria-label="Add site modes">
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': addModalTab === 'create' }"
            @click="addModalTab = 'create'"
          >
            Create site
          </button>
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': addModalTab === 'oneclick' }"
            @click="addModalTab = 'oneclick'"
          >
            One-click Deploy
          </button>
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': addModalTab === 'git' }"
            @click="addModalTab = 'git'"
          >
            Create for Git
          </button>
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': addModalTab === 'batch' }"
            @click="addModalTab = 'batch'"
          >
            Batch create
          </button>
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': addModalTab === 'backup' }"
            @click="addModalTab = 'backup'"
          >
            Create from backup
          </button>
        </nav>
        <form class="ru-modal__body" @submit.prevent="submitCreateWebsite">
          <div class="ru-kv-grid">
            <label class="ru-kv-label">Domain name</label>
            <div class="ru-field-col">
              <textarea
                v-model="domain"
                rows="3"
                class="ru-input"
                placeholder="A domain per line, the default port is 80"
                required
              />
              <label class="ru-checkbox-row">
                <input v-model="applySsl" type="checkbox" />
                <span>Apply for SSL</span>
              </label>
            </div>
            <label class="ru-kv-label">Site Slug</label>
            <input v-model="siteSlug" type="text" class="ru-input" placeholder="example" required />
            <label class="ru-kv-label">Description</label>
            <input v-model="description" type="text" class="ru-input" placeholder="Please Input" />
            <label class="ru-kv-label">Website Path</label>
            <input v-model="websitePath" type="text" class="ru-input ru-mono" />
            <label class="ru-kv-label">FTP</label>
            <select v-model="ftpOption" class="ru-select">
              <option value="none">Not create</option>
              <option value="create">Create</option>
            </select>
            <label class="ru-kv-label">Database</label>
            <select v-model="dbOption" class="ru-select">
              <option value="none">Not create</option>
              <option value="mysql">MySQL</option>
              <option value="mariadb">MariaDB</option>
            </select>
            <label class="ru-kv-label">PHP version</label>
            <select v-model="phpVersion" class="ru-select">
              <option v-for="ver in installedPhpVersions" :key="ver" :value="ver">
                PHP-{{ ver }}
              </option>
              <option value="none">Static (No PHP)</option>
            </select>
            <label class="ru-kv-label">Site category</label>
            <select v-model="siteCategory" class="ru-select">
              <option value="default">Default category</option>
            </select>
          </div>
          <div class="ru-row-actions ru-modal__footer">
            <button type="button" class="ru-btn ru-btn--secondary" @click="showAddModal = false">
              Cancel
            </button>
            <button type="submit" class="ru-btn ru-btn--primary" :disabled="busy">
              {{ busy ? "Provisioning..." : "Confirm" }}
            </button>
          </div>
        </form>
      </div>
    </div>

    <div
      v-if="vhostSite"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Vhost & Rewrite Editor"
      @click.self="vhostSite = null"
    >
      <div class="ru-surface ru-modal ru-modal--wide">
        <header class="ru-modal__header">
          <strong>{{ vhostSite.domain }} — Vhost &amp; Rewrite</strong>
          <button type="button" class="ru-btn ru-btn--secondary" @click="vhostSite = null">
            Close
          </button>
        </header>
        <nav class="ru-project-tabs ru-modal__tabs">
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': vhostEngine === 'nginx' }"
            @click="vhostEngine = 'nginx'; loadVhostContent()"
          >
            Nginx Vhost
          </button>
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': vhostEngine === 'apache' }"
            @click="vhostEngine = 'apache'; loadVhostContent()"
          >
            Apache Vhost
          </button>
          <button
            type="button"
            class="ru-project-tab"
            :class="{ 'ru-project-tab--active': vhostEngine === 'rewrite' }"
            @click="vhostEngine = 'rewrite'; loadVhostContent()"
          >
            Rewrite Rules
          </button>
        </nav>
        <div class="ru-modal__body">
          <textarea v-model="vhostContent" rows="12" class="ru-input ru-mono" />
          <div class="ru-row-actions">
            <button type="button" class="ru-btn ru-btn--secondary" @click="vhostSite = null">
              Cancel
            </button>
            <button type="button" class="ru-btn ru-btn--primary" @click="saveVhostContent">
              Save &amp; Validate
            </button>
          </div>
        </div>
      </div>
    </div>

    <div
      v-if="aliasSite"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Domain Alias"
      @click.self="aliasSite = null"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <strong>{{ aliasSite.domain }} — Domain Alias</strong>
          <button type="button" class="ru-btn ru-btn--secondary" @click="aliasSite = null">Close</button>
        </header>
        <div class="ru-modal__body">
          <div class="ru-kv-grid">
            <label class="ru-kv-label">Alias Domain</label>
            <input v-model="aliasDomainInput" type="text" class="ru-input" placeholder="alias.example.com" />
          </div>
          <div class="ru-row-actions">
            <button type="button" class="ru-btn ru-btn--primary" @click="submitAlias('website.alias_add')">Add Alias</button>
            <button type="button" class="ru-btn ru-btn--secondary" @click="submitAlias('website.alias_remove')">Remove Alias</button>
          </div>
        </div>
      </div>
    </div>

    <div
      v-if="logsSite"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Website Logs"
      @click.self="logsSite = null"
    >
      <div class="ru-surface ru-modal ru-modal--wide">
        <header class="ru-modal__header">
          <strong>{{ logsSite.domain }} — Logs</strong>
          <button type="button" class="ru-btn ru-btn--secondary" @click="logsSite = null">Close</button>
        </header>
        <div class="ru-modal__body">
          <div class="ru-row-actions">
            <select v-model="logsType" class="ru-select" @change="loadWebsiteLogs">
              <option value="access">Access Log</option>
              <option value="error">Error Log</option>
            </select>
            <button type="button" class="ru-btn ru-btn--secondary" :disabled="logsLoading" @click="loadWebsiteLogs">
              {{ logsLoading ? "Loading..." : "Refresh" }}
            </button>
            <span v-if="logsTruncated" class="ru-site-meta">Showing latest 100 lines (truncated)</span>
          </div>
          <div v-if="logsError" class="ru-alert" role="alert">{{ logsError }}</div>
          <pre v-else class="ru-input ru-mono" style="max-height: 280px; overflow: auto; font-size: 12px;">{{ logsLines.length > 0 ? logsLines.join("\n") : "No log entries found." }}</pre>
        </div>
      </div>
    </div>

    <div
      v-if="deleteSite"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Confirm Delete Website"
      @click.self="deleteSite = null"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <strong>Delete Website</strong>
          <button type="button" class="ru-btn ru-btn--secondary" @click="deleteSite = null">Close</button>
        </header>
        <div class="ru-modal__body">
          <p>Delete <strong>{{ deleteSite.domain }}</strong> (<code class="ru-mono">{{ deleteSite.slug }}</code>)? This removes its vhost, PHP-FPM pool, and site directory.</p>
          <div class="ru-row-actions">
            <button type="button" class="ru-btn ru-btn--secondary" @click="deleteSite = null">Cancel</button>
            <button type="button" class="ru-btn ru-btn--primary" @click="confirmDeleteWebsite">Confirm Delete</button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-project-tabs {
  display: flex;
  gap: var(--space-4);
  border-bottom: 1px solid var(--color-border);
  padding-bottom: var(--space-2);
  flex-wrap: wrap;
}

.ru-project-tab {
  background: transparent;
  border: none;
  color: var(--color-text-muted);
  font-size: var(--text-sm);
  font-weight: 600;
  padding: var(--space-2) var(--space-1);
  cursor: pointer;
  border-bottom: 2px solid transparent;
}

.ru-project-tab--active {
  color: var(--color-brand-primary);
  border-bottom-color: var(--color-brand-primary);
}

.ru-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  flex-wrap: wrap;
}

.ru-site-name {
  font-weight: 600;
  color: var(--color-text-primary);
}

.ru-site-meta {
  font-size: var(--text-xs);
  color: var(--color-text-muted);
}

.ru-modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.72);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-4);
  z-index: 50;
}

.ru-modal {
  width: 100%;
  max-width: 520px;
  border-top: 3px solid var(--color-brand-primary);
}

.ru-modal__header {
  padding: var(--space-3) var(--space-4);
  border-bottom: 1px solid var(--color-border);
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.ru-modal__body {
  padding: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-kv-grid {
  display: grid;
  grid-template-columns: 140px 1fr;
  gap: var(--space-3);
  align-items: center;
}

.ru-kv-label {
  font-size: var(--text-sm);
  color: var(--color-text-muted);
}
</style>
