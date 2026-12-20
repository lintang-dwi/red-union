<script setup lang="ts">
import { ref } from "vue";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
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
    <RuPageHeader
      title="Hosting Operations"
      subtitle="Site backups, restores, and allowlisted scheduled cron tasks dispatched as typed jobs."
    >
      <div class="ru-chips">
        <span class="ru-chip">
          <span class="ru-chip__dot ru-chip__dot--brand" aria-hidden="true" />
          Node: <strong class="ru-mono">{{ fleet.targetNodeForAction ? fleet.targetNodeForAction.hostname : "no node" }}</strong>
        </span>
      </div>
    </RuPageHeader>

    <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div class="ru-grid">
      <form class="ru-surface ru-panel" @submit.prevent="submitBackup">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Site backup</h2>
        </div>
        <div class="ru-panel__body">
          <div class="ru-form-grid">
            <div class="ru-field">
              <label class="ru-field__label" for="backup-slug">Site slug</label>
              <input
                id="backup-slug"
                v-model="backupSiteSlug"
                type="text"
                class="ru-input ru-mono"
                placeholder="app_prod"
                required
              />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="backup-retention">Retention (days, 1–365)</label>
              <input
                id="backup-retention"
                v-model.number="retentionDays"
                type="number"
                min="1"
                max="365"
                class="ru-input ru-mono"
              />
            </div>
          </div>
          <div class="ru-row-actions">
            <button type="submit" class="ru-btn ru-btn--primary">Create backup</button>
          </div>
        </div>
      </form>

      <form class="ru-surface ru-panel" @submit.prevent="submitRestore">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Restore backup</h2>
        </div>
        <div class="ru-panel__body">
          <div class="ru-form-grid">
            <div class="ru-field">
              <label class="ru-field__label" for="restore-slug">Site slug</label>
              <input
                id="restore-slug"
                v-model="backupSiteSlug"
                type="text"
                class="ru-input ru-mono"
                placeholder="app_prod"
                required
              />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="restore-archive">Archive name</label>
              <input
                id="restore-archive"
                v-model="restoreArchiveName"
                type="text"
                class="ru-input ru-mono"
                placeholder="app_prod-backup"
                required
              />
            </div>
          </div>
          <div class="ru-row-actions">
            <button type="submit" class="ru-btn ru-btn--danger">Restore backup</button>
          </div>
        </div>
      </form>
    </div>

    <form class="ru-surface ru-panel" @submit.prevent="submitCron">
      <div class="ru-panel__header">
        <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Scheduled cron tasks</h2>
      </div>
      <div class="ru-panel__body">
        <div class="ru-form-grid">
          <div class="ru-field">
            <label class="ru-field__label" for="cron-slug">Job slug</label>
            <input
              id="cron-slug"
              v-model="cronJobSlug"
              type="text"
              class="ru-input ru-mono"
              placeholder="wp_sync"
              required
            />
          </div>
          <div class="ru-field">
            <label class="ru-field__label" for="cron-site">Site slug</label>
            <input
              id="cron-site"
              v-model="cronSiteSlug"
              type="text"
              class="ru-input ru-mono"
              placeholder="app_prod"
              required
            />
          </div>
          <div class="ru-field">
            <label class="ru-field__label" for="cron-schedule">Schedule (cron expression)</label>
            <input
              id="cron-schedule"
              v-model="cronSchedule"
              type="text"
              class="ru-input ru-mono"
              placeholder="*/15 * * * *"
              required
            />
          </div>
          <div class="ru-field">
            <label class="ru-field__label" for="cron-kind">Command kind</label>
            <select id="cron-kind" v-model="cronCommandKind" class="ru-select">
              <option value="wp_cron">WordPress Cron (wp-cron.php)</option>
              <option value="artisan_schedule">Laravel Scheduler (artisan schedule:run)</option>
              <option value="backup_site">Automated Site Backup</option>
            </select>
          </div>
        </div>
        <div class="ru-row-actions">
          <button type="submit" class="ru-btn ru-btn--primary">Save cron job</button>
          <button
            type="button"
            class="ru-btn ru-btn--secondary"
            @click="dispatchOp('cron.remove', { job_slug: cronJobSlug.trim() })"
          >
            Remove cron job
          </button>
        </div>
      </div>
    </form>
  </section>
</template>
