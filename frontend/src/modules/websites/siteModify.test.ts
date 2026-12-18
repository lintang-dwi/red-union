import { describe, expect, it } from "vitest";
import type { WebsiteRecord } from "@/types/api";
import {
  SITE_MODIFY_TABS,
  buildFallbackSiteSettings,
  formatSiteAddedAt,
  formatSiteModifyTitle,
  parseDomainInput,
  parseDomainToken,
} from "./siteModify";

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
  ssl_enabled: true,
  status: "active",
  created_at: "2026-12-01T10:20:30Z",
};

describe("siteModify", () => {
  it("declares the 16 aaPanel site modification tabs in order", () => {
    expect(SITE_MODIFY_TABS).toHaveLength(16);
    expect(SITE_MODIFY_TABS.map((t) => t.label)).toEqual([
      "Domain Manager",
      "Directory",
      "Limit access",
      "URL rewrite",
      "Default document",
      "Config",
      "SSL",
      "PHP version",
      "Web Server",
      "Git Manager",
      "Composer",
      "Redirect",
      "Reverse proxy",
      "Hotlink Protection",
      "Maintenance Mode",
      "Response log",
    ]);
  });

  it("validates single domains, ports, and wildcards", () => {
    expect(parseDomainToken("example.com").value).toEqual({ domain: "example.com", port: 80 });
    expect(parseDomainToken("WWW.Example.com:8443").value).toEqual({
      domain: "www.example.com",
      port: 8443,
    });
    expect(parseDomainToken("*.example.com").value).toEqual({
      domain: "*.example.com",
      port: 80,
    });
    expect(parseDomainToken("https://example.com").error).toContain("Remove the scheme");
    expect(parseDomainToken("example.com/admin").error).toContain("cannot contain");
    expect(parseDomainToken("example.com:70000").error).toContain("between 1 and 65535");
    expect(parseDomainToken("example.com:abc").error).toContain("must be a number");
    expect(parseDomainToken("localhost").value).toEqual({ domain: "localhost", port: 80 });
    expect(parseDomainToken("notadomain").error).toContain("top-level domain");
    expect(parseDomainToken("*.*.example.com").error).not.toBeNull();
  });

  it("parses multi-line domain input and reports duplicates against existing rows", () => {
    const result = parseDomainInput(
      "example.com\napi.example.com:8443\napi.example.com:8443\n*.example.com\nbad domain\n",
      [{ domain: "example.com", port: 80 }],
    );
    expect(result.entries).toEqual([
      { domain: "api.example.com", port: 8443 },
      { domain: "*.example.com", port: 80 },
    ]);
    expect(result.errors).toEqual([
      "Line 1: example.com:80 is already listed.",
      "Line 3: api.example.com:8443 is already listed.",
      "Line 5: Domain cannot contain spaces, paths, or query characters.",
    ]);
  });

  it("builds honest fallback settings from the real website record", () => {
    const settings = buildFallbackSiteSettings(site);
    expect(settings.website_id).toBe("site-1");
    expect(settings.domains).toEqual([
      { domain: "example.com", port: 80, primary: true, operable: false },
    ]);
    expect(settings.directory.site_directory).toBe("/www/wwwroot/example.com");
    expect(settings.webserver).toBe("nginx");
    expect(settings.php_version).toBe("8.3");
    expect(settings.ssl_enabled).toBe(true);
    expect(settings.git.connected).toBe(false);
    expect(settings.config).toBe("");
    expect(settings.config_read_only).toBe(true);
    expect(settings.directory.subdirectory).toBe("");
    expect(settings.ssl_status).toBe("enabled");
    expect(settings.composer.no_dev).toBe(true);
    expect(settings.maintenance.auto_recovery_minutes).toBe(0);
  });

  it("formats the modal title with the site added timestamp", () => {
    expect(formatSiteAddedAt("2026-12-01T10:20:30Z")).toBe("2026-12-01 10:20:30");
    expect(formatSiteModifyTitle(site)).toBe(
      "Site modification [example.com] -- Time added [2026-12-01 10:20:30]",
    );
  });
});
