import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiClientError, controlPlaneApi, setUnauthorizedHandler } from "./apiClient";

afterEach(() => {
  setUnauthorizedHandler(null);
  vi.restoreAllMocks();
});

describe("controlPlaneApi", () => {
  it("parses JSON success responses", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ status: "ok", service: "cp", version: "0.1.0", database: "ok" }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );
    const res = await controlPlaneApi.getHealth();
    expect(res.status).toBe("ok");
  });

  it("handles 204 No Content and empty responses without JSON parse errors", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(null, { status: 204 })));
    const res = await controlPlaneApi.deleteDnsRecord("tok", "zone-1", "rec-1");
    expect(res).toBeUndefined();
  });

  it("normalizes non-JSON 403 and JSON 503 node_unavailable errors", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response("Forbidden", { status: 403 })));
    await expect(
      controlPlaneApi.updateNodeCapabilities("tok", "n1", {
        roles: ["web"],
        php_versions: [],
        web_servers: [],
        databases: [],
      }),
    ).rejects.toMatchObject<Partial<ApiClientError>>({ status: 403, isForbidden: true });

    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(
          JSON.stringify({
            error: { code: "node_unavailable", message: "Worker node 'w1' is offline." },
          }),
          { status: 503, headers: { "Content-Type": "application/json" } },
        ),
      ),
    );
    await expect(
      controlPlaneApi.getApplicationStatus("tok", "nginx", "w1"),
    ).rejects.toMatchObject<Partial<ApiClientError>>({
      status: 503,
      code: "node_unavailable",
      isUnavailable: true,
    });
  });

  it("triggers unauthorized handler on 401 when Bearer token was sent", async () => {
    const onUnauth = vi.fn();
    setUnauthorizedHandler(onUnauth);
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ error: { code: "unauthorized", message: "Expired" } }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );

    await expect(controlPlaneApi.listNodes("stale-token")).rejects.toMatchObject<
      Partial<ApiClientError>
    >({ status: 401, isUnauthorized: true });
    expect(onUnauth).toHaveBeenCalledTimes(1);
  });

  it("encodes path segments and query parameters safely and sends Bearer + AbortSignal", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ id: "nginx", path: "p", lines: [] }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );
    vi.stubGlobal("fetch", fetchMock);
    const ac = new AbortController();

    await controlPlaneApi.getApplicationLogs(
      "my-jwt",
      "php/8.3",
      { node_id: "node 1", type: "error", q: "fatal & err" },
      ac.signal,
    );

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe(
      "/api/v1/applications/php%2F8.3/logs?node_id=node+1&type=error&q=fatal+%26+err",
    );
    expect((init.headers as Record<string, string>).Authorization).toBe("Bearer my-jwt");
    expect(init.signal).toBe(ac.signal);
  });

  it("propagates network failures and AbortError", async () => {
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new DOMException("Aborted", "AbortError")));
    await expect(controlPlaneApi.getHealth()).rejects.toThrow();
  });

  it("parses fragmented SSE chunks, ignores malformed JSON, and supports close()", async () => {
    const encoder = new TextEncoder();
    const stream = new ReadableStream({
      start(controller) {
        controller.enqueue(encoder.encode('event: job_update\ndata: {"job_id":"j1",'));
        controller.enqueue(encoder.encode('"state":"running"}\n\n'));
        controller.enqueue(encoder.encode("data: {bad-json}\n\n"));
        controller.close();
      },
    });
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(stream, { status: 200 })));

    const events: unknown[] = [];
    const sub = controlPlaneApi.subscribeJobsStream((ev) => events.push(ev), undefined, "tok");
    await new Promise((r) => setTimeout(r, 20));
    sub.close();
    expect(events).toEqual([{ job_id: "j1", state: "running" }]);
  });
});
