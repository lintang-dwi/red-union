// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import SiteModifyModal from "./SiteModifyModal.vue";
import { SITE_MODIFY_TABS, buildFallbackSiteSettings } from "./siteModify";
import { ApiClientError, controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { SiteSettings, WebsiteDomainEntry, WebsiteRecord } from "@/types/api";

const site: WebsiteRecord = {
  id: "site-1",
  node_id: "node-1",
  domain: "example.com",
  site_slug: "example",
  linux_user: "www",
  document_root: "/www/wwwroot/example.com",
  webserver: "nginx",
  php_version: "8.3",
  fpm_socket: "/run/php/php8.3-fpm-example.sock",
  ssl_enabled: false,
  status: "active",
  created_at: "2026-12-01T10:20:30Z",
};

function makeSettings(overrides: Partial<SiteSettings> = {}): SiteSettings {
  return { ...buildFallbackSiteSettings(site), ...overrides };
}

function setupFleet(): void {
  setActivePinia(createPinia());
  const fleet = useFleetStore();
  fleet.authToken = "token-123";
  fleet.nodes = [
    { id: "node-1", hostname: "master-1", role: "master", status: "online" } as never,
  ];
  fleet.selectedNodeId = "node-1";
}

function mountModal() {
  return mount(SiteModifyModal, {
    props: { site, phpVersions: ["8.2", "8.3"] },
  });
}

describe("SiteModifyModal", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    setupFleet();
    vi.spyOn(controlPlaneApi, "getWebsiteLogs").mockResolvedValue({
      path: "/www/wwwlogs/example.com.log",
      lines: ["127.0.0.1 - - [18/Dec/2026] GET / 200"],
    });
  });

  it("renders the aaPanel title and switches through all 16 tabs", async () => {
    vi.spyOn(controlPlaneApi, "getWebsiteSettings").mockResolvedValue(makeSettings());
    const wrapper = mountModal();
    await flushPromises();

    expect(wrapper.find(".ru-site-modal__title").text()).toBe(
      "Site modification [example.com] -- Time added [2026-12-01 10:20:30]",
    );

    const tabs = wrapper.findAll('[role="tab"]');
    expect(tabs).toHaveLength(16);
    expect(tabs.map((t) => t.text())).toEqual(SITE_MODIFY_TABS.map((t) => t.label));

    for (const tab of SITE_MODIFY_TABS) {
      const button = wrapper
        .findAll(".ru-site-tabs [role='tab']")
        .find((b) => b.text() === tab.label);
      expect(button).toBeDefined();
      await button!.trigger("click");
      await flushPromises();
      expect(wrapper.find(".ru-site-pane__title").text()).toBe(tab.label);
    }
  });

  it("adds a domain row through the API and shows server state", async () => {
    const initial = makeSettings();
    const addedDomain: WebsiteDomainEntry = {
      id: "dom-2",
      domain: "api.example.com",
      port: 8443,
      primary: false,
      operable: true,
    };
    const updated = makeSettings({
      domains: [...initial.domains, addedDomain],
    });
    vi.spyOn(controlPlaneApi, "getWebsiteSettings").mockResolvedValue(initial);
    const addSpy = vi
      .spyOn(controlPlaneApi, "addWebsiteDomain")
      .mockResolvedValue(updated.domains);

    const wrapper = mountModal();
    await flushPromises();

    expect(wrapper.find("tbody").text()).toContain("Inoperable");
    await wrapper.find("#site-domain-input").setValue("api.example.com:8443");
    const addButton = wrapper.findAll(".ru-site-pane button").find((b) => b.text() === "Add");
    await addButton!.trigger("click");
    await flushPromises();

    expect(addSpy).toHaveBeenCalledWith("token-123", "site-1", "api.example.com", 8443);
    expect(wrapper.find("tbody").text()).toContain("api.example.com");
    expect(wrapper.find("tbody").text()).toContain("8443");
    expect(wrapper.find(".ru-site-feedback--success").text()).toContain("saved");
  });

  it("rejects invalid domain input locally without calling the API", async () => {
    vi.spyOn(controlPlaneApi, "getWebsiteSettings").mockResolvedValue(makeSettings());
    const addSpy = vi.spyOn(controlPlaneApi, "addWebsiteDomain");

    const wrapper = mountModal();
    await flushPromises();

    await wrapper.find("#site-domain-input").setValue("https://bad domain");
    await wrapper
      .findAll(".ru-site-pane button")
      .find((b) => b.text() === "Add")!
      .trigger("click");
    await flushPromises();

    expect(addSpy).not.toHaveBeenCalled();
    expect(wrapper.find(".ru-alert").text()).toContain("Fix these entries before adding");
  });

  it("deletes selected secondary domains via removeWebsiteDomains", async () => {
    const secondary: WebsiteDomainEntry = {
      id: "dom-2",
      domain: "www.example.com",
      port: 80,
      primary: false,
      operable: true,
    };
    const initial = makeSettings({
      domains: [
        { id: "dom-1", domain: "example.com", port: 80, primary: true, operable: false },
        secondary,
      ],
    });
    const updated = makeSettings({
      domains: [{ id: "dom-1", domain: "example.com", port: 80, primary: true, operable: false }],
    });
    vi.spyOn(controlPlaneApi, "getWebsiteSettings").mockResolvedValue(initial);
    const removeSpy = vi
      .spyOn(controlPlaneApi, "removeWebsiteDomains")
      .mockResolvedValue(updated.domains);

    const wrapper = mountModal();
    await flushPromises();

    const checkbox = wrapper.find('input[aria-label="Select www.example.com"]');
    expect(checkbox.exists()).toBe(true);
    await checkbox.setValue(true);

    const deleteSelected = wrapper
      .findAll(".ru-site-pane button")
      .find((b) => b.text().includes("Delete Selected"));
    expect(deleteSelected!.text()).toContain("(1)");
    await deleteSelected!.trigger("click");
    await flushPromises();

    expect(removeSpy).toHaveBeenCalledWith("token-123", "site-1", [secondary]);
    expect(wrapper.find("tbody").text()).not.toContain("www.example.com");
  });

  it("shows an honest partial-settings banner and surfaces backend errors when endpoints are missing", async () => {
    vi.spyOn(controlPlaneApi, "getWebsiteSettings").mockRejectedValue(
      new ApiClientError("Not Found", 404),
    );
    const addSpy = vi
      .spyOn(controlPlaneApi, "addWebsiteDomain")
      .mockRejectedValue(new ApiClientError("Not Found", 404));

    const wrapper = mountModal();
    await flushPromises();

    expect(wrapper.find(".ru-site-notice").text()).toContain("Partial settings");
    expect(wrapper.find("tbody").text()).toContain("example.com");

    await wrapper.find("#site-domain-input").setValue("new.example.com");
    await wrapper
      .findAll(".ru-site-pane button")
      .find((b) => b.text() === "Add")!
      .trigger("click");
    await flushPromises();

    expect(addSpy).toHaveBeenCalledWith("token-123", "site-1", "new.example.com", 80);
    const errorBox = wrapper.find(".ru-site-feedback--error");
    expect(errorBox.exists()).toBe(true);
    expect(errorBox.text()).toContain("not available on the backend yet");
    expect(wrapper.findAll("tbody tr")).toHaveLength(1);
  });
});
