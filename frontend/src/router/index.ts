import { createRouter, createWebHistory } from "vue-router";
import { useFleetStore } from "@/stores/fleet";
import DashboardView from "@/modules/dashboard/DashboardView.vue";
import ServersView from "@/modules/servers/ServersView.vue";
import SoftwareCenterView from "@/modules/software-center/SoftwareCenterView.vue";
import DatabasesView from "@/modules/databases/DatabasesView.vue";
import WebsitesView from "@/modules/websites/WebsitesView.vue";
import FilesView from "@/modules/files/FilesView.vue";
import MonitoringView from "@/modules/monitoring/MonitoringView.vue";
import SecurityView from "@/modules/security/SecurityView.vue";
import JobsView from "@/modules/jobs/JobsView.vue";
import HostingOpsView from "@/modules/jobs/HostingOpsView.vue";
import SettingsView from "@/modules/settings/SettingsView.vue";
import LoginView from "@/modules/auth/LoginView.vue";

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: "/login", name: "login", component: LoginView, meta: { public: true } },
    { path: "/", name: "dashboard", component: DashboardView },
    { path: "/servers", name: "servers", component: ServersView },
    { path: "/software-center", name: "software-center", component: SoftwareCenterView },
    { path: "/php", redirect: "/software-center" },
    { path: "/webservers", redirect: "/software-center" },
    { path: "/databases", name: "databases", component: DatabasesView },
    { path: "/websites", name: "websites", component: WebsitesView },
    { path: "/files", name: "files", component: FilesView },
    { path: "/monitoring", name: "monitoring", component: MonitoringView },
    { path: "/security", name: "security", component: SecurityView },
    { path: "/jobs", name: "jobs", component: JobsView },
    { path: "/hosting-ops", name: "hosting-ops", component: HostingOpsView },
    { path: "/settings", name: "settings", component: SettingsView },
  ],
});

// RBAC entry guard: every non-public route requires an authenticated session.
router.beforeEach((to) => {
  const fleet = useFleetStore();

  if (to.meta.public) {
    if (to.name === "login" && fleet.authToken) {
      return { name: "dashboard" };
    }
    return true;
  }

  if (!fleet.authToken) {
    return { name: "login", query: { redirect: to.fullPath } };
  }

  return true;
});
