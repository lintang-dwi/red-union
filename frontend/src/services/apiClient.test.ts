import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiClientError, controlPlaneApi } from "./apiClient";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("controlPlaneApi", () => {
  it("parses JSON success responses", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ status: "ok" }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );
    const res = await controlPlaneApi.getHealth();
    expect(res).toEqual({ status: "ok" });
  });

  it("handles 204 No Content without JSON parse errors", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(null, { status: 204 })));
    const res = await controlPlaneApi.deleteDnsRecord("tok", "zone-1", "rec-1");
    expect(res).toBeUndefined();
  });

  it("normalizes non-JSON 401/403 errors into ApiClientError", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response("Forbidden", { status: 403 })));
    await expect(controlPlaneApi.updateNodeCapabilities("tok", "n1", {
      roles: ["web"],
      php_versions: [],
      web_servers: [],
      databases: [],
    })).rejects.toMatchObject<Partial<ApiClientError>>({ status: 403 });
  });

  it("encodes dynamic path parameters with encodeURIComponent and sends Bearer header", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ deleted: true }), { status: 200 }),
    );
    vi.stubGlobal("fetch", fetchMock);
    await controlPlaneApi.deleteDnsRecord("my-jwt", "zone/a", "rec 1");
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/v1/dns/zones/zone%2Fa/records/rec%201");
    expect((init.headers as Record<string, string>).Authorization).toBe("Bearer my-jwt");
  });

  it("propagates network failures and AbortError", async () => {
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new DOMException("Aborted", "AbortError")));
    await expect(controlPlaneApi.getHealth()).rejects.toThrow();
  });

  it("parses fragmented SSE chunks, ignores malformed JSON, and supports close()", async () => {
    const encoder = new TextEncoder();
    const stream = new ReadableStream({
      start(controller) {
        controller.enqueue(encoder.encode("event: job_update\ndata: {\"job_id\":\"j1\","));
        controller.enqueue(encoder.encode("\"state\":\"running\"}\n\n"));
        controller.enqueue(encoder.encode("data: {bad-json}\n\n"));
        controller.close();
      },
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(new Response(stream, { status: 200 })),
    );

    const events: unknown[] = [];
    const sub = controlPlaneApi.subscribeJobsStream((ev) => events.push(ev), undefined, "tok");
    await new Promise((r) => setTimeout(r, 20));
    sub.close();
    expect(events).toEqual([{ job_id: "j1", state: "running" }]);
  });
});
