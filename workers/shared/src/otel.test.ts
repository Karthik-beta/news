import { afterEach, describe, expect, it, vi } from "vitest";
import { observed, routeOf, spanBody } from "./otel";

afterEach(() => vi.unstubAllGlobals());

const facts = {
  service: "news-api",
  method: "PUT",
  route: "/v1/pages/{id}",
  status: 200,
  startMs: 1000,
  durationMs: 42,
};

describe("routeOf", () => {
  it("replaces IDs, so a span never holds a page's path", () => {
    expect(routeOf("/v1/pages/apple-fy26/withdraw")).toBe("/v1/pages/{id}/withdraw");
    expect(routeOf("/2026/12/apple-fy26-q4/index.md")).toBe("/{yyyy}/{mm}/{slug}/index.md");
    expect(routeOf("/entity/company%3Aapple")).toBe("/entity/{id}");
    expect(routeOf("/latest")).toBe("/latest");
  });
});

describe("spanBody", () => {
  it("is an OTLP span tagged with the deployment and carrying only the request facts", () => {
    const body = spanBody({ NEWS_DEPLOYMENT: "local" }, { ...facts, bytes: 512, cache: "hit" });
    const span = body.resourceSpans[0]?.scopeSpans[0]?.spans[0];
    const attrs = Object.fromEntries(
      span?.attributes.map((a) => [a.key, "stringValue" in a.value ? a.value.stringValue : a.value.intValue]) ?? [],
    );
    expect(body.resourceSpans[0]?.resource.attributes).toContainEqual({
      key: "deployment.environment",
      value: { stringValue: "local" },
    });
    expect(span?.name).toBe("PUT /v1/pages/{id}");
    expect(BigInt(span?.endTimeUnixNano ?? 0) - BigInt(span?.startTimeUnixNano ?? 0)).toBe(42_000_000n);
    expect(attrs).toEqual({
      "http.request.method": "PUT",
      "http.route": "/v1/pages/{id}",
      "http.response.status_code": "200",
      duration_ms: "42",
      "http.response.body.size": "512",
      cache: "hit",
    });
    expect(span?.traceId).toMatch(/^[0-9a-f]{32}$/);
    expect(span?.status.code).toBe(1);
    expect(spanBody({}, { ...facts, status: 503 }).resourceSpans[0]?.scopeSpans[0]?.spans[0]?.status.code).toBe(2);
  });
});

describe("observed", () => {
  const request = new Request("https://x.test/v1/pages/secret-id?token=abc", { method: "PUT" });
  const ctx = () => {
    const pending: Promise<unknown>[] = [];
    return { pending, waitUntil: (p: Promise<unknown>) => void pending.push(p) };
  };

  it("sends nothing when no collector is configured", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    const res = await observed("news-api", {}, ctx(), request, async () => new Response("ok"));
    expect(await res.text()).toBe("ok");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("reports one span to the collector without the path, the query or a header", async () => {
    const fetchMock = vi.fn(async () => new Response(null, { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);
    const c = ctx();
    const res = await observed(
      "news-api",
      { NEWS_OTEL_ENDPOINT: "http://news-otel:4318/", NEWS_DEPLOYMENT: "local" },
      c,
      request,
      async () => new Response("done", { status: 201, headers: { "content-length": "4" } }),
    );
    await Promise.all(c.pending);
    expect(res.status).toBe(201);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("http://news-otel:4318/v1/traces");
    const sent = String(init.body);
    expect(sent).toContain("/v1/pages/{id}");
    expect(sent).not.toContain("secret-id");
    expect(sent).not.toContain("token=abc");
    expect(sent).toContain('"intValue":"201"');
  });

  it("reports a throw as a 500 and lets it through; a dead collector never fails the request", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new Error("collector down");
      }),
    );
    const c = ctx();
    await expect(
      observed("news-api", { NEWS_OTEL_ENDPOINT: "http://news-otel:4318" }, c, request, async () => {
        throw new Error("boom");
      }),
    ).rejects.toThrow("boom");
    await Promise.all(c.pending);
    const c2 = ctx();
    const res = await observed(
      "news-api",
      { NEWS_OTEL_ENDPOINT: "http://news-otel:4318" },
      c2,
      request,
      async () => new Response("ok"),
    );
    await Promise.all(c2.pending);
    expect(res.status).toBe(200);
  });
});
