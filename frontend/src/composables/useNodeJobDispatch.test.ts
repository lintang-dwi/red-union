import { describe, it, expect, vi, beforeEach } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useNodeJobDispatch } from "./useNodeJobDispatch";
import { useFleetStore } from "@/stores/fleet";

describe("useNodeJobDispatch", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("reports error when no target node is selected and dispatches when selected", async () => {
    const { feedback, errorMsg, dispatch } = useNodeJobDispatch();
    expect(await dispatch("nginx.test", {})).toBeNull();
    expect(errorMsg.value).toBe("No target node selected.");

    const fleet = useFleetStore();
    fleet.nodes = [{ id: "n1", hostname: "master-1", role: "master", status: "online" } as never];
    fleet.selectedNodeId = "n1";
    vi.spyOn(fleet, "dispatchJob").mockResolvedValue({ job: { id: "j-42" } } as never);

    const jobId = await dispatch("nginx.test", {});
    expect(jobId).toBe("j-42");
    expect(feedback.value).toContain("j-42");
    expect(errorMsg.value).toBeNull();
  });
});
