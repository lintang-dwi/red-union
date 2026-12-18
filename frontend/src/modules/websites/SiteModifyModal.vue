<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, provide, ref, type Component } from "vue";
import { X } from "lucide-vue-next";
import type { WebsiteRecord } from "@/types/api";
import { SITE_MODIFY_TABS, formatSiteModifyTitle, type SiteTabId } from "./siteModify";
import {
  SITE_PHP_VERSIONS_KEY,
  SITE_SETTINGS_KEY,
  useSiteSettings,
} from "./useSiteSettings";
import ComposerPane from "./panes/ComposerPane.vue";
import ConfigPane from "./panes/ConfigPane.vue";
import DefaultDocumentPane from "./panes/DefaultDocumentPane.vue";
import DirectoryPane from "./panes/DirectoryPane.vue";
import DomainManagerPane from "./panes/DomainManagerPane.vue";
import GitManagerPane from "./panes/GitManagerPane.vue";
import HotlinkPane from "./panes/HotlinkPane.vue";
import LimitAccessPane from "./panes/LimitAccessPane.vue";
import MaintenancePane from "./panes/MaintenancePane.vue";
import PhpVersionPane from "./panes/PhpVersionPane.vue";
import RedirectPane from "./panes/RedirectPane.vue";
import ResponseLogPane from "./panes/ResponseLogPane.vue";
import ReverseProxyPane from "./panes/ReverseProxyPane.vue";
import SslPane from "./panes/SslPane.vue";
import UrlRewritePane from "./panes/UrlRewritePane.vue";
import WebServerPane from "./panes/WebServerPane.vue";
import "./siteModify.css";

const props = defineProps<{
  site: WebsiteRecord;
  phpVersions: string[];
}>();

const emit = defineEmits<{
  close: [];
  changed: [];
}>();

const state = useSiteSettings(() => props.site);
provide(SITE_SETTINGS_KEY, state);
provide(
  SITE_PHP_VERSIONS_KEY,
  computed(() => props.phpVersions),
);

const {
  settings,
  loading,
  pendingAction,
  feedback,
  fallbackNotice,
  dirty,
  load,
  clearFeedback,
} = state;

const activeTab = ref<SiteTabId>("domain");
const title = computed(() => formatSiteModifyTitle(props.site));

const PANES: Record<SiteTabId, Component> = {
  domain: DomainManagerPane,
  directory: DirectoryPane,
  "limit-access": LimitAccessPane,
  rewrite: UrlRewritePane,
  "default-document": DefaultDocumentPane,
  config: ConfigPane,
  ssl: SslPane,
  php: PhpVersionPane,
  "web-server": WebServerPane,
  git: GitManagerPane,
  composer: ComposerPane,
  redirect: RedirectPane,
  "reverse-proxy": ReverseProxyPane,
  hotlink: HotlinkPane,
  maintenance: MaintenancePane,
  logs: ResponseLogPane,
};

const activePane = computed(() => PANES[activeTab.value]);

function requestClose(): void {
  if (dirty.value) emit("changed");
  emit("close");
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") {
    event.preventDefault();
    requestClose();
  }
}

function handleTabKeydown(event: KeyboardEvent): void {
  const idx = SITE_MODIFY_TABS.findIndex((tab) => tab.id === activeTab.value);
  let next = idx;
  if (event.key === "ArrowDown") next = (idx + 1) % SITE_MODIFY_TABS.length;
  else if (event.key === "ArrowUp") next = (idx - 1 + SITE_MODIFY_TABS.length) % SITE_MODIFY_TABS.length;
  else if (event.key === "Home") next = 0;
  else if (event.key === "End") next = SITE_MODIFY_TABS.length - 1;
  else return;
  event.preventDefault();
  activeTab.value = SITE_MODIFY_TABS[next].id;
  const el = document.getElementById(`site-tab-${activeTab.value}`);
  el?.focus();
}

onMounted(() => {
  window.addEventListener("keydown", handleKeydown);
  void load();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown);
});
</script>

<template>
  <div
    class="ru-site-modal-backdrop"
    role="dialog"
    aria-modal="true"
    :aria-label="title"
    @click.self="requestClose"
  >
    <div class="ru-site-modal">
      <header class="ru-site-modal__header">
        <h2 class="ru-site-modal__title">{{ title }}</h2>
        <span v-if="pendingAction" class="ru-site-modal__status" role="status">
          <span class="ru-spinner" aria-hidden="true" />
          {{ pendingAction }}...
        </span>
        <button
          type="button"
          class="ru-site-modal__close"
          aria-label="Close site modification"
          @click="requestClose"
        >
          <X :size="18" />
        </button>
      </header>

      <div class="ru-site-modal__body">
        <nav
          class="ru-site-tabs"
          role="tablist"
          aria-orientation="vertical"
          aria-label="Site modification sections"
          @keydown="handleTabKeydown"
        >
          <button
            v-for="tab in SITE_MODIFY_TABS"
            :id="`site-tab-${tab.id}`"
            :key="tab.id"
            type="button"
            role="tab"
            class="ru-site-tab"
            :class="{ 'ru-site-tab--active': activeTab === tab.id }"
            :aria-selected="activeTab === tab.id"
            :aria-controls="`site-pane-${tab.id}`"
            :tabindex="activeTab === tab.id ? 0 : -1"
            @click="activeTab = tab.id"
          >
            {{ tab.label }}
          </button>
        </nav>

        <div class="ru-site-modal__content">
          <div
            v-if="fallbackNotice"
            class="ru-site-notice"
            role="status"
          >
            <strong>Partial settings</strong>
            <span>{{ fallbackNotice }}</span>
          </div>

          <div
            v-if="feedback"
            class="ru-site-feedback"
            :class="`ru-site-feedback--${feedback.kind}`"
            :role="feedback.kind === 'error' ? 'alert' : 'status'"
          >
            <span>{{ feedback.message }}</span>
            <button type="button" class="ru-btn ru-btn--secondary ru-site-btn-sm" @click="clearFeedback">
              Dismiss
            </button>
          </div>

          <div v-if="loading && !settings" class="ru-site-loading">
            <span class="ru-spinner" aria-hidden="true" />
            <span>Loading site settings...</span>
          </div>

          <div
            v-else-if="settings"
            :id="`site-pane-${activeTab}`"
            class="ru-site-pane-host"
            role="tabpanel"
            :aria-labelledby="`site-tab-${activeTab}`"
            tabindex="0"
          >
            <component :is="activePane" />
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
