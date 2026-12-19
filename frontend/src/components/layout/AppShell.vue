<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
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
  RefreshCw,
  Server,
  Settings,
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

const navGroups: NavGroup[] = [
  {
    heading: "Overview",
    items: [
      { label: "Dashboard", to: "/", icon: LayoutDashboard },
      { label: "Servers", to: "/servers", icon: Server },
      { label: "Monitoring", to: "/monitoring", icon: Activity },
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

function isActive(to: string): boolean {
  if (to === "/") return route.path === "/";
  return route.path === to || route.path.startsWith(`${to}/`);
}

function closeDrawer(): void {
  mobileDrawerOpen.value = false;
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
  <div v-else class="ru-shell">
    <div
      v-if="mobileDrawerOpen"
      class="ru-backdrop"
      aria-hidden="true"
      @click="closeDrawer"
    />

    <aside
      class="ru-sidebar"
      :class="{ 'ru-sidebar--open': mobileDrawerOpen }"
      aria-label="Primary navigation"
    >
      <div class="ru-sidebar__brand">
        <div class="ru-brand-mark" aria-hidden="true" />
        <span class="ru-brand-text">RED UNION</span>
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
          <div class="ru-nav__heading">{{ group.heading }}</div>
          <RouterLink
            v-for="item in group.items"
            :key="item.to"
            :to="item.to"
            class="ru-nav__link"
            :class="{ 'ru-nav__link--active': isActive(item.to) }"
            :aria-current="isActive(item.to) ? 'page' : undefined"
            @click="closeDrawer"
          >
            <component :is="item.icon" :size="16" class="ru-nav__icon" aria-hidden="true" />
            <span class="ru-nav__label">{{ item.label }}</span>
          </RouterLink>
        </div>
      </nav>

      <div class="ru-sidebar__footer">
        <div class="ru-sidebar__status">
          <span
            class="ru-status-dot"
            :class="fleet.health?.status === 'ok' ? 'ru-status-dot--ok' : 'ru-status-dot--down'"
            aria-hidden="true"
          />
          <span>
            {{ fleet.health?.status === "ok" ? "Control Plane online" : "Control Plane offline" }}
          </span>
        </div>
        <div class="ru-sidebar__version ru-mono">v{{ fleet.health?.version ?? "0.1.0" }}</div>
      </div>
    </aside>

    <div class="ru-main-wrap">
      <header class="ru-topbar">
        <div class="ru-topbar__left">
          <button
            type="button"
            class="ru-menu-btn"
            aria-label="Open navigation menu"
            @click="mobileDrawerOpen = true"
          >
            <Menu :size="20" />
          </button>

          <label for="node-context-select" class="ru-eyebrow ru-topbar__context-label">
            Node Context
          </label>
          <select
            id="node-context-select"
            v-model="fleet.selectedNodeId"
            class="ru-select ru-topbar__select"
          >
            <option value="all">All Nodes ({{ fleet.nodes.length }})</option>
            <option v-for="node in fleet.nodes" :key="node.id" :value="node.id">
              {{ node.hostname }} ({{ node.role.toUpperCase() }})
            </option>
          </select>
        </div>

        <div class="ru-topbar__right">
          <RouterLink to="/jobs" class="ru-topbar__jobs-link">
            <span class="ru-status-dot ru-status-dot--ok" aria-hidden="true" />
            Active Jobs:
            <strong class="ru-mono">{{ fleet.activeJobsCount }}</strong>
          </RouterLink>

          <button
            type="button"
            class="ru-btn ru-btn--secondary ru-btn--sm"
            :disabled="fleet.loading"
            @click="fleet.refreshAll()"
          >
            <RefreshCw :size="14" aria-hidden="true" />
            <span>{{ fleet.loading ? "Syncing..." : "Refresh" }}</span>
          </button>

          <div v-if="fleet.currentUser" class="ru-user-chip">
            <span class="ru-user-chip__name ru-mono">{{ fleet.currentUser.username }}</span>
            <span class="ru-badge" :class="fleet.currentUser.role === 'admin' ? 'ru-badge--role-master' : 'ru-badge--role-agent'">
              {{ fleet.currentUser.role.toUpperCase() }}
            </span>
            <button
              type="button"
              class="ru-user-chip__signout"
              aria-label="Sign out"
              title="Sign out"
              @click="fleet.logout()"
            >
              <LogOut :size="14" />
            </button>
          </div>
          <RouterLink v-else to="/login" class="ru-btn ru-btn--dark ru-btn--sm">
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
  background: var(--color-canvas);
}

.ru-sidebar {
  width: var(--sidebar-width);
  flex-shrink: 0;
  background: var(--color-chrome-bg);
  color: var(--color-chrome-text);
  border-right: 1px solid var(--color-chrome-border);
  display: flex;
  flex-direction: column;
  position: sticky;
  top: 0;
  height: 100vh;
}

.ru-sidebar__brand {
  height: var(--topbar-height);
  padding: 0 var(--space-4);
  display: flex;
  align-items: center;
  gap: var(--space-3);
  border-bottom: 1px solid var(--color-chrome-border);
  flex-shrink: 0;
}

.ru-brand-mark {
  width: 14px;
  height: 14px;
  background: var(--color-brand-primary);
  border-radius: var(--radius-sm);
  flex-shrink: 0;
}

.ru-brand-text {
  font-size: 14px;
  font-weight: 700;
  letter-spacing: 0.08em;
  color: #ffffff;
}

.ru-sidebar__close {
  display: none;
  margin-left: auto;
  background: transparent;
  border: none;
  color: var(--color-chrome-text-muted);
  cursor: pointer;
  padding: var(--space-2);
}

.ru-nav {
  flex: 1;
  padding: var(--space-4) 0;
  overflow-y: auto;
}

.ru-nav__group + .ru-nav__group {
  margin-top: var(--space-5);
}

.ru-nav__heading {
  padding: 0 var(--space-4) var(--space-2);
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.07em;
  color: var(--color-chrome-text-muted);
}

.ru-nav__link {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--space-3);
  padding: 9px var(--space-4);
  color: var(--color-chrome-text-muted);
  font-size: 14px;
  font-weight: 500;
  border-left: 3px solid transparent;
  transition: background-color 0.12s ease, color 0.12s ease;
}

.ru-nav__link:hover {
  background: var(--color-chrome-hover);
  color: #ffffff;
}

.ru-nav__link--active {
  background: var(--color-chrome-surface);
  border-left-color: var(--color-brand-primary);
  color: #ffffff;
  font-weight: 600;
}

.ru-nav__label {
  flex: 1;
}

.ru-sidebar__footer {
  padding: var(--space-3) var(--space-4);
  border-top: 1px solid var(--color-chrome-border);
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.ru-sidebar__version {
  font-size: 11px;
  color: var(--color-chrome-text-muted);
  padding-left: 16px;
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

.ru-status-dot--down {
  background: var(--color-brand-primary);
}

.ru-main-wrap {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.ru-topbar {
  height: var(--topbar-height);
  padding: 0 var(--space-6);
  background: var(--color-surface);
  border-bottom: 1px solid var(--color-border);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
  position: sticky;
  top: 0;
  z-index: 20;
}

.ru-topbar__left,
.ru-topbar__right {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.ru-menu-btn {
  display: none;
  align-items: center;
  justify-content: center;
  min-width: 44px;
  min-height: 44px;
  background: transparent;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-md);
  color: var(--color-text-primary);
  cursor: pointer;
}

.ru-topbar__select {
  min-height: 34px;
  min-width: 220px;
}

.ru-topbar__jobs-link {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  font-weight: 600;
  color: var(--color-text-secondary);
  padding: 6px 10px;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-md);
  background: var(--color-surface-subtle);
}

.ru-topbar__jobs-link:hover {
  border-color: var(--color-border-strong);
  color: var(--color-text-primary);
}

.ru-user-chip {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  padding-left: var(--space-3);
  border-left: 1px solid var(--color-border);
}

.ru-user-chip__name {
  font-size: 13px;
  font-weight: 600;
  color: var(--color-text-primary);
}

.ru-user-chip__signout {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  background: transparent;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-md);
  color: var(--color-text-secondary);
  cursor: pointer;
}

.ru-user-chip__signout:hover {
  border-color: var(--color-status-critical);
  color: var(--color-status-critical);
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

.ru-backdrop {
  display: none;
}

@media (max-width: 1023px) {
  .ru-sidebar {
    position: fixed;
    top: 0;
    left: 0;
    bottom: 0;
    z-index: 40;
    transform: translateX(-100%);
    transition: transform 0.16s ease;
    height: 100vh;
  }

  .ru-sidebar--open {
    transform: translateX(0);
  }

  .ru-sidebar__close {
    display: inline-flex;
    min-width: 44px;
    min-height: 44px;
    align-items: center;
    justify-content: center;
  }

  .ru-backdrop {
    display: block;
    position: fixed;
    inset: 0;
    background: rgba(17, 18, 20, 0.55);
    z-index: 30;
  }

  .ru-menu-btn {
    display: inline-flex;
  }

  .ru-topbar {
    padding: 0 var(--space-4);
  }

  .ru-topbar__left {
    flex: 1;
    min-width: 0;
  }

  .ru-topbar__select {
    flex: 1;
    min-width: 0;
  }

  .ru-topbar__jobs-link,
  .ru-user-chip__name {
    display: none;
  }

  .ru-content {
    padding: var(--space-4);
  }
}

@media (max-width: 767px) {
  .ru-topbar__context-label {
    display: none;
  }
}
</style>
