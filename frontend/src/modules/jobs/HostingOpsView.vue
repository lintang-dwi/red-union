<script setup lang="ts">
import { ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const backupSiteSlug = ref("");
const retentionDays = ref(7);
const restoreArchiveName = ref("");

const cronJobSlug = ref("");
const cronSiteSlug = ref("");
const cronSchedule = ref("*/15 * * * *");
const cronCommandKind = ref<"wp_cron" | "artisan_schedule" | "backup_site">("wp_cron");

const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

async function dispatchOp(
  operation: string,
  parameters: Record<string, unknown>,
): Promise<void> {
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
      parameters,
    });
    feedback.value = `Queued ${operation} (job ${res.job.id}) on ${target.hostname}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch operation.";
  }
}

function submitBackup(): void {
  if (!backupSiteSlug.value.trim()) {
    errorMsg.value = "Enter a site slug.";
    return;
  }
  void dispatchOp("backup.create", {
    site_slug: backupSiteSlug.value.trim(),
    retention_days: retentionDays.value,
  });
}

function submitRestore(): void {
  if (!backupSiteSlug.value.trim() || !restoreArchiveName.value.trim()) {
    errorMsg.value = "Enter both site slug and archive name.";
    return;
  }
  void dispatchOp("backup.restore", {
    site_slug: backupSiteSlug.value.trim(),
    archive_name: restoreArchiveName.value.trim(),
  });
}

function submitCron(): void {
  if (!cronJobSlug.value.trim() || !cronSiteSlug.value.trim()) {
    errorMsg.value = "Enter both job slug and site slug.";
    return;
  }
  void dispatchOp("cron.upsert", {
    job_slug: cronJobSlug.value.trim(),
    site_slug: cronSiteSlug.value.trim(),
    schedule: cronSchedule.value.trim(),
    command_kind: cronCommandKind.value,
  });
}
</script>

<template>
  <section class="ru-page">
    <header>
      <h1 class="ru-page-title">Hosting Operations</h1>
      <p class="ru-page-subtitle">
        Site backups, restore policies, and allowlisted scheduled cron tasks executed via typed jobs.
      </p>
    </header>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div class="ru-forms-grid">
      <form class="ru-surface ru-card" @submit.prevent="submitBackup">
        <h2 class="ru-section-title">Site Backup & Restore</h2>
        <input
          v-model="backupSiteSlug"
          type="text"
          class="ru-input"
          placeholder="Site slug (e.g. app_prod)"
          required
        />
        <input
          v-model.number="retentionDays"
          type="number"
          min="1"
          max="365"
          class="ru-input"
          placeholder="Retention days (1-365)"
        />
        <button type="submit" class="ru-btn ru-btn--primary">Create Backup</button>

        <input
          v-model="restoreArchiveName"
          type="text"
          class="ru-input"
          placeholder="Archive name to restore (e.g. app_prod-backup)"
        />
        <button type="button" class="ru-btn ru-btn--secondary" @click="submitRestore">
          Restore Backup
        </button>
      </form>

      <form class="ru-surface ru-card" @submit.prevent="submitCron">
        <h2 class="ru-section-title">Scheduled Cron Tasks</h2>
        <input
          v-model="cronJobSlug"
          type="text"
          class="ru-input"
          placeholder="Job slug (e.g. wp_sync)"
          required
        />
        <input
          v-model="cronSiteSlug"
          type="text"
          class="ru-input"
          placeholder="Site slug (e.g. app_prod)"
          required
        />
        <input
          v-model="cronSchedule"
          type="text"
          class="ru-input ru-mono"
          placeholder="*/15 * * * *"
          required
        />
        <select v-model="cronCommandKind" class="ru-input" aria-label="Cron Command">
          <option value="wp_cron">WordPress Cron (wp-cron.php)</option>
          <option value="artisan_schedule">Laravel Scheduler (artisan schedule:run)</option>
          <option value="backup_site">Automated Site Backup</option>
        </select>
        <div class="ru-card__row">
          <button type="submit" class="ru-btn ru-btn--dark">Save Cron Job</button>
          <button
            type="button"
            class="ru-btn ru-btn--secondary"
            @click="dispatchOp('cron.remove', { job_slug: cronJobSlug.trim() })"
          >
            Remove Cron Job
          </button>
        </div>
      </form>
    </div>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-forms-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-4);
}

.ru-card {
  padding: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-card__row {
  display: flex;
  gap: var(--space-3);
  flex-wrap: wrap;
}

.ru-input {
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 1px solid var(--color-border-strong);
  border-radius: var(--radius-md);
  font-family: var(--font-sans);
  font-size: 14px;
}

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}

@media (max-width: 900px) {
  .ru-forms-grid {
    grid-template-columns: 1fr;
  }
}
</style>
