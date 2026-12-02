# What is recorded, and how to read it

Event logs for analysing and optimising the project. They reuse the stack that was already there: ClickHouse `news` database (`infra/clickhouse/`), the CLI's Ticker (`news-telemetry`), and the `news-otel` collector (OTLP 4317/4318 into ClickHouse). Nothing new runs for it.

`bun run local:events` reads it (below). It needs `bun run infra:up` and `bun run clickhouse:setup`.

## The deployment tag

Every row and span says which deployment wrote it, so local and live never mix:

- `news.events`, `news.ai_calls`, `news.fetches`, `news.scores`, `news.check_results`: column `deployment` (`infra/clickhouse/004_deployment.sql`), added by the CLI to every row it inserts. Rows without it are `live`.
- OTel spans (`otel_traces`): resource attribute `deployment.environment`.
- Source: `NEWS_DEPLOYMENT` (`local` or `live`; unset means `live`). The mock containers set `local`. The Bureau service takes it, and `NEWS_CH_HTTP`, `NEWS_CH_USER`, `NEWS_CH_PASSWORD`, `NEWS_OTEL_HTTP` and `NEWS_TELEMETRY`, only from the admin-only `database.env` that `news service install` writes from `.env`, the same way it records `NEWS_API_ORIGIN`. After changing them in `.env`, run `news service install` again (administrator terminal) and restart the service.

## What each piece emits

| Piece | Where | What |
| --- | --- | --- |
| `news` CLI calls | `news.events` (`stage = cli`) and a `news` span | command, status, error class and attempt, duration, `run_id`, `job_id` |
| Chief, each step entry | span `step` (service `news-cli`) | `run_id`, `short_id`, `preset`, `step`, `seq`, `attempt`, `outcome` (`done`, `wait`, `yield`, `gates`, `form`, `skipped`, `retry`, `failed`, `panicked`), `error_class`; the span's duration is the step's |
| Dispatch, each job attempt | span `job` (service `news-cli`) | `job_id`, `kind`, `run_id`, `attempt`, `outcome` (`completed`, `failed`, `panicked`; none when the lease was lost or the run was stopped), `error_class`, `error` (scrubbed, at most 200 characters) |
| Ghost, each `claude -p` call | `news.ai_calls` and Postgres `ai_calls` | `run_id`, `job_id`, `step` (A1 to A12), `model`, tokens in and out, cache reads and writes, turns, duration, `subtype` (the outcome), validation result, `est_cost_usd`. Claude Code's own telemetry carries `news.run_id`, `news.job_id` and `news.step` as resource attributes |
| Nose, Proof | `news.scores`, `news.check_results` | one row per score and per check |
| Workers `api`, `site`, `mcp`, `search`, `edge` (the mock only) | span per request, service `news-api`, `news-site`, … | route pattern (never the raw path), method, status, duration, response size, cache `hit`, `miss` or `stale` (the site) |

The Workers send spans only when `NEWS_OTEL_ENDPOINT` is set, which only the mock does; the live Workers never call out (`workers/shared/src/otel.ts`).

## Never recorded

Secrets, keys, tokens, page bodies, prompt text, query strings, headers, IP addresses, user agents. Only IDs, counts, durations, sizes, route patterns and error messages. Job failure messages are cut to 200 characters and any word that carries `key=`, `token=`, `password=`, `secret=`, `auth=` or follows `Bearer` is replaced by `[redacted]`. The settings that hold a password (`NEWS_CH_PASSWORD`) live only in `.env` and the admin-only `database.env`.

## `bun run local:events`

```powershell
bun run local:events
bun run local:events --run r_da0646ed --since 2h
bun run local:events --since 90m --json
bun run local:events --deployment live
```

Options: `--run <short_id or run UUID>`, `--since 30m|1h|7d` (default `24h`), `--deployment local|live` (default `local`), `--json`. Sections:

1. **Step timeline**: every step entry of the run(s) in order, with outcome and duration.
2. **Failed jobs** by error class and message, with the job kinds, and **failed CLI calls** from `news.events`.
3. **AI calls** by step and model: calls, tokens, estimated cost, p50 and p95 duration, calls that did not end in `success`.
4. **Worker requests** by service and route: count, p50 and p95 latency, 4xx and 5xx, bytes, cache hits and misses.
5. **Slowest 10 operations** across steps, jobs, AI calls and requests.

`--json` prints one object with the same sections as arrays of rows. The SQL is in `scripts/local-events.ts` (`queries`); run your own against `news.otel_traces` (`ServiceName`, `SpanName`, `SpanAttributes`, `Duration` in nanoseconds), `news.events` and `news.ai_calls`.
