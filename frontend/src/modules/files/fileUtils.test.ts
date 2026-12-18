import { describe, expect, it } from "vitest";
import {
  formatBytes,
  formatTimestamp,
  joinRemotePath,
  splitPathSegments,
  validateEntryName,
  validateMode,
} from "./fileUtils";

describe("fileUtils", () => {
  it("formats byte sizes like aaPanel", () => {
    expect(formatBytes(5)).toBe("5.00 B");
    expect(formatBytes(1024)).toBe("1.00 KB");
    expect(formatBytes(1536)).toBe("1.50 KB");
    expect(formatBytes(1024 * 1024)).toBe("1.00 MB");
    expect(formatBytes(null)).toBe("-");
    expect(formatBytes(undefined)).toBe("-");
  });

  it("formats ISO timestamps as YYYY-MM-DD HH:MM:SS", () => {
    expect(formatTimestamp("2026-12-18T09:30:45Z")).toBe("2026-12-18 09:30:45");
    expect(formatTimestamp(null)).toBe("-");
  });

  it("validates file and directory names", () => {
    expect(validateEntryName("index.php")).toBeNull();
    expect(validateEntryName("")).toBe("Name is required.");
    expect(validateEntryName(".")).toBe("Name cannot be '.' or '..'.");
    expect(validateEntryName("..")).toBe("Name cannot be '.' or '..'.");
    expect(validateEntryName("a/b")).toBe("Name cannot contain path separators.");
    expect(validateEntryName("a\\b")).toBe("Name cannot contain path separators.");
    expect(validateEntryName("x".repeat(256))).toBe("Name is too long.");
  });

  it("validates octal permission modes", () => {
    expect(validateMode("755")).toBeNull();
    expect(validateMode("0644")).toBeNull();
    expect(validateMode("999")).toContain("octal permission");
    expect(validateMode("75")).toContain("octal permission");
    expect(validateMode("rwx")).toContain("octal permission");
  });

  it("joins remote paths and splits segments for breadcrumbs", () => {
    expect(joinRemotePath("/www", "wwwroot")).toBe("/www/wwwroot");
    expect(joinRemotePath("/www/", "/assets")).toBe("/www/assets");
    expect(splitPathSegments("/www/wwwroot/example.com")).toEqual([
      { label: "www", path: "/www" },
      { label: "wwwroot", path: "/www/wwwroot" },
      { label: "example.com", path: "/www/wwwroot/example.com" },
    ]);
  });
});
