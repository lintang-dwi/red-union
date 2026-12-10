<script setup lang="ts">
import { computed, ref } from "vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const domain = ref("");
const siteSlug = ref("");
const webserver = ref<"nginx" | "apache">("nginx");
const phpVersion = ref("8.3");
const sslEmail = ref("");
const gitSiteSlug = ref("");
const gitRepoUrl = ref("");
const gitBranch = ref("main");
const gitRunComposer = ref(true);
const aliasSiteSlug = ref("");
const aliasDomain = ref("");
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);
const busy = ref(false);

const visibleWebsites = computed(() => {
  if (fleet.selectedNodeId === "all") return fleet.websites;
  return fleet.websites.filter((w) => w.node_id === fleet.selectedNodeId);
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
    await fleet.refreshAll();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to provision website.";
  } finally {
    busy.value = false;
  }
}

async function runIssueSsl(websiteId: string, siteDomain: string): Promise<void> {
  if (!fleet.authToken) {
    errorMsg.value = "Sign in as Operator or Admin in Settings to issue SSL certificates.";
    return;
  }
  const email = sslEmail.value.trim();
  if (!email) {
    errorMsg.value = "Enter an ACME/Let's Encrypt contact email below before issuing SSL.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const job = await controlPlaneApi.issueWebsiteSsl(fleet.authToken, websiteId, email);
    feedback.value = `Queued SSL issuance for ${siteDomain} (job ${job.id}).`;
    await fleet.refreshAll();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to issue SSL.";
  }
}

async function runHealthCheck(websiteId: string, siteDomain: string): Promise<void> {
  if (!fleet.authToken) {
    errorMsg.value = "Sign in as Operator or Admin in Settings to run health checks.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const job = await controlPlaneApi.checkWebsiteHealth(fleet.authToken, websiteId);
    feedback.value = `Queued health check for ${siteDomain} (job ${job.id}).`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to run health check.";
  }
}

async function submitGitDeploy(): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node selected.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation: "git.deploy",
      parameters: {
        site_slug: gitSiteSlug.value.trim(),
        repo_url: gitRepoUrl.value.trim(),
        branch: gitBranch.value.trim() || "main",
        run_composer: gitRunComposer.value,
      },
    });
    feedback.value = `Queued git.deploy (job ${res.job.id}) for ${gitSiteSlug.value} on ${target.hostname}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to queue git deploy.";
  }
}

async function dispatchSiteLifecycle(
  operation: "website.suspend" | "website.unsuspend",
  site: { node_id: string; domain: string; site_slug: string },
): Promise<void> {
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fleet.dispatchJob({
      node_id: site.node_id,
      operation,
      parameters: { domain: site.domain, site_slug: site.site_slug },
    });
    feedback.value = `Queued ${operation} (job ${res.job.id}) for ${site.domain}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : `Failed to queue ${operation}.`;
  }
}

async function dispatchDomainAlias(operation: "website.alias_add" | "website.alias_remove"): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node selected.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation,
      parameters: {
        site_slug: aliasSiteSlug.value.trim(),
        alias_domain: aliasDomain.value.trim().toLowerCase(),
      },
    });
    feedback.value = `Queued ${operation} (job ${res.job.id}) for ${aliasDomain.value}.`;
    aliasDomain.value = "";
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : `Failed to queue ${operation}.`;
  }
}
</script>

<template>
  <section class="ru-page">
    <header>
      <h1 class="ru-page-title">Websites</h1>
      <p class="ru-page-subtitle">
        Isolated per-site Linux users, document roots, PHP-FPM pools, Nginx/Apache virtual hosts, and Let's Encrypt SSL.
      </p>
    </header>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <form class="ru-surface ru-form-card" @submit.prevent="submitCreateWebsite">
      <h2 class="ru-section-title">Provision Isolated Website</h2>
      <div class="ru-form-grid">
        <input
          v-model="domain"
          type="text"
          class="ru-input"
          placeholder="Domain (e.g. app.example.com)"
          required
        />
        <input
          v-model="siteSlug"
          type="text"
          class="ru-input"
          placeholder="Site slug (e.g. app_prod)"
          required
        />
        <select v-model="webserver" class="ru-input" aria-label="Web Server">
          <option value="nginx">Nginx</option>
          <option value="apache">Apache</option>
        </select>
        <select v-model="phpVersion" class="ru-input" aria-label="PHP Version">
          <option value="8.3">PHP 8.3 (Isolated FPM Pool)</option>
          <option value="8.2">PHP 8.2 (Isolated FPM Pool)</option>
          <option value="8.1">PHP 8.1 (Isolated FPM Pool)</option>
          <option value="8.4">PHP 8.4 (Isolated FPM Pool)</option>
          <option value="none">Static Only (No PHP)</option>
        </select>
        <button type="submit" class="ru-btn ru-btn--primary" :disabled="busy">
          {{ busy ? "Provisioning..." : "Provision Website" }}
        </button>
      </div>
      <div class="ru-ssl-row">
        <label for="acme-email" class="ru-eyebrow">Let's Encrypt Email</label>
        <input
          id="acme-email"
          v-model="sslEmail"
          type="email"
          class="ru-input"
          placeholder="ops@example.com (used when clicking Issue SSL)"
        />
      </div>
    </form>

    <form class="ru-surface ru-form-card" @submit.prevent="submitGitDeploy">
      <h2 class="ru-section-title">Git & Composer Deployment</h2>
      <div class="ru-form-grid">
        <input
          v-model="gitSiteSlug"
          type="text"
          class="ru-input"
          placeholder="Site slug (e.g. app_prod)"
          required
        />
        <input
          v-model="gitRepoUrl"
          type="url"
          class="ru-input"
          placeholder="https://github.com/org/repo.git"
          required
        />
        <input
          v-model="gitBranch"
          type="text"
          class="ru-input"
          placeholder="Branch (main)"
          required
        />
        <label class="ru-checkbox">
          <input v-model="gitRunComposer" type="checkbox" />
          <span>Run composer install</span>
        </label>
        <button type="submit" class="ru-btn ru-btn--dark">Deploy Git</button>
      </div>
    </form>

    <div v-if="visibleWebsites.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No websites provisioned yet</p>
      <p class="ru-state-box__desc">
        Create a website above to provision its Linux system user, document root, virtual host, and isolated PHP-FPM pool.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Domain</th>
            <th>Linux User</th>
            <th>Web Server & PHP</th>
            <th>Document Root</th>
            <th>SSL</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="site in visibleWebsites" :key="site.id">
            <td>
              <div class="ru-mono"><strong>{{ site.domain }}</strong></div>
              <div class="ru-mono ru-muted">{{ site.site_slug }}</div>
            </td>
            <td class="ru-mono">{{ site.linux_user }}</td>
            <td class="ru-mono">
              {{ site.webserver }}
              {{ site.php_version ? ` / PHP ${site.php_version}` : " / static" }}
            </td>
            <td class="ru-mono">{{ site.document_root }}</td>
            <td>
              <span
                class="ru-badge"
                :class="site.ssl_enabled ? 'ru-badge--healthy' : 'ru-badge--warning'"
              >
                {{ site.ssl_enabled ? "TLS Enabled" : "HTTP Only" }}
              </span>
            </td>
            <td>
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="runIssueSsl(site.id, site.domain)"
                >
                  Issue SSL
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--dark"
                  @click="runHealthCheck(site.id, site.domain)"
                >
                  Health Check
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="ru-surface" style="padding: 16px;">
      <div class="ru-eyebrow" style="margin-bottom: 8px;">Website Lifecycle & Domain Aliases</div>
      <div style="display: flex; gap: 8px; flex-wrap: wrap; align-items: center;">
        <input v-model="aliasSiteSlug" type="text" class="ru-input" placeholder="site_slug (e.g. app1)" />
        <input v-model="aliasDomain" type="text" class="ru-input" placeholder="alias.example.com" />
        <button type="button" class="ru-btn ru-btn--primary" @click="dispatchDomainAlias('website.alias_add')">
          Add Alias
        </button>
        <button type="button" class="ru-btn" @click="dispatchDomainAlias('website.alias_remove')">
          Remove Alias
        </button>
      </div>
      <div v-if="visibleWebsites.length > 0" style="display: flex; gap: 8px; flex-wrap: wrap; margin-top: 12px;">
        <template v-for="w in visibleWebsites" :key="w.id">
          <button type="button" class="ru-btn" @click="dispatchSiteLifecycle('website.suspend', w)">
            Suspend {{ w.domain }}
          </button>
          <button type="button" class="ru-btn" @click="dispatchSiteLifecycle('website.unsuspend', w)">
            Unsuspend {{ w.domain }}
          </button>
        </template>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-form-card {
  padding: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-form-grid {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: var(--space-3);
}

.ru-ssl-row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  flex-wrap: wrap;
}

.ru-checkbox {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  font-size: 14px;
}

.ru-input {
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 1px solid var(--color-border-strong);
  border-radius: var(--radius-md);
  font-family: var(--font-sans);
  font-size: 14px;
}

.ru-row-actions {
  display: flex;
  gap: var(--space-2);
}

.ru-muted {
  font-size: 12px;
  color: var(--color-text-muted);
}

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}

@media (max-width: 1100px) {
  .ru-form-grid {
    grid-template-columns: 1fr;
  }
}
</style>
