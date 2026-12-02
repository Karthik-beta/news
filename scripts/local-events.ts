// `bun run local:events [--run <short_id|run uuid>] [--since 1h] [--deployment local] [--json]`
// What the mock deployment (or, with --deployment live, the real one) recorded, read from ClickHouse over HTTP:
//   steps        per-run step timeline with durations (spans `step` of news-cli)
//   failed jobs  failed job attempts by class and message (spans `job`), and failed CLI calls (news.events)
//   AI calls     count, tokens, cost, p50/p95 duration by step and model (news.ai_calls, one row per `claude -p` call)
//   requests     Worker requests: p50/p95 latency, errors, bytes and cache hits by service and route (spans of news-*)
//   slowest      the 10 slowest operations of all of the above
// Only IDs, counts, durations, sizes and error messages are recorded anywhere; see docs/observability.md.
import { chQuery } from "./lib";

export interface Options {
  /** A run's short id or UUID; empty for all runs in the window. */
  run: string;
  /** Window like `90m`, `1h`, `7d`. */
  since: string;
  /** `local` (the mock deployment) or `live`. */
  deployment: string;
  json: boolean;
}

const SINCE = /^([1-9][0-9]{0,3})([mhd])$/;
const WORD = /^[A-Za-z0-9_-]{1,64}$/;

/** `1h` → `1 HOUR` for ClickHouse INTERVAL; throws on anything else (the value goes into SQL). */
export function interval(since: string): string {
  const m = SINCE.exec(since);
  if (!m) throw new Error(`--since must look like 30m, 1h or 7d, not ${JSON.stringify(since)}`);
  return `${m[1]} ${{ m: "MINUTE", h: "HOUR", d: "DAY" }[m[2] as "m" | "h" | "d"]}`;
}

export function parseArgs(argv: string[]): Options {
  const o: Options = { run: "", since: "24h", deployment: "local", json: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const value = () => argv[++i] ?? "";
    if (a === "--json") o.json = true;
    else if (a === "--run") o.run = value();
    else if (a === "--since") o.since = value();
    else if (a === "--deployment") o.deployment = value();
    else throw new Error(`unknown option ${a}; use --run <short_id>, --since 1h, --deployment local|live, --json`);
  }
  interval(o.since);
  if (o.run && !WORD.test(o.run)) throw new Error("--run takes a run's short id or UUID");
  if (!WORD.test(o.deployment)) throw new Error("--deployment takes local or live");
  return o;
}

/** Plain-text table: a header, a rule, left-aligned text and right-aligned numbers. */
export function table(rows: Record<string, unknown>[]): string {
  const first = rows[0];
  if (!first) return "  (nothing recorded)";
  const cols = Object.keys(first);
  const cell = (v: unknown) => (typeof v === "number" ? String(Math.round(v * 100) / 100) : String(v ?? ""));
  const width = cols.map((c) => Math.max(c.length, ...rows.map((r) => cell(r[c]).length)));
  const line = (get: (c: string) => string, numeric: (c: string) => boolean) =>
    `  ${cols.map((c, i) => (numeric(c) ? get(c).padStart(width[i] ?? 0) : get(c).padEnd(width[i] ?? 0))).join("  ")}`.trimEnd();
  const isNum = (c: string) => rows.every((r) => typeof r[c] === "number");
  return [
    line((c) => c, isNum),
    `  ${width.map((w) => "-".repeat(w)).join("  ")}`,
    ...rows.map((r) => line((c) => cell(r[c]), isNum)),
  ].join("\n");
}

/** The SQL of each section. Every value that reaches it has been checked against a strict pattern above. */
export function queries(o: Options, runId: string): Record<string, string> {
  const win = `INTERVAL ${interval(o.since)}`;
  const spans = `news.otel_traces WHERE Timestamp >= now() - ${win} AND ResourceAttributes['deployment.environment'] = '${o.deployment}'`;
  const ts = (col: string) => `${col} >= now() - ${win}`;
  const runSpan = runId ? ` AND SpanAttributes['run_id'] = '${runId}'` : "";
  const runRow = runId ? ` AND run_id = '${runId}'` : "";
  const dep = `deployment = '${o.deployment}'`;
  const ms = "round(Duration / 1e6, 1)";
  return {
    steps: `SELECT formatDateTime(Timestamp, '%H:%i:%S') AS at, SpanAttributes['short_id'] AS run, SpanAttributes['preset'] AS preset,
      SpanAttributes['step'] AS step, SpanAttributes['attempt'] AS attempt, SpanAttributes['outcome'] AS outcome,
      SpanAttributes['error_class'] AS error_class, ${ms} AS duration_ms
      FROM ${spans} AND ServiceName = 'news-cli' AND SpanName = 'step'${runSpan} ORDER BY Timestamp LIMIT 500`,
    failed_jobs: `SELECT SpanAttributes['error_class'] AS class, SpanAttributes['error'] AS message, count() AS jobs,
      arrayStringConcat(groupUniqArray(SpanAttributes['kind']), ',') AS kinds
      FROM ${spans} AND ServiceName = 'news-cli' AND SpanName = 'job' AND SpanAttributes['outcome'] = 'failed'${runSpan}
      GROUP BY class, message ORDER BY jobs DESC LIMIT 50`,
    failed_calls: `SELECT error_class AS class, status, substring(error, 1, 120) AS message, count() AS calls
      FROM news.events WHERE ${ts("ts")} AND ${dep} AND status != 'ok' AND status != ''${runRow}
      GROUP BY class, status, message ORDER BY calls DESC LIMIT 50`,
    ai_calls: `SELECT step, model, count() AS calls, sum(tokens_in) AS in_tokens, sum(tokens_out) AS out_tokens,
      round(sum(est_cost_usd), 4) AS cost_usd, round(quantile(0.5)(duration_ms)) AS p50_ms,
      round(quantile(0.95)(duration_ms)) AS p95_ms, countIf(subtype != 'success') AS not_success
      FROM news.ai_calls WHERE ${ts("ts")} AND ${dep}${runRow} GROUP BY step, model ORDER BY step, model`,
    requests: `SELECT ServiceName AS service, SpanAttributes['http.route'] AS route, count() AS requests,
      round(quantile(0.5)(Duration) / 1e6, 1) AS p50_ms, round(quantile(0.95)(Duration) / 1e6, 1) AS p95_ms,
      countIf(toUInt16OrZero(SpanAttributes['http.response.status_code']) >= 500) AS errors_5xx,
      countIf(toUInt16OrZero(SpanAttributes['http.response.status_code']) BETWEEN 400 AND 499) AS errors_4xx,
      sum(toUInt64OrZero(SpanAttributes['http.response.body.size'])) AS bytes,
      countIf(SpanAttributes['cache'] = 'hit') AS cache_hits, countIf(SpanAttributes['cache'] = 'miss') AS cache_misses
      FROM ${spans} AND ServiceName LIKE 'news-%' AND ServiceName != 'news-cli' GROUP BY service, route ORDER BY service, requests DESC LIMIT 100`,
    slowest: `SELECT kind, name, run, ms, formatDateTime(at, '%H:%i:%S') AS at FROM (
      SELECT 'step' AS kind, concat(SpanAttributes['preset'], '.', SpanAttributes['step']) AS name, SpanAttributes['short_id'] AS run,
        ${ms} AS ms, Timestamp AS at FROM ${spans} AND ServiceName = 'news-cli' AND SpanName = 'step'${runSpan}
      UNION ALL
      SELECT 'job', SpanAttributes['kind'], SpanAttributes['run_id'], ${ms}, Timestamp
        FROM ${spans} AND ServiceName = 'news-cli' AND SpanName = 'job'${runSpan}
      UNION ALL
      SELECT 'ai_call', concat(step, ' ', model), run_id, duration_ms, ts
        FROM news.ai_calls WHERE ${ts("ts")} AND ${dep}${runRow}
      UNION ALL
      SELECT 'request', concat(ServiceName, ' ', SpanAttributes['http.route']), '', ${ms}, Timestamp
        FROM ${spans} AND ServiceName LIKE 'news-%' AND ServiceName != 'news-cli'${runId ? " AND 0" : ""}
    ) ORDER BY ms DESC LIMIT 10`,
  };
}

async function rows(sql: string): Promise<Record<string, unknown>[]> {
  const r = await chQuery(`${sql} FORMAT JSONEachRow SETTINGS output_format_json_quote_64bit_integers = 0`);
  if (!r.ok) throw new Error(`ClickHouse: ${r.body.split("\n")[0]?.slice(0, 300)}`);
  return r.body ? r.body.split("\n").map((l) => JSON.parse(l) as Record<string, unknown>) : [];
}

const TITLES: Record<string, string> = {
  steps: "Step timeline",
  failed_jobs: "Failed jobs (by class and message)",
  failed_calls: "Failed CLI calls (news.events)",
  ai_calls: "AI calls (by step and model)",
  requests: "Worker requests (by service and route)",
  slowest: "Slowest 10 operations",
};

export async function report(o: Options): Promise<Record<string, Record<string, unknown>[]>> {
  let runId = /^[0-9a-f-]{36}$/.test(o.run) ? o.run : "";
  if (o.run && !runId) {
    const found = await rows(
      `SELECT any(SpanAttributes['run_id']) AS run_id FROM news.otel_traces WHERE SpanName = 'step' AND SpanAttributes['short_id'] = '${o.run}'`,
    );
    runId = String(found[0]?.run_id ?? "");
    if (!runId) throw new Error(`no step of run ${o.run} was recorded (try a longer --since)`);
  }
  const out: Record<string, Record<string, unknown>[]> = {};
  for (const [name, sql] of Object.entries(queries(o, runId))) out[name] = await rows(sql);
  return out;
}

if (import.meta.main) {
  try {
    const o = parseArgs(process.argv.slice(2));
    const result = await report(o);
    if (o.json)
      console.log(JSON.stringify({ deployment: o.deployment, since: o.since, run: o.run || null, ...result }, null, 2));
    else {
      console.log(`Deployment ${o.deployment}, last ${o.since}${o.run ? `, run ${o.run}` : ""}`);
      for (const [name, data] of Object.entries(result)) console.log(`\n${TITLES[name]}\n${table(data)}`);
    }
  } catch (e) {
    console.error(`✗ ${e instanceof Error ? e.message : String(e)}`);
    process.exit(1);
  }
}
