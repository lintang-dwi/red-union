// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import FilesView from "./FilesView.vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { FileEntry, FileListResponse } from "@/types/api";

const dirEntry: FileEntry = {
  name: "wwwroot",
  path: "/www/wwwroot",
  entry_type: "dir",
  protected: false,
  mode: "755",
  owner: "root",
  size_bytes: null,
  modified_at: "2026-12-18T08:00:00Z",
};

const fileEntry: FileEntry = {
  name: "disk.pl",
  path: "/www/disk.pl",
  entry_type: "file",
  protected: false,
  mode: "644",
  owner: "root",
  size_bytes: 5,
  modified_at: "2026-12-18T08:00:00Z",
};

const nestedFile: FileEntry = {
  name: "index.php",
  path: "/www/wwwroot/index.php",
  entry_type: "file",
  protected: true,
  mode: "644",
  owner: "www",
  size_bytes: 2048,
  modified_at: "2026-12-18T09:00:00Z",
};

function setupFleet(): void {
  setActivePinia(createPinia());
  const fleet = useFleetStore();
  fleet.authToken = "token-123";
  fleet.nodes = [
    {
      id: "node-1",
      hostname: "master-1",
      role: "master",
      status: "online",
    } as never,
  ];
  fleet.selectedNodeId = "node-1";
}

function mockListing(): ReturnType<typeof vi.spyOn> {
  return vi.spyOn(controlPlaneApi, "listFiles").mockImplementation(async (_token, params) => {
    const response: FileListResponse = {
      node_id: params.node_id,
      path: params.path,
      parent_path: params.path === "/www" ? "/" : "/www",
      entries: params.path === "/www" ? [dirEntry, fileEntry] : params.path === "/www/wwwroot" ? [nestedFile] : [],
      total_directories: params.path === "/www" ? 1 : 0,
      total_files: params.path === "/www" ? 1 : 1,
      total_size_bytes: null,
    };
    return response;
  });
}

describe("FilesView", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    setupFleet();
    vi.spyOn(controlPlaneApi, "listFileRoots").mockResolvedValue({
      roots: [{ id: "www", label: "Web root", path: "/www" }],
    });
  });

  it("renders aaPanel-style columns, rows, sizes, and footer totals", async () => {
    mockListing();
    const wrapper = mount(FilesView);
    await flushPromises();

    const headers = wrapper.findAll("thead th").map((th) => th.text());
    expect(headers).toEqual([
      "",
      "File Name",
      "Protected",
      "Owner",
      "Size",
      "Modified Time",
      "Ps",
      "Operation",
    ]);

    const text = wrapper.text();
    expect(text).toContain("wwwroot");
    expect(text).toContain("disk.pl");
    expect(text).toContain("Unprotected");
    expect(text).toContain("755 / root");
    expect(text).toContain("644 / root");
    expect(text).toContain("5.00 B");
    expect(text).toContain("Calculate");
    expect(text).toContain("Total 1 directories, 1 files, File size:");
  });

  it("navigates into directories and updates the breadcrumb", async () => {
    const listSpy = mockListing();
    const wrapper = mount(FilesView);
    await flushPromises();

    const folderButton = wrapper.findAll("button").find((b) => b.text().includes("wwwroot"));
    expect(folderButton).toBeDefined();
    await folderButton!.trigger("click");
    await flushPromises();

    expect(listSpy).toHaveBeenLastCalledWith("token-123", {
      node_id: "node-1",
      path: "/www/wwwroot",
      search: undefined,
      include_subdirs: undefined,
    });
    expect(wrapper.text()).toContain("index.php");
    expect(wrapper.find(".ru-files-crumb--active").text()).toBe("wwwroot");
    expect(wrapper.text()).toContain("Total 0 directories, 1 files");
  });

  it("opens the New Directory dialog and creates a folder via the API", async () => {
    mockListing();
    const mkdirSpy = vi.spyOn(controlPlaneApi, "createDirectory").mockResolvedValue({ path: "/www/assets" });
    const wrapper = mount(FilesView);
    await flushPromises();

    const newButton = wrapper.findAll("button").find((b) => b.text().trim().startsWith("New"));
    await newButton!.trigger("click");
    const newDirItem = wrapper
      .findAll('[role="menuitem"]')
      .find((b) => b.text().includes("New Directory"));
    await newDirItem!.trigger("click");

    expect(wrapper.find(".ru-files-dialog__title").text()).toBe("New Directory");
    const input = wrapper.find(".ru-files-dialog input.ru-files-input");
    await input.setValue("assets");
    await wrapper.find(".ru-files-dialog form, form.ru-files-dialog").trigger("submit");
    await flushPromises();

    expect(mkdirSpy).toHaveBeenCalledWith("token-123", "node-1", "/www/assets");
    expect(wrapper.find(".ru-files-dialog").exists()).toBe(false);
    expect(wrapper.text()).toContain("Created directory assets.");
  });

  it("validates the new directory name before calling the API", async () => {
    mockListing();
    const mkdirSpy = vi.spyOn(controlPlaneApi, "createDirectory");
    const wrapper = mount(FilesView);
    await flushPromises();

    const newButton = wrapper.findAll("button").find((b) => b.text().trim().startsWith("New"));
    await newButton!.trigger("click");
    await wrapper
      .findAll('[role="menuitem"]')
      .find((b) => b.text().includes("New Directory"))!
      .trigger("click");
    await wrapper.find(".ru-files-dialog input.ru-files-input").setValue("bad/name");
    await wrapper.find("form.ru-files-dialog").trigger("submit");
    await flushPromises();

    expect(mkdirSpy).not.toHaveBeenCalled();
    expect(wrapper.find(".ru-files-dialog").text()).toContain("cannot contain path separators");
  });

  it("confirms deletion and calls deleteFileEntries with selected paths", async () => {
    mockListing();
    const deleteSpy = vi
      .spyOn(controlPlaneApi, "deleteFileEntries")
      .mockResolvedValue({ deleted: true });
    const wrapper = mount(FilesView);
    await flushPromises();

    const deleteButton = wrapper.find('button[aria-label="Delete disk.pl"]');
    expect(deleteButton.exists()).toBe(true);
    await deleteButton.trigger("click");
    expect(wrapper.find(".ru-files-dialog__title").text()).toBe("Delete 1 item(s)");

    const confirm = wrapper
      .findAll(".ru-files-dialog button")
      .find((b) => b.text() === "Delete");
    expect(confirm).toBeDefined();
    await wrapper.find("form.ru-files-dialog").trigger("submit");
    await flushPromises();

    expect(deleteSpy).toHaveBeenCalledWith("token-123", "node-1", ["/www/disk.pl"], false);
    expect(wrapper.text()).toContain("Deleted 1 item(s).");
  });

  it("supports full Ubuntu root navigation from shortcut roots up to /", async () => {
    vi.spyOn(controlPlaneApi, "listFileRoots").mockResolvedValue({
      roots: [
        { id: "/", label: "Ubuntu root (/)", path: "/" },
        { id: "/var/www/red-union", label: "Red Union web (/var/www/red-union)", path: "/var/www/red-union" },
        { id: "/etc", label: "System config (/etc)", path: "/etc" },
      ],
    });
    const listSpy = vi.spyOn(controlPlaneApi, "listFiles").mockImplementation(async (_token, params) => {
      const parentMap: Record<string, string | null> = {
        "/": null,
        "/var/www/red-union": "/var/www",
        "/var/www": "/var",
        "/etc": "/",
      };
      return {
        node_id: params.node_id,
        path: params.path,
        parent_path: parentMap[params.path] ?? "/",
        entries: [],
        total_directories: 0,
        total_files: 0,
        total_size_bytes: null,
      };
    });

    const wrapper = mount(FilesView);
    await flushPromises();
    expect(listSpy).toHaveBeenLastCalledWith("token-123", {
      node_id: "node-1",
      path: "/",
      search: undefined,
      include_subdirs: undefined,
    });

    const folderRes = wrapper.find('button[aria-label="Go to parent directory"]');
    expect((folderRes.element as HTMLButtonElement).disabled).toBe(true);

    const rootCrumb = wrapper.findAll("button.ru-files-crumb").find((b) => b.text() === "Root dir");
    await rootCrumb!.trigger("click");
    await flushPromises();
    expect(listSpy).toHaveBeenLastCalledWith("token-123", {
      node_id: "node-1",
      path: "/",
      search: undefined,
      include_subdirs: undefined,
    });
  });
});
