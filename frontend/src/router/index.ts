import { createRouter, createWebHistory } from "vue-router";
import DashboardView from "@/modules/dashboard/DashboardView.vue";
import ServersView from "@/modules/servers/ServersView.vue";
import SoftwareCenterView from "@/modules/software-center/SoftwareCenterView.vue";
import PhpRuntimesView from "@/modules/php/PhpRuntimesView.vue";
import WebServersView from "@/modules/webservers/WebServersView.vue";
import DatabasesView from "@/modules/databases/DatabasesView.vue";
import WebsitesView from "@/modules/websites/WebsitesView.vue";
import DnsView from "@/modules/dns/DnsView.vue";
import MonitoringView from "@/modules/monitoring/MonitoringView.vue";
import JobsView from "@/modules/jobs/JobsView.vue";
import HostingOpsView from "@/modules/jobs/HostingOpsView.vue";
import SettingsView from "@/modules/settings/SettingsView.vue";

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: "/", name: "dashboard", component: DashboardView },
    { path: "/servers", name: "servers", component: ServersView },
    { path: "/software-center", name: "software-center", component: SoftwareCenterView },
    { path: "/php", name: "php", component: PhpRuntimesView },
    { path: "/webservers", name: "webservers", component: WebServersView },
    { path: "/databases", name: "databases", component: DatabasesView },
    { path: "/websites", name: "websites", component: WebsitesView },
    { path: "/dns", name: "dns", component: DnsView },
    { path: "/monitoring", name: "monitoring", component: MonitoringView },
    { path: "/jobs", name: "jobs", component: JobsView },
    { path: "/hosting-ops", name: "hosting-ops", component: HostingOpsView },
    { path: "/settings", name: "settings", component: SettingsView },
  ],
});
