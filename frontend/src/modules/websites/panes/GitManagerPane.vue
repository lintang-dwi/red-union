<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { GitBranch } from "lucide-vue-next";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, saveGit, notify } = useSiteSettingsContext();

const activeTab = ref<"repository" | "deployments">("repository");
const authMode = ref<"url" | "github">("url");
const repositoryUrl = ref("");
const branch = ref("main");
const runComposer = ref(false);
const localError = ref<string | null>(null);

const git = computed(() => settings.value?.git ?? null);

watch(
  () => settings.value?.git,
  (value) => {
    if (!value) return;
    repositoryUrl.value = value.repo_url;
    branch.value = value.branch || "main";
    runComposer.value = value.run_composer;
  },
  { immediate: true, deep: true },
);

function validateRepoUrl(value: string): string | null {
  if (!value) return "Repository URL is required.";
  const httpsLike = /^https?:\/\/[^\s]+$/i.test(value);
  const sshLike = /^git@[^\s:]+:[^\s]+$/i.test(value) || /^ssh:\/\/[^\s]+$/i.test(value);
  if (!httpsLike && !sshLike) {
    return "Use an https:// repository URL or an SSH URL such as git@github.com:owner/repo.git.";
  }
  return null;
}

function validateBranch(value: string): string | null {
  if (!value) return "Branch is required.";
  if (!/^[A-Za-z0-9._\/-]+$/.test(value) || value.includes("..")) {
    return "Branch names may contain letters, numbers, '.', '_', '/', and '-'.";
  }
  return null;
}

function handleConnectGithub(): void {
  notify(
    "error",
    "GitHub account linking is not available in Red Union yet. Use the Repository URL option instead.",
  );
}

function handleTestConnection(): void {
  localError.value = null;
  const url = repositoryUrl.value.trim();
  if (authMode.value === "github") {
    handleConnectGithub();
    return;
  }
  const urlError = validateRepoUrl(url);
  if (urlError) {
    localError.value = urlError;
    return;
  }
  const branchError = validateBranch(branch.value.trim());
  if (branchError) {
    localError.value = branchError;
    return;
  }
  notify(
    "error",
    "Testing a Git connection requires a backend endpoint that is not available yet. Save & deploy still calls the real endpoint.",
  );
}

async function handleSave(): Promise<void> {
  localError.value = null;
  const url = repositoryUrl.value.trim();
  const branchName = branch.value.trim();
  const urlError = validateRepoUrl(url);
  if (urlError) {
    localError.value = urlError;
    return;
  }
  const branchError = validateBranch(branchName);
  if (branchError) {
    localError.value = branchError;
    return;
  }
  await saveGit(url, branchName, runComposer.value);
}

function handleDisconnect(): void {
  localError.value = null;
  notify(
    "error",
    "Disconnecting a Git repository requires a backend endpoint that is not available yet. Clear the repository configuration by saving an updated repository URL instead.",
  );
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Git Manager</h3>

    <div class="ru-site-subtabs" role="tablist" aria-label="Git Manager sections">
      <button
        type="button"
        role="tab"
        class="ru-site-subtab"
        :class="{ 'ru-site-subtab--active': activeTab === 'repository' }"
        :aria-selected="activeTab === 'repository'"
        @click="activeTab = 'repository'"
      >
        Repository
      </button>
      <button
        type="button"
        role="tab"
        class="ru-site-subtab"
        :class="{ 'ru-site-subtab--active': activeTab === 'deployments' }"
        :aria-selected="activeTab === 'deployments'"
        @click="activeTab = 'deployments'"
      >
        Deployments
      </button>
    </div>

    <p v-if="git?.note" class="ru-site-hint" role="status">{{ git.note }}</p>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>

    <template v-if="activeTab === 'repository'">
      <div class="ru-site-card">
        <div class="ru-site-card__title">
          <GitBranch :size="15" aria-hidden="true" /> Connect a Git repository
        </div>
        <ol class="ru-site-steps">
          <li><span>1</span> Repository</li>
          <li><span>2</span> Branch</li>
          <li><span>3</span> Deploy</li>
        </ol>
      </div>

      <div v-if="git?.connected" class="ru-site-card ru-site-card--connected">
        <div class="ru-site-card__row">
          <div>
            <div class="ru-site-label">Connected repository</div>
            <div class="ru-mono">{{ git.repo_url }}</div>
            <div class="ru-site-muted">Branch: <span class="ru-mono">{{ git.branch || "-" }}</span></div>
          </div>
          <button
            type="button"
            class="ru-btn ru-btn--secondary"
            :disabled="busy"
            @click="handleDisconnect"
          >
            Disconnect
          </button>
        </div>
      </div>
      <div v-else class="ru-site-card ru-site-card--empty">
        <div>
          <div class="ru-site-current">Not connected</div>
          <p class="ru-site-hint">Connect a repository to track a branch and deploy it to this site.</p>
        </div>
      </div>

      <div class="ru-site-field">
        <span class="ru-site-label">Authentication</span>
        <div class="ru-seg-toggle" role="group" aria-label="Git authentication method">
          <button
            type="button"
            class="ru-seg-toggle__btn"
            :class="{ 'ru-seg-toggle__btn--active': authMode === 'github' }"
            :aria-pressed="authMode === 'github'"
            @click="authMode = 'github'"
          >
            GitHub Account
          </button>
          <button
            type="button"
            class="ru-seg-toggle__btn"
            :class="{ 'ru-seg-toggle__btn--active': authMode === 'url' }"
            :aria-pressed="authMode === 'url'"
            @click="authMode = 'url'"
          >
            Repository URL
          </button>
        </div>
      </div>

      <template v-if="authMode === 'github'">
        <div class="ru-site-card">
          <div>
            <div class="ru-site-current">Not connected</div>
            <p class="ru-site-hint">
              GitHub OAuth linking is not available in Red Union yet. Use Repository URL to connect with a
              public URL or a deploy key handled by the backend.
            </p>
          </div>
          <button type="button" class="ru-btn ru-btn--secondary" @click="handleConnectGithub">
            Connect GitHub
          </button>
        </div>
      </template>

      <template v-else>
        <div class="ru-site-form-grid">
          <label class="ru-site-label" for="git-repo-url">Repository URL</label>
          <input
            id="git-repo-url"
            v-model="repositoryUrl"
            type="text"
            class="ru-input ru-mono"
            placeholder="https://github.com/owner/repo.git"
            :disabled="busy"
          />
          <label class="ru-site-label" for="git-branch">Branch</label>
          <input
            id="git-branch"
            v-model="branch"
            type="text"
            class="ru-input ru-mono"
            placeholder="main"
            :disabled="busy"
          />
          <span class="ru-site-label">Options</span>
          <label class="ru-site-check">
            <input v-model="runComposer" type="checkbox" :disabled="busy" />
            <span>Run composer install after deploy</span>
          </label>
        </div>
        <p class="ru-site-hint">
          Branch listing is not supported by the backend yet; enter the branch name manually.
          Save &amp; deploy persists the repository configuration first and then dispatches the backend
          Git deploy operation.
        </p>
        <div class="ru-site-actions">
          <button type="button" class="ru-btn ru-btn--secondary" :disabled="busy" @click="handleTestConnection">
            Test connection
          </button>
          <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="handleSave">
            {{ pendingAction === "Git repository" ? "Saving..." : "Save & deploy" }}
          </button>
        </div>
      </template>
    </template>

    <template v-else>
      <div class="ru-state-box ru-site-statebox">
        <p class="ru-state-box__title">Deployment history is not tracked yet</p>
        <p class="ru-state-box__desc">
          The backend does not expose a deployment history endpoint yet. Each Save &amp; deploy reports the
          latest operation summary in the feedback banner at the top of this dialog.
        </p>
      </div>
    </template>
  </div>
</template>
