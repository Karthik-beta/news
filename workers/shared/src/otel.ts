// One request span per Worker request, sent to the OpenTelemetry collector over OTLP/HTTP (JSON) so Worker traffic
// lands in ClickHouse next to the CLI's spans (infra/otel/config.yaml; `bun run local:events` reads them).
//
// Off unless NEWS_OTEL_ENDPOINT is set, which only the local mock deployment (infra/local) does: the production
// Workers never call out. Records the Worker, the route pattern (never a raw path with IDs), method, status, duration,
// response size and whether the answer came from the edge cache. Never a header, a query string, a body, an IP address
// or a user agent (ADR 0006).

export interface OtelEnv {
  /** Collector base URL, for example http://news-otel:4318. Unset: nothing is sent. */
  NEWS_OTEL_ENDPOINT?: string;
  /** `local` for the mock deployment; the collector's rows carry it as `deployment.environment`. */
  NEWS_DEPLOYMENT?: string;
}

export interface RequestFacts {
  service: string;
  method: string;
  /** A pattern such as `/v1/pages/{id}` (see [[routeOf]]), never the raw path. */
  route: string;
  status: number;
  startMs: number;
  durationMs: number;
  /** Response size from Content-Length, when the response states it. */
  bytes?: number;
  /** `hit`, `miss` or `stale` for answers from the edge cache; absent for routes that are not cached. */
  cache?: string;
}

const hex = (bytes: number) =>
  Array.from(crypto.getRandomValues(new Uint8Array(bytes)), (b) => b.toString(16).padStart(2, "0")).join("");
const str = (key: string, stringValue: string) => ({ key, value: { stringValue } });
const int = (key: string, n: number) => ({ key, value: { intValue: String(Math.round(n)) } });

/** The OTLP/HTTP JSON body for one span. Exported for the tests. */
export function spanBody(env: OtelEnv, f: RequestFacts) {
  const start = BigInt(Math.round(f.startMs)) * 1_000_000n;
  const end = start + BigInt(Math.max(0, Math.round(f.durationMs))) * 1_000_000n;
  return {
    resourceSpans: [
      {
        resource: {
          attributes: [str("service.name", f.service), str("deployment.environment", env.NEWS_DEPLOYMENT || "local")],
        },
        scopeSpans: [
          {
            scope: { name: "news-workers" },
            spans: [
              {
                traceId: hex(16),
                spanId: hex(8),
                name: `${f.method} ${f.route}`,
                kind: 2,
                startTimeUnixNano: start.toString(),
                endTimeUnixNano: end.toString(),
                attributes: [
                  str("http.request.method", f.method),
                  str("http.route", f.route),
                  int("http.response.status_code", f.status),
                  int("duration_ms", f.durationMs),
                  ...(f.bytes === undefined ? [] : [int("http.response.body.size", f.bytes)]),
                  ...(f.cache ? [str("cache", f.cache)] : []),
                ],
                status: { code: f.status >= 500 ? 2 : 1 },
              },
            ],
          },
        ],
      },
    ],
  };
}

/** `/v1/pages/abc123/withdraw` → `/v1/pages/{id}/withdraw`; `/2026/12/slug/` → `/{yyyy}/{mm}/{slug}/`. */
export function routeOf(path: string): string {
  return path
    .replace(/^\/v1\/pages\/[^/]+/, "/v1/pages/{id}")
    .replace(/^\/([0-9]{4})\/([0-9]{2})\/[^/]+/, "/{yyyy}/{mm}/{slug}")
    .replace(/^\/entity\/[^/]+/, "/entity/{id}")
    .replace(/^\/region\/[^/]+/, "/region/{code}");
}

/** Sends one span without waiting for the collector (`waitUntil`) and without ever failing the request. */
export function reportRequest(env: OtelEnv, waitUntil: (p: Promise<unknown>) => void, f: RequestFacts): void {
  const endpoint = env.NEWS_OTEL_ENDPOINT?.trim().replace(/\/+$/, "");
  if (!endpoint) return;
  waitUntil(
    fetch(`${endpoint}/v1/traces`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(spanBody(env, f)),
    }).then(
      (r) => r.body?.cancel(),
      () => undefined,
    ),
  );
}

/** Runs `handle`, reports its span, and returns its response (a throw is reported as a 500 and rethrown). */
export async function observed(
  service: string,
  env: OtelEnv,
  ctx: { waitUntil(p: Promise<unknown>): void },
  request: Request,
  handle: () => Promise<Response>,
): Promise<Response> {
  if (!env.NEWS_OTEL_ENDPOINT) return handle();
  const startMs = Date.now();
  const facts = (status: number, res?: Response): RequestFacts => {
    const length = res?.headers.get("content-length");
    return {
      service,
      method: request.method,
      route: routeOf(new URL(request.url).pathname),
      status,
      startMs,
      durationMs: Date.now() - startMs,
      ...(length && /^[0-9]+$/.test(length) ? { bytes: Number(length) } : {}),
      ...(res?.headers.get("x-news-cache") ? { cache: res.headers.get("x-news-cache") as string } : {}),
    };
  };
  try {
    const res = await handle();
    reportRequest(env, (p) => ctx.waitUntil(p), facts(res.status, res));
    return res;
  } catch (e) {
    reportRequest(env, (p) => ctx.waitUntil(p), facts(500));
    throw e;
  }
}
