// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import SiteModifyModal from "./SiteModifyModal.vue";
import { buildFallbackSiteSettings } from "./siteModify";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { SiteSettings, WebsiteRecord } from "@/types/api";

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
  return {
    ...buildFallbackSiteSettings(site),
    domains: [
      { id: "dom-1", domain: "example.com", port: 80, primary: true, operable: true },
      { id: "dom-2", domain: "www.example.com", port: 80, operable: true },
      { id: "dom-3", domain: "*.example.com", port: 80, wildcard: true, operable: false },
    ],
    ...overrides,
  };
}

const issuedSsl: Partial<SiteSettings> = {
  ssl_enabled: true,
  ssl_status: "issued",
  ssl_certificate_path: "/etc/letsencrypt/live/example.com/fullchain.pem",
  ssl_key_path: "/etc/letsencrypt/live/example.com/privkey.pem",
  ssl_issuer: "Let's Encrypt",
  ssl_note: "Certificate active",
  ssl_certificate_present: true,
  ssl_not_before: "2026-12-01T00:00:00Z",
  ssl_not_after: "2027-03-01T00:00:00Z",
  ssl_days_remaining: 73,
  ssl_covered_domains: ["example.com", "www.example.com"],
  ssl_renewable: true,
};

function setupFleet(): void {
  setActivePinia(createPinia());
  const fleet = useFleetStore();
  fleet.authToken = "token-123";
  fleet.nodes = [
    { id: "node-1", hostname: "master-1", role: "master", status: "online" } as never,
  ];
  fleet.selectedNodeId = "node-1";
}

async function openSslTab(settings: SiteSettings) {
  vi.spyOn(controlPlaneApi, "getWebsiteSettings").mockResolvedValue(settings);
  const wrapper = mount(SiteModifyModal, {
    props: { site, phpVersions: ["8.2", "8.3"] },
  });
  await flushPromises();
  const sslTab = wrapper
    .findAll(".ru-site-tabs [role='tab']")
    .find((b) => b.text() === "SSL");
  expect(sslTab).toBeDefined();
  await sslTab!.trigger("click");
  await flushPromises();
  return wrapper;
}

describe("SslPane", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    setupFleet();
  });

  it("selects the primary domain by default, disables wildcard domains, and posts email/domains on apply", async () => {
    const issueSpy = vi.spyOn(controlPlaneApi, "issueWebsiteSsl").mockResolvedValue({
      id: "job-ssl-1",
      idempotency_key: "k",
      node_id: "node-1",
      operation: "website.issue_ssl",
      state: "queued",
      actor: "admin",
      created_at: "2026-12-18T00:00:00Z",
      completed_at: null,
      error_summary: null,
    });
    const wrapper = await openSslTab(makeSettings());

    const leTab = wrapper.findAll("[role='tab']").find((b) => b.text() === "Let's Encrypt");
    expect(leTab).toBeDefined();
    await leTab!.trigger("click");
    await flushPromises();

    const primary = wrapper.find('input[aria-label="Include domain example.com"]');
    const secondary = wrapper.find('input[aria-label="Include domain www.example.com"]');
    const wildcard = wrapper.find('input[aria-label="Include domain *.example.com"]');
    expect((primary.element as HTMLInputElement).checked).toBe(true);
    expect((secondary.element as HTMLInputElement).checked).toBe(false);
    expect((secondary.element as HTMLInputElement).disabled).toBe(false);
    expect((wildcard.element as HTMLInputElement).disabled).toBe(true);
    expect((wildcard.element as HTMLInputElement).checked).toBe(false);

    const emailInput = wrapper.find("#ssl-email");
    expect((emailInput.element as HTMLInputElement).value).toBe("admin@example.com");
    await emailInput.setValue("ops@example.com");
    await secondary.setValue(true);

    const applyButton = wrapper
      .findAll("button")
      .find((b) => b.text().includes("Apply Let's Encrypt"));
    expect(applyButton).toBeDefined();
    await applyButton!.trigger("click");
    await flushPromises();

    expect(issueSpy).toHaveBeenCalledWith("token-123", "site-1", "ops@example.com", [
      "example.com",
      "www.example.com",
    ]);
    expect(wrapper.text()).toContain("job-ssl-1");
  });

  it("renders issued certificate details from backend fields", async () => {
    const wrapper = await openSslTab(makeSettings(issuedSsl));

    const badge = wrapper.find('[data-testid="ssl-status-badge"]');
    expect(badge.text()).toContain("Issued");
    const text = wrapper.text();
    expect(text).toContain("Let's Encrypt");
    expect(text).toContain("2026-12-01");
    expect(text).toContain("2027-03-01");
    expect(text).toContain("73 days remaining");
    expect(text).toContain("www.example.com");
    expect(text).toContain("/etc/letsencrypt/live/example.com/fullchain.pem");
    expect(text).toContain("/etc/letsencrypt/live/example.com/privkey.pem");
    expect(text).toContain("Current Certs - [Deployed]");
  });

  it("renews via the renew endpoint and disables via PUT enabled:false", async () => {
    const renewSpy = vi.spyOn(controlPlaneApi, "renewWebsiteSsl").mockResolvedValue({
      id: "job-renew-1",
      queued: true,
    });
    const saveSpy = vi.spyOn(controlPlaneApi, "saveSiteSsl").mockResolvedValue({
      ...issuedSsl,
      enabled: false,
      status: "disabled",
      certificate_present: true,
      certificate_path: "/etc/letsencrypt/live/example.com/fullchain.pem",
      key_path: "/etc/letsencrypt/live/example.com/privkey.pem",
      issuer: "Let's Encrypt",
      note: "Disabled",
      covered_domains: ["example.com"],
      renewable: false,
    } as never);

    const wrapper = await openSslTab(makeSettings(issuedSsl));

    const renewButton = wrapper
      .findAll("button")
      .find((b) => b.text().includes("Renew SSL"));
    expect(renewButton).toBeDefined();
    expect((renewButton!.element as HTMLButtonElement).disabled).toBe(false);
    await renewButton!.trigger("click");
    await flushPromises();
    expect(renewSpy).toHaveBeenCalledWith("token-123", "site-1");
    expect(wrapper.text()).toContain("job-renew-1");

    const disableButton = wrapper
      .findAll("button")
      .find((b) => b.text().includes("Disable SSL"));
    expect(disableButton).toBeDefined();
    await disableButton!.trigger("click");
    await flushPromises();
    expect(saveSpy).toHaveBeenCalledWith("token-123", "site-1", false);
  });

  it("disables renew when no certificate exists and does not show Disable SSL when disabled", async () => {
    const wrapper = await openSslTab(
      makeSettings({
        ssl_enabled: false,
        ssl_status: "disabled",
        ssl_certificate_path: null,
        ssl_key_path: null,
        ssl_issuer: null,
        ssl_certificate_present: false,
        ssl_renewable: false,
        ssl_covered_domains: [],
      }),
    );

    const badge = wrapper.find('[data-testid="ssl-status-badge"]');
    expect(badge.text()).toContain("Disabled");
    const renewButton = wrapper
      .findAll("button")
      .find((b) => b.text().includes("Renew SSL"));
    expect((renewButton!.element as HTMLButtonElement).disabled).toBe(true);
    const disableButton = wrapper
      .findAll("button")
      .find((b) => b.text().includes("Disable SSL"));
    expect(disableButton).toBeUndefined();
    expect(wrapper.text()).toContain("Current Certs - [Not Deployed]");
  });

  it("validates email and requires at least one selected domain before applying", async () => {
    const issueSpy = vi.spyOn(controlPlaneApi, "issueWebsiteSsl");
    const wrapper = await openSslTab(makeSettings());
    const leTab = wrapper.findAll("[role='tab']").find((b) => b.text() === "Let's Encrypt");
    await leTab!.trigger("click");
    await flushPromises();

    await wrapper.find("#ssl-email").setValue("not-an-email");
    const applyButton = wrapper
      .findAll("button")
      .find((b) => b.text().includes("Apply Let's Encrypt"));
    await applyButton!.trigger("click");
    await flushPromises();
    expect(issueSpy).not.toHaveBeenCalled();
    expect(wrapper.text()).toContain("valid email");

    await wrapper.find("#ssl-email").setValue("ops@example.com");
    const primary = wrapper.find('input[aria-label="Include domain example.com"]');
    await primary.setValue(false);
    await applyButton!.trigger("click");
    await flushPromises();
    expect(issueSpy).not.toHaveBeenCalled();
    expect(wrapper.text()).toContain("at least one non-wildcard domain");
  });
});
