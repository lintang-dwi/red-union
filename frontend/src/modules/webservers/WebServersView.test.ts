// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import WebServersView from "./WebServersView.vue";
import { useFleetStore } from "@/stores/fleet";

describe("WebServersView Apache Virtual Host workflows", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("dispatches apache.vhost_upsert, enable, disable, and confirmed delete", async () => {
    const fleet = useFleetStore();
    fleet.nodes = [
      {
        id: "node-1",
        hostname: "master-1",
        role: "master",
        status: "online",
      } as never,
    ];
    fleet.selectedNodeId = "node-1";
    const dispatchSpy = vi
      .spyOn(fleet, "dispatchJob")
      .mockResolvedValue({ job: { id: "job-123" } } as never);
    const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);

    const wrapper = mount(WebServersView);

    const nameInput = wrapper.find('input[placeholder="Managed vhost name (e.g. site_a)"]');
    const domainInput = wrapper.find('input[placeholder="ServerName (e.g. site-a.example.com)"]');
    await nameInput.setValue("site_a");
    await domainInput.setValue("site-a.example.com");

    const saveBtn = wrapper.findAll("button").find((b) => b.text() === "Save VHost");
    expect(saveBtn).toBeDefined();
    await saveBtn!.trigger("click");
    expect(dispatchSpy).toHaveBeenCalledWith({
      node_id: "node-1",
      operation: "apache.vhost_upsert",
      parameters: {
        name: "site_a",
        server_name: "site-a.example.com",
        listen_port: 80,
        document_root: "/var/www/",
        php_fpm_socket: null,
      },
    });

    const apacheEnableBtn = wrapper
      .findAll("button")
      .filter((b) => b.text() === "Enable")
      .at(1);
    await apacheEnableBtn!.trigger("click");
    expect(dispatchSpy).toHaveBeenCalledWith({
      node_id: "node-1",
      operation: "apache.vhost_enable",
      parameters: { name: "site_a" },
    });

    const apacheDisableBtn = wrapper
      .findAll("button")
      .filter((b) => b.text() === "Disable")
      .at(1);
    await apacheDisableBtn!.trigger("click");
    expect(dispatchSpy).toHaveBeenCalledWith({
      node_id: "node-1",
      operation: "apache.vhost_disable",
      parameters: { name: "site_a" },
    });

    const deleteBtn = wrapper.findAll("button").find((b) => b.text() === "Delete");
    await deleteBtn!.trigger("click");
    expect(confirmSpy).toHaveBeenCalled();
    expect(dispatchSpy).toHaveBeenCalledWith({
      node_id: "node-1",
      operation: "apache.vhost_delete",
      parameters: { name: "site_a" },
    });
  });
});
