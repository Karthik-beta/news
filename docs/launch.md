# Launch checklist (v1, issue #21)

What has to be true before News goes live on `news.karthik.nz`, and who does it. Built means the code exists
and is tested without cloud accounts. Karthik means it needs his accounts, keys, `claude` login or his approval
(see `docs/deploy-runbook.md` for the exact steps, `infra/cloud/README.md` for what they create).

## Cloud and deploy

| Step | Who | How |
| --- | --- | --- |
| Accounts: Cloudflare (R2, D1, Workers, Web Analytics), AWS (DynamoDB), budget alarm at $0.01 | Karthik | `infra/cloud/README.md` |
| Least-privilege keys, the write-API key, GitHub Actions deploy secrets, DNS | Karthik | same |
| Provisioning runs twice with no change the second time | Built; Karthik runs it | `bun run cloud:provision --check`, then without `--check`, twice |
| CD deploys the Workers from `main`; `workflow_dispatch` (Actions tab or `gh workflow run`) | Built | `.github/workflows/cd.yml`, `deploy.yml` |
| Zone routes as ADR 0010 (`infra/cloud/edge/routes.json`, `/2*` to no Worker) **and** the Redirect Rule `/YYYY/MM/slug` (no trailing slash, no file extension) to a 301 at the same path with `/` added, query string kept (`infra/cloud/edge/redirect-rules.json`, applied by `cloud:provision`). Articles go straight to R2, so the site Worker's own 301 for bare article paths never runs there, and their relative links (`index.md`, `data.json`, chart CSV) break without the slash (fixture sign-off O-4) | Built; Karthik runs it | `bun run cloud:provision` (step 4 of `docs/deploy-runbook.md`); the smoke test below checks it |
| Production smoke test: article from R2, home, a hub, search, MCP `tools/list`, `robots.txt`, a sitemap, a feed, the bare article path's 301 to the slash form, `/shell/site.css` and `/shell/islands.js` (served, not immutable), and **no response sets a cookie** | Built; runs after each deploy | `bun infra/cloud/smoke.ts https://news.karthik.nz` |
| Web Analytics cookie check recorded | Karthik, after the first deploy with the beacon | The smoke test's no-cookie check passes, and the browser's storage panel shows no cookie after a page view; note the date here |

## Errata

| Step | Who | How |
| --- | --- | --- |
| Report form and intake (`POST /v1/reports`): size limits, honeypot, per-IP and global rate limits, daily cap | Built | `workers/api/src/reports.ts` |
| Pull without the reader's e-mail, A9 triage, figure check, a gate per report, correction by code, republish with "Updated on" | Built | `news corrections pull`, the Errata preset (Bureau §8.10) |
| Corrected pages listed at `/corrections/pages` | Built | the `corrections` hub (meta `corrected_at`) |
| End to end on production: a test report pulled, triaged, confirmed, approved in Board, fixed, "Updated on" shown | Karthik | Start Errata in Board after filing a report on a live page whose source has a newer vintage |

## Content and approvals

| Step | Who |
| --- | --- |
| Approve the legal, privacy, methodology and corrections pages and the disclaimers | Karthik |
| An Edition with `target=10` from Board, then a 100-page run, then a scheduled Edition | Karthik (Board, `claude` login) |
| The first Frontpage approved in Board and live within a minute; a rollback (Board's `home.rollback`, H tier) restores the previous one | Karthik |
| Launch-day review of 20 random pages, posted on the PR with no open high findings | Opus reviewer, then Karthik |
| `NEWS_INDEX_PER_DAY` set to 20 | Karthik |
