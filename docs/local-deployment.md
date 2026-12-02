# Test locally before going live

`bun run local:up` starts a mock of the whole deployment as containers on Kiri, so you can run a full Edition from Board and read the published pages in a browser on this laptop, with no Cloudflare or AWS account. Nothing here is live. Design and limits: `infra/local/docker-compose.yml`. What it records for analysis: `docs/observability.md`.

| Live | Local mock |
| --- | --- |
| DynamoDB | DynamoDB Local (persistent volume), table `news-local` |
| R2, D1 | Miniflare's local R2 and D1 inside each Worker, one shared volume |
| `news-api`, `news-site`, `news-mcp`, `news-search` | the same code under `wrangler dev --local` |
| Cloudflare zone routes, R2 custom domain | `edge`, a small Worker (`infra/local/edge`): `/2*` from R2, `/mcp` to mcp, the rest to the site |
| Cache purge, WAF, CDN cache | none: the mock site has no edge cache, so a new page shows at once |

Published pages live in the volumes until `bun run local:reset`. The write key is a generated local test value in `work/local/` (git-ignored); it works only against these containers.

## Steps

1. Start the main stack if it is not running (the mock sends its request spans to the collector in it):

```powershell
bun run infra:up
```

2. Add the `deployment` column to the ClickHouse tables (once; safe to repeat):

```powershell
bun run clickhouse:setup
```

3. Start the mock. The first run builds the image (several minutes). It publishes a test page through the api, reads it from the site, withdraws it, then prints the site URL, the api origin and the write key:

```powershell
bun run local:up
```

4. Add two lines to `.env` in the repository (the key itself never goes in `.env`):

```
NEWS_API_ORIGIN=http://127.0.0.1:8788
NEWS_DEPLOYMENT=local
```

5. In an **administrator** terminal, record them in the service (`news service install` copies the write API's origin and the telemetry settings into the admin-only `database.env`; the service ignores `.env` and its own environment for them):

```powershell
& "$env:ProgramFiles\News\news.exe" service install
```

6. Restart the service:

```powershell
& "$env:ProgramFiles\News\news.exe" service stop; & "$env:ProgramFiles\News\news.exe" service start
```

7. In Board open Settings, the credentials list. Select **Write API key** and enter the key that step 3 printed (`Get-Content work\local\write-key.txt` shows it again). Then select **FRED API key (free)** and enter your FRED key, and **BLS registration key (free)** and enter your BLS key. Without those two keys the FRED and BLS discover jobs are discarded and an Edition plans no stories from them.

8. Start the Edition from Board.

9. Open the site: http://127.0.0.1:8787 (listing pages: `/latest`, the category hubs; an article is at `/<yyyy>/<mm>/<slug>/`). The home page shows a curation only after you approve the Frontpage draft in Board, which publishes it to the local api like a live one would.

10. See what happened, in plain tables (`--run <short_id>` for one run, `--since 2h` for a window, `--json` for a program):

```powershell
bun run local:events --since 2h
```

## Stop, wipe, go back to live

- Stop the containers and keep the pages: `bun run local:down`. Delete every local page, search row and report: `bun run local:reset`.
- To go live: remove `NEWS_API_ORIGIN` and `NEWS_DEPLOYMENT` from `.env` (or set them to the live origin and `live`), run `news service install` in an administrator terminal (step 5), restart the service (step 6), replace the **Write API key** in Board with the real one, and run `bun run local:down`. Local and live events never mix: every row and span carries `deployment`, `local` here and `live` otherwise.

## What the mock is not

- Pages a local run publishes are recorded as published in this laptop's PostgreSQL, like any run. Going live later publishes new runs; it does not resend them.
- The site's prerendered pages (about, methodology) name the live origin in their canonical links.
- DynamoDB TTL (expiry of idempotency records) is not switched on locally.
