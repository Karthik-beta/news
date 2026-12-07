# Test locally before going live

`bun run local:up` starts a mock of the whole deployment as containers on Kiri, so you can run a full Edition from Board and read the published pages in a browser on this laptop, with no Cloudflare or AWS account. Nothing here is live. Design and limits: `infra/local/docker-compose.yml`. What it records for analysis: `docs/observability.md`.

| Live | Local mock |
| --- | --- |
| DynamoDB | DynamoDB Local (persistent volume), table `news-local` |
| R2, D1 | Miniflare's local R2 and D1 inside each Worker, one shared volume |
| `news-api`, `news-site`, `news-mcp`, `news-search` | the same code under `wrangler dev --local` |
| Cloudflare zone routes, R2 custom domain | `edge`, a small Worker (`infra/local/edge`): `/2*` from R2, `/mcp` to mcp, the rest to the site |
| Cache purge, WAF, CDN cache | none: the mock site has no edge cache, so a new page shows at once |

Published pages live in the volumes until `bun run local:reset`. The write key is a generated local test value in `.local/` (git-ignored); it works only against these containers.

## Steps

1. Start the main stack if it is not running (the mock sends its request spans to the collector in it):

```powershell
bun run infra:up
```

2. Add the `deployment` column to the ClickHouse tables (once; safe to repeat):

```powershell
bun run clickhouse:setup
```

3. Start the mock. The first run builds the image (several minutes). It creates the `news_local` database in the existing `news-postgres` container and migrates it (`news db migrate`, the same path as `bun run setup`; needs the CLI built), starts the containers, publishes a test page through the api, reads it from the site, withdraws it, then prints the site URL, the api origin, the local database URL (password hidden) and the write key:

```powershell
bun run local:up
```

4. Edit `.env` in the repository. Keep the old `DATABASE_URL` line as a comment so you can restore it, point `DATABASE_URL` at the same URL with the database name `news_local` (what step 3 printed, with your real password), and add the two lines below (the write key itself never goes in `.env`):

```
# DATABASE_URL=<the live line, kept here>
DATABASE_URL=postgres://news:<password>@127.0.0.1:5433/news_local
NEWS_API_ORIGIN=http://127.0.0.1:8788
NEWS_DEPLOYMENT=local
```

5. In an **administrator** terminal, record them in the service (`news service install` copies the database URL, the write API's origin and the telemetry settings into the admin-only `database.env`; the service ignores `.env` and its own environment for them):

```powershell
& "$env:ProgramFiles\News\news.exe" service install
```

6. Restart the service:

```powershell
& "$env:ProgramFiles\News\news.exe" service stop; & "$env:ProgramFiles\News\news.exe" service start
```

7. In Board open Settings, the credentials list. Select **Write API key** and enter the key that step 3 printed (`Get-Content .local\write-key.txt` shows it again). Then select **FRED API key (free)** and enter your FRED key, and **BLS registration key (free)** and enter your BLS key. Without those two keys the FRED and BLS discover jobs are discarded and an Edition plans no stories from them. Central-bank rate decisions are different: a decision is scored from the bank's own rate series, and only the Bank of Canada's (Valet, no key) is built, so Fed and Bank of England decisions are skipped ("no data points yet") until a source for their rate exists; a FRED key does not change that. A plan says how many stories it skipped and why, in Board's plan gate and in the run's summary.

8. Start the Edition from Board.

9. Open the site: http://127.0.0.1:8787 (listing pages: `/latest`, the category hubs; an article is at `/<yyyy>/<mm>/<slug>/`). The home page shows a curation only after you approve the Frontpage draft in Board, which publishes it to the local api like a live one would.

10. See what happened, in plain tables (`--run <short_id>` for one run, `--since 2h` for a window, `--json` for a program):

```powershell
bun run local:events --since 2h
```

To run the production smoke test (`infra/cloud/smoke.ts`) against the mock, on a page it publishes and withdraws: `bun run local:smoke`.

## Stop, wipe, go back to live

- Stop the containers and keep the pages: `bun run local:down`. Delete every local page, search row and report: `bun run local:reset`.
- To go live: restore the live `DATABASE_URL` line in `.env`, remove `NEWS_API_ORIGIN` and `NEWS_DEPLOYMENT` (or set them to the live origin and `live`), run `news service install` in an administrator terminal (step 5), restart the service (step 6), replace the **Write API key** in Board with the real one, and run `bun run local:down`. Local and live events never mix: every row and span carries `deployment`, `local` here and `live` otherwise.

## What the mock is not

- **Decision (2 Dec, overrule it if you disagree):** local runs have their own PostgreSQL database, `news_local`, so pages a local run publishes are never recorded as published in the live `news` database, and going live later is not affected by them. I chose a separate database over a separate schema (`NEWS_DB_SCHEMA`) because it leaves the live database untouched, including its extensions and any table the service creates; both are recorded by `news service install`. `bun run local:up` creates and migrates it (never writing a row into the live one); `bun run local:reset` drops it. The cost: Board shows the local database's runs and settings (sources, Standing values, enabled sources) while it is installed, which start empty (`local:up` runs `news sources sync` on it, as `bun run setup` does for the live one), so enable the sources you want in Board before the first Edition.
- The site's prerendered pages (about, methodology) name the live origin in their canonical links.
- DynamoDB TTL (expiry of idempotency records) is not switched on locally.
