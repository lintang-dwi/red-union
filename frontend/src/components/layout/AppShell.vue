<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { RouterLink, useRoute } from "vue-router";
import {
  Activity,
  Database,
  FolderOpen,
  Globe,
  HardDrive,
  LayoutDashboard,
  ListChecks,
  LogOut,
  Menu,
  Package,
  PanelLeftClose,
  PanelLeftOpen,
  RefreshCw,
  Server,
  Settings,
  ShieldCheck,
  X,
} from "lucide-vue-next";
import { useFleetStore } from "@/stores/fleet";
import SetupWizardView from "@/modules/settings/SetupWizardView.vue";

interface NavItem {
  label: string;
  to: string;
  icon: unknown;
}

interface NavGroup {
  heading: string;
  items: NavItem[];
}

const route = useRoute();
const fleet = useFleetStore();
const mobileDrawerOpen = ref(false);
const sidebarCollapsed = ref(false);

const navGroups: NavGroup[] = [
  {
    heading: "Overview",
    items: [
      { label: "Dashboard", to: "/", icon: LayoutDashboard },
      { label: "Servers", to: "/servers", icon: Server },
      { label: "Monitoring", to: "/monitoring", icon: Activity },
      { label: "Security", to: "/security", icon: ShieldCheck },
    ],
  },
  {
    heading: "Infrastructure",
    items: [
      { label: "Software Center", to: "/software-center", icon: Package },
      { label: "Databases", to: "/databases", icon: Database },
      { label: "Websites", to: "/websites", icon: Globe },
      { label: "Files", to: "/files", icon: FolderOpen },
    ],
  },
  {
    heading: "Operations",
    items: [
      { label: "Hosting Ops", to: "/hosting-ops", icon: HardDrive },
      { label: "Jobs", to: "/jobs", icon: ListChecks },
      { label: "Settings", to: "/settings", icon: Settings },
    ],
  },
];

const userInitial = computed(() => {
  const name = fleet.currentUser?.username?.trim();
  return name ? name.charAt(0).toUpperCase() : "A";
});

function isActive(to: string): boolean {
  if (to === "/") return route.path === "/";
  return route.path === to || route.path.startsWith(`${to}/`);
}

function closeDrawer(): void {
  mobileDrawerOpen.value = false;
}

function toggleDesktopRail(): void {
  sidebarCollapsed.value = !sidebarCollapsed.value;
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape" && mobileDrawerOpen.value) {
    closeDrawer();
  }
}

onMounted(() => {
  window.addEventListener("keydown", handleKeydown);
  void fleet.refreshAll();
  fleet.connectJobStream();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown);
  fleet.disconnectJobStream();
});
</script>

<template>
  <SetupWizardView v-if="fleet.needsSetup" />
  <div v-else class="ru-shell" :class="{ 'ru-shell--collapsed': sidebarCollapsed }">
    <div
      v-if="mobileDrawerOpen"
      class="ru-backdrop"
      aria-hidden="true"
      @click="closeDrawer"
    />

    <aside
      class="ru-sidebar"
      :class="{
        'ru-sidebar--open': mobileDrawerOpen,
        'ru-sidebar--collapsed': sidebarCollapsed,
      }"
      aria-label="Primary navigation"
    >
      <div class="ru-sidebar__brand">
        <RouterLink to="/" class="ru-brand-link" title="Red Union Control Panel" @click="closeDrawer">
          <div class="ru-brand-emblem" aria-hidden="true">
            <svg viewBox="0 0 20 20" width="16" height="16" fill="none">
              <rect x="2" y="2" width="7" height="7" rx="1.5" fill="currentColor" />
              <rect x="11" y="2" width="7" height="7" rx="1.5" fill="currentColor" fill-opacity="0.55" />
              <rect x="2" y="11" width="16" height="7" rx="1.5" fill="currentColor" />
            </svg>
          </div>
          <div v-if="!sidebarCollapsed" class="ru-brand-meta">
            <span class="ru-brand-text">RED UNION</span>
            <span class="ru-brand-ver ru-mono">Control panel v{{ fleet.health?.version ?? "0.1.0" }}</span>
          </div>
        </RouterLink>
        <button
          type="button"
          class="ru-sidebar__close"
          aria-label="Close navigation menu"
          @click="closeDrawer"
        >
          <X :size="18" />
        </button>
      </div>

      <nav class="ru-nav">
        <div v-for="group in navGroups" :key="group.heading" class="ru-nav__group">
          <div v-if="!sidebarCollapsed" class="ru-nav__heading">{{ group.heading }}</div>
          <RouterLink
            v-for="item in group.items"
            :key="item.to"
            :to="item.to"
            class="ru-nav__link"
            :class="{ 'ru-nav__link--active': isActive(item.to) }"
            :aria-current="isActive(item.to) ? 'page' : undefined"
            :title="item.label"
            @click="closeDrawer"
          >
            <component :is="item.icon" :size="17" class="ru-nav__icon" aria-hidden="true" />
            <span v-if="!sidebarCollapsed" class="ru-nav__label">{{ item.label }}</span>
          </RouterLink>
        </div>
      </nav>

      <div class="ru-sidebar__footer" :title="fleet.health?.status === 'ok' ? 'Control Plane online' : 'Control Plane offline'">
        <div class="ru-sidebar__status">
          <span
            class="ru-status-dot"
            :class="fleet.health?.status === 'ok' ? 'ru-status-dot--ok' : 'ru-status-dot--down'"
            aria-hidden="true"
          />
          <span v-if="!sidebarCollapsed">
            {{ fleet.health?.status === "ok" ? "Control Plane online" : "Control Plane offline" }}
          </span>
        </div>
      </div>
    </aside>

    <div class="ru-main-wrap">
      <header class="ru-topbar">
        <div class="ru-topbar__left">
          <button
            type="button"
            class="ru-icon-btn ru-rail-btn"
            :aria-label="sidebarCollapsed ? 'Expand navigation sidebar' : 'Collapse navigation sidebar'"
            :aria-expanded="!sidebarCollapsed"
            title="Toggle navigation rail"
            @click="toggleDesktopRail"
          >
            <PanelLeftOpen v-if="sidebarCollapsed" :size="18" />
            <PanelLeftClose v-else :size="18" />
          </button>

          <button
            type="button"
            class="ru-icon-btn ru-menu-btn"
            aria-label="Open navigation menu"
            @click="mobileDrawerOpen = true"
          >
            <Menu :size="19" />
          </button>
        </div>

        <div class="ru-topbar__right">
          <RouterLink to="/jobs" class="ru-topbar__pill ru-topbar__jobs-link">
            <span
              class="ru-status-dot"
              :class="fleet.activeJobsCount > 0 ? 'ru-status-dot--busy' : 'ru-status-dot--ok'"
              aria-hidden="true"
            />
            <span>Jobs</span>
            <strong class="ru-mono">{{ fleet.activeJobsCount }}</strong>
          </RouterLink>

          <div class="ru-node-pill">
            <span class="ru-status-dot ru-status-dot--ok" aria-hidden="true" />
            <label for="node-context-select" class="ru-sr-only">Node Context</label>
            <select
              id="node-context-select"
              v-model="fleet.selectedNodeId"
              class="ru-node-pill__select"
            >
              <option value="all">All Nodes ({{ fleet.nodes.length }})</option>
              <option v-for="node in fleet.nodes" :key="node.id" :value="node.id">
                {{ node.hostname }} ({{ node.role.toUpperCase() }})
              </option>
            </select>
            <button
              type="button"
              class="ru-node-pill__refresh"
              :disabled="fleet.loading"
              aria-label="Refresh fleet data"
              title="Refresh fleet data"
              @click="fleet.refreshAll()"
            >
              <RefreshCw :size="14" :class="{ 'ru-spin-icon': fleet.loading }" aria-hidden="true" />
            </button>
          </div>

          <div v-if="fleet.currentUser" class="ru-user-chip">
            <span class="ru-user-avatar" aria-hidden="true">{{ userInitial }}</span>
            <div class="ru-user-meta">
              <span class="ru-user-chip__name ru-mono">{{ fleet.currentUser.username }}</span>
              <span class="ru-user-chip__role">{{ fleet.currentUser.role.toUpperCase() }}</span>
            </div>
            <button
              type="button"
              class="ru-icon-btn ru-user-chip__signout"
              aria-label="Sign out"
              title="Sign out"
              @click="fleet.logout()"
            >
              <LogOut :size="15" />
            </button>
          </div>
          <RouterLink v-else to="/login" class="ru-btn ru-btn--primary ru-btn--sm">
            Sign In
          </RouterLink>
        </div>
      </header>

      <main class="ru-content">
        <div v-if="fleet.error" class="ru-alert" role="alert">
          <div>
            <strong>Control Plane Connection Error:</strong> {{ fleet.error }}
          </div>
          <button type="button" class="ru-btn ru-btn--secondary ru-btn--sm" @click="fleet.refreshAll()">
            Retry
          </button>
        </div>

        <slot />
      </main>
    </div>
  </div>
</template>

<style scoped>
.ru-shell {
  display: flex;
  min-height: 100vh;
  background: var(--color-shell-bg);
}

.ru-sidebar {
  width: var(--sidebar-width);
  flex-shrink: 0;
  background: var(--color-shell-bg);
  color: var(--color-chrome-text);
  padding: 16px 12px 14px;
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  position: sticky;
  top: 0;
  height: 100vh;
  transition: width 0.16s ease;
}

.ru-sidebar--collapsed {
  width: var(--sidebar-collapsed-width);
}

.ru-sidebar__brand {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding: 2px 6px 10px;
  flex-shrink: 0;
}

.ru-brand-link {
  display: flex;
  align-items: center;
  gap: 11px;
  min-width: 0;
  flex: 1;
}

.ru-sidebar--collapsed .ru-brand-link {
  justify-content: center;
}

.ru-brand-emblem {
  width: 32px;
  height: 32px;
  border-radius: var(--radius-md);
  background: var(--color-brand-primary);
  color: var(--color-on-brand);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.ru-brand-meta {
  display: flex;
  flex-direction: column;
  min-width: 0;
  line-height: 1.2;
}

.ru-brand-text {
  font-size: 15px;
  font-weight: 800;
  letter-spacing: 0.06em;
  color: var(--color-chrome-text);
  white-space: nowrap;
}

.ru-brand-ver {
  font-size: 11px;
  color: var(--color-chrome-text-muted);
  white-space: nowrap;
}

.ru-sidebar__close {
  display: none;
  margin-left: auto;
  background: transparent;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-md);
  color: var(--color-chrome-text-muted);
  cursor: pointer;
  padding: var(--space-2);
}

.ru-nav {
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
  scrollbar-width: none;
}

.ru-nav::-webkit-scrollbar {
  display: none;
}

.ru-nav__group {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.ru-sidebar--collapsed .ru-nav__group + .ru-nav__group {
  padding-top: var(--space-2);
  border-top: 1px solid var(--color-chrome-border);
}

.ru-nav__heading {
  padding: 0 10px 6px;
  font-size: 10.5px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  color: var(--color-text-muted);
}

.ru-nav__link {
  display: flex;
  align-items: center;
  gap: 11px;
  height: 38px;
  padding: 0 12px;
  border-radius: var(--radius-md);
  color: var(--color-chrome-text-muted);
  font-size: 13.5px;
  font-weight: 600;
  white-space: nowrap;
  transition: background-color 0.12s ease, color 0.12s ease;
}

.ru-sidebar--collapsed .ru-nav__link {
  justify-content: center;
  padding: 0;
}

.ru-nav__link:hover {
  background: var(--color-chrome-hover);
  color: var(--color-chrome-text);
}

.ru-nav__link--active {
  background: var(--color-brand-primary);
  color: var(--color-on-brand);
}

.ru-nav__link--active:hover {
  background: var(--color-brand-hover);
  color: var(--color-on-brand);
}

.ru-nav__icon {
  flex-shrink: 0;
}

.ru-nav__label {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ru-sidebar__footer {
  padding: var(--space-2) 10px;
  border-top: 1px solid var(--color-chrome-border);
}

.ru-sidebar--collapsed .ru-sidebar__footer {
  display: flex;
  justify-content: center;
  padding: var(--space-2) 0;
}

.ru-sidebar__status {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  font-size: 12px;
  color: var(--color-chrome-text-muted);
}

.ru-status-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex-shrink: 0;
}

.ru-status-dot--ok {
  background: var(--color-status-healthy);
}

.ru-status-dot--busy {
  background: var(--color-brand-bright);
}

.ru-status-dot--down {
  background: var(--color-brand-primary);
}

/* Inset Josjis-style workspace frame */
.ru-main-wrap {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  margin: 10px 10px 10px 0;
  background: var(--color-canvas);
  border: 1px solid var(--color-frame-border);
  border-radius: var(--radius-workspace);
  min-height: calc(100vh - 20px);
  overflow: clip;
}

.ru-topbar {
  height: var(--topbar-height);
  padding: 0 var(--space-6);
  border-bottom: 1px solid var(--color-border);
  background: var(--color-canvas);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  position: sticky;
  top: 0;
  z-index: 20;
}

.ru-topbar__left,
.ru-topbar__right {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.ru-icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  background: transparent;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-md);
  color: var(--color-text-secondary);
  cursor: pointer;
  transition: background-color 0.12s ease, border-color 0.12s ease, color 0.12s ease;
}

.ru-icon-btn:hover {
  background: var(--color-surface-subtle);
  border-color: var(--color-border-strong);
  color: var(--color-text-primary);
}

.ru-menu-btn {
  display: none;
}

.ru-topbar__pill {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 34px;
  padding: 0 12px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--color-text-secondary);
  border: 1px solid var(--color-border);
  border-radius: var(--radius-pill);
  background: var(--color-surface);
}

.ru-topbar__pill:hover {
  border-color: var(--color-brand-primary);
  color: var(--color-text-primary);
}

.ru-node-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 34px;
  padding: 0 6px 0 12px;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-pill);
  background: var(--color-surface);
}

.ru-node-pill__select {
  border: none;
  background: transparent;
  color: var(--color-text-primary);
  font-family: var(--font-sans);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  padding-right: 4px;
  outline: none;
}

.ru-node-pill__select option {
  background: var(--color-surface);
  color: var(--color-text-primary);
}

.ru-node-pill__refresh {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border: none;
  border-radius: 50%;
  background: transparent;
  color: var(--color-text-muted);
  cursor: pointer;
}

.ru-node-pill__refresh:hover:not(:disabled) {
  background: var(--color-surface-subtle);
  color: var(--color-text-primary);
}

.ru-spin-icon {
  animation: ru-spin 0.8s linear infinite;
}

.ru-user-chip {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding-left: var(--space-2);
  border-left: 1px solid var(--color-border);
}

.ru-user-avatar {
  width: 32px;
  height: 32px;
  border-radius: 50%;
  background: var(--color-brand-primary);
  color: var(--color-on-brand);
  font-size: 13px;
  font-weight: 800;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.ru-user-meta {
  display: flex;
  flex-direction: column;
  line-height: 1.15;
}

.ru-user-chip__name {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--color-text-primary);
}

.ru-user-chip__role {
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--color-text-muted);
}

.ru-user-chip__signout:hover {
  border-color: var(--color-brand-primary);
  color: var(--color-brand-bright);
}

.ru-content {
  width: 100%;
  max-width: var(--content-max-width);
  margin: 0 auto;
  padding: var(--space-6);
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
}

.ru-backdrop {
  display: none;
}

@media (max-width: 1023px) {
  .ru-main-wrap {
    margin: 0;
    border: none;
    border-radius: 0;
    min-height: 100vh;
  }

  .ru-sidebar {
    position: fixed;
    top: 0;
    left: 0;
    bottom: 0;
    width: var(--sidebar-width);
    z-index: 40;
    border-right: 1px solid var(--color-border);
    transform: translateX(-100%);
    transition: transform 0.16s ease;
    height: 100vh;
  }

  .ru-sidebar--open {
    transform: translateX(0);
  }

  .ru-sidebar__close {
    display: inline-flex;
    min-width: 38px;
    min-height: 38px;
    align-items: center;
    justify-content: center;
  }

  .ru-backdrop {
    display: block;
    position: fixed;
    inset: 0;
    background: rgba(9, 10, 13, 0.7);
    z-index: 30;
  }

  .ru-rail-btn {
    display: none;
  }

  .ru-menu-btn {
    display: inline-flex;
    min-width: 40px;
    min-height: 40px;
  }

  .ru-topbar {
    padding: 0 var(--space-4);
  }

  .ru-topbar__jobs-link,
  .ru-user-meta {
    display: none;
  }

  .ru-content {
    padding: var(--space-4);
  }
}

@media (max-width: 639px) {
  .ru-node-pill__select {
    max-width: 130px;
  }
}
</style>
