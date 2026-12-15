import { ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

export function useNodeJobDispatch(defaultError = "Failed to dispatch job.") {
  const fleet = useFleetStore();
  const feedback = ref<string | null>(null);
  const errorMsg = ref<string | null>(null);
  const lastJobId = ref<string | null>(null);

  async function dispatch(
    operation: string,
    parameters: Record<string, unknown>,
  ): Promise<string | null> {
    const target = fleet.targetNodeForAction;
    if (!target) {
      errorMsg.value = "No target node selected.";
      return null;
    }
    feedback.value = null;
    errorMsg.value = null;
    try {
      const res = await fleet.dispatchJob({
        node_id: target.id,
        operation,
        parameters,
      });
      lastJobId.value = res.job.id;
      feedback.value = `Queued ${operation} (job ${res.job.id}) on ${target.hostname}.`;
      return res.job.id;
    } catch (err) {
      errorMsg.value = err instanceof Error ? err.message : defaultError;
      return null;
    }
  }

  return { fleet, feedback, errorMsg, lastJobId, dispatch };
}
