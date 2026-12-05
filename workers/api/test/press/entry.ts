// The write API for Press's cross-process kill test: the real request handler (`handle` from src/app.ts, the same
// code src/index.ts serves) under workerd on Miniflare, with Miniflare's local R2 for the page files. DynamoDB is the
// shared in-memory fake the unit tests use (conditional writes included), because the Rust PostgreSQL job has no
// DynamoDB Local; search and purges are recorded. All of it lives for one isolate, which is one test.
//
// One extra route, `GET /__test/state`, lets the test see what the API did: every /v1 request (method, path,
// Idempotency-Key, status, whether it was a replay, a hash of the body) and the stored items and R2 objects.
import { sha256Hex } from "@news/worker-shared/crypto";
import { FakeTable } from "@news/worker-shared/dynamo/fake";
import { RecordingPurger } from "@news/worker-shared/purge";
import { RecordingSearchIndex } from "@news/worker-shared/testing/recording-search";
import { regionViews } from "@news/worker-shared/urls";
import { handle } from "../../src/app";
import { consoleLogger, type Deps } from "../../src/deps";
import { STORAGE_TIMEOUT_MS } from "../../src/lock";
import { MemoryReportStore } from "../../src/report-store";

interface Env {
  PAGES: R2Bucket;
  NEWS_WRITE_API_KEY: string;
  NEWS_SITE_ORIGIN: string;
}

interface Seen {
  method: string;
  path: string;
  key: string | null;
  status: number;
  replayed: boolean;
  body_sha256: string;
}

const table = new FakeTable();
const search = new RecordingSearchIndex();
const purger = new RecordingPurger();
const reports = new MemoryReportStore();
const seen: Seen[] = [];

async function state(env: Env): Promise<Response> {
  const objects: string[] = [];
  let cursor: string | undefined;
  do {
    const page = await env.PAGES.list({ cursor });
    objects.push(...page.objects.map((o) => o.key));
    cursor = page.truncated ? page.cursor : undefined;
  } while (cursor);
  return Response.json({ requests: seen, items: table.dump(), objects: objects.sort() });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/__test/state" && request.method === "GET") return state(env);
    const deps: Deps = {
      table: () => table,
      bucket: () => env.PAGES,
      search,
      reports: () => reports,
      reportDailyCap: 200,
      purger,
      writeKey: env.NEWS_WRITE_API_KEY,
      siteOrigin: env.NEWS_SITE_ORIGIN,
      regions: regionViews(undefined),
      now: () => new Date(),
      storageTimeoutMs: STORAGE_TIMEOUT_MS,
      limiters: {},
      log: consoleLogger,
    };
    const body = request.method === "GET" || request.method === "HEAD" ? "" : await request.clone().text();
    const res = await handle(deps, request);
    if (url.pathname.startsWith("/v1/")) {
      seen.push({
        method: request.method,
        path: url.pathname,
        key: request.headers.get("idempotency-key"),
        status: res.status,
        replayed: res.headers.get("idempotent-replayed") === "true",
        body_sha256: await sha256Hex(body),
      });
    }
    return res;
  },
} satisfies ExportedHandler<Env>;
