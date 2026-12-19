<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { WebsiteRecord } from "@/types/api";
import SiteModifyModal from "./SiteModifyModal.vue";

type SiteFilter = "all" | "php" | "static";

const fleet = useFleetStore();
const activeFilter = ref<SiteFilter>("all");
const searchQuery = ref("");
const showAddModal = ref(false);
const selectedSite = ref<WebsiteRecord | null>(null);
const siteModalChanged = ref(false);

const domain = ref("");
const siteSlug = ref("");
const webserver = ref<"nginx" | "apache">("nginx");
const installedPhpVersions = ref<string[]>([]);
const phpVersion = ref("none");

const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);
const busy = ref(false);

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

const visibleWebsites = computed(() => {
  let list =
    fleet.selectedNodeId === "all"
      ? fleet.websites
      : fleet.websites.filter((w) => w.node_id === fleet.selectedNodeId);

  if (activeFilter.value === "php") {
    list = list.filter((w) => Boolean(w.php_version));
  } else if (activeFilter.value === "static") {
    list = list.filter((w) => !w.php_version);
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

function openSiteModify(site: WebsiteRecord): void {
  siteModalChanged.value = false;
  selectedSite.value = site;
}

function closeSiteModify(): void {
  selectedSite.value = null;
  if (siteModalChanged.value) {
    siteModalChanged.value = false;
    void fleet.refreshAll();
  }
}
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Websites</h1>
        <p class="ru-page-subtitle">
          Sites provisioned on your nodes with isolated Linux users and PHP-FPM pools.
        </p>
      </div>
      <button type="button" class="ru-btn ru-btn--primary" @click="showAddModal = true">
        + Add site
      </button>
    </header>

    <div class="ru-surface ru-panel">
      <div class="ru-panel__header">
        <div class="ru-tabs ru-tabs--inline" role="tablist" aria-label="Website filters">
          <button
            v-for="f in ([
              { id: 'all', label: 'All sites' },
              { id: 'php', label: 'PHP' },
              { id: 'static', label: 'Static' },
            ] as const)"
            :key="f.id"
            type="button"
            role="tab"
            class="ru-tab"
            :class="{ 'ru-tab--active': activeFilter === f.id }"
            :aria-selected="activeFilter === f.id"
            @click="activeFilter = f.id"
          >
            {{ f.label }}
          </button>
        </div>
        <input
          v-model="searchQuery"
          type="text"
          class="ru-input ru-search"
          placeholder="Search domain, slug, or document root"
          aria-label="Search websites"
        />
      </div>

      <div v-if="feedback" class="ru-feedback ru-panel__banner" role="status">{{ feedback }}</div>
      <div v-if="errorMsg" class="ru-alert ru-panel__banner" role="alert">{{ errorMsg }}</div>

      <div v-if="visibleWebsites.length === 0" class="ru-state-box ru-state-box--flush">
        <p class="ru-state-box__title">No websites found</p>
        <p class="ru-state-box__desc">
          Click <strong>+ Add site</strong> to provision an isolated website with a dedicated Linux user and PHP-FPM pool.
        </p>
      </div>

      <div v-else class="ru-table-wrap ru-table-wrap--flush">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Domain</th>
              <th>Status</th>
              <th>PHP</th>
              <th>SSL</th>
              <th>Node</th>
              <th>Document root</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="site in visibleWebsites" :key="site.id">
              <td>
                <button
                  type="button"
                  class="ru-site-link"
                  :title="`Manage ${site.domain}`"
                  @click="openSiteModify(site)"
                >
                  {{ site.domain }}
                </button>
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
              <td class="ru-mono">{{ site.php_version ?? "Static" }}</td>
              <td>
                <span class="ru-badge" :class="site.ssl_enabled ? 'ru-badge--healthy' : ''">
                  {{ site.ssl_enabled ? "Active" : "Not set" }}
                </span>
              </td>
              <td class="ru-mono ru-muted">{{ site.node_id }}</td>
              <td class="ru-mono ru-muted">{{ site.document_root }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>

    <div
      v-if="showAddModal"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Add site"
      @click.self="showAddModal = false"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <h2 class="ru-modal__title">Add site</h2>
          <button type="button" class="ru-btn ru-btn--secondary ru-btn--sm" @click="showAddModal = false">
            Close
          </button>
        </header>
        <form class="ru-modal__body" @submit.prevent="submitCreateWebsite">
          <div class="ru-kv-grid">
            <label class="ru-kv-label" for="site-domain">Domain</label>
            <input
              id="site-domain"
              v-model="domain"
              type="text"
              class="ru-input ru-mono"
              placeholder="example.com"
              required
            />
            <label class="ru-kv-label" for="site-slug">Site slug</label>
            <input
              id="site-slug"
              v-model="siteSlug"
              type="text"
              class="ru-input ru-mono"
              placeholder="example"
              required
            />
            <label class="ru-kv-label" for="site-webserver">Web server</label>
            <select id="site-webserver" v-model="webserver" class="ru-select">
              <option value="nginx">Nginx</option>
              <option value="apache">Apache</option>
            </select>
            <label class="ru-kv-label" for="site-php">PHP version</label>
            <select id="site-php" v-model="phpVersion" class="ru-select">
              <option v-for="ver in installedPhpVersions" :key="ver" :value="ver">
                PHP {{ ver }}
              </option>
              <option value="none">Static (no PHP)</option>
            </select>
          </div>
          <div class="ru-row-actions ru-modal__footer">
            <button
              type="button"
              class="ru-btn ru-btn--secondary"
              @click="showAddModal = false"
            >
              Cancel
            </button>
            <button type="submit" class="ru-btn ru-btn--primary" :disabled="busy">
              {{ busy ? "Provisioning..." : "Provision site" }}
            </button>
          </div>
        </form>
      </div>
    </div>

    <SiteModifyModal
      v-if="selectedSite"
      :site="selectedSite"
      :php-versions="installedPhpVersions"
      @close="closeSiteModify"
      @changed="siteModalChanged = true"
    />
  </section>
</template>
