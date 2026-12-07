# Deploy runbook: going live on news.karthik.nz (issue #21)

The exact steps Karthik runs, in order, once the accounts exist. Everything else is built: what the scripts create and why is in `infra/cloud/README.md`; the whole launch checklist is `docs/launch.md`. PowerShell 7, from the repository root. Nothing here puts a secret in a file or in shell history: values are typed at a hidden prompt, piped straight into the tool that stores them, or (the write key) copied to the clipboard for Board's Credentials screen.

## Where each secret goes

| Secret | Created by | Stored in | Never in |
| --- | --- | --- | --- |
| Provisioning Cloudflare token (R2 and D1 edit, zone rules, DNS) | you, dashboard, shortest expiry | your shell for step 4 only; delete the token after | any file, GitHub |
| Provisioning AWS credentials (admin) | you | your shell, from step 4 until the end of step 6 (step 6 creates the Workers' access keys with it); then deleted | any file, GitHub |
| `CLOUDFLARE_API_TOKEN` (deploy: Workers Scripts Edit, plus Workers Routes if `wrangler.jsonc` sets any) and `CLOUDFLARE_ACCOUNT_ID` | you, dashboard | GitHub environment `production` secrets (step 2) | repository secrets |
| `NEWS_WRITE_API_KEY` (32+ random characters) | step 6 | the `news-api` Worker (`wrangler secret put`), and Board's Credentials screen (Write API key), which keeps it in the service's vault | GitHub, any file |
| `NEWS_DYNAMODB_ACCESS_KEY_ID` / `NEWS_DYNAMODB_SECRET_ACCESS_KEY` | step 6, one IAM key per user | `news-api` (publish key), `news-mcp` (read key), `news-site` (site key), each with `wrangler secret put` | GitHub, any file |
| `CLOUDFLARE_PURGE_TOKEN` (Zone > Cache Purge only) | you, dashboard | the `news-api` Worker | GitHub |

## 1. Accounts and decisions (dashboards, no commands)

1. Cloudflare account with the zone `karthik.nz`; enable R2 (needs a payment method on file; stay inside the free tier).
2. AWS account; set a **budget alarm at $0.01** (Billing > Budgets). Note the 12-digit account id and pick one region, for example `eu-west-1`.
3. Cloudflare API tokens (My Profile > API Tokens), each with the shortest expiry that fits:
   - provisioning: Account: Workers R2 Storage Edit, D1 Edit; Zone `karthik.nz` only: Workers Routes Edit, Cache Settings Edit, Zone WAF Edit, Dynamic URL Redirects Edit, DNS Edit;
   - deploy: Account: Workers Scripts Edit (plus the Workers Routes permission if a config sets routes);
   - purge: Zone `karthik.nz` only: Cache Purge.
4. Note the account id and the zone id (the zone's Overview page): 32 hex characters each.

## 2. GitHub: the `production` environment and its two secrets

Reviewer-gated, `main` only, so a deploy waits for your approval and nothing else can reach the Cloudflare token.

```powershell
$repo = "Karthik-beta/news"
$me = [int](gh api user --jq .id)
@{ reviewers = @(@{ type = "User"; id = $me }); deployment_branch_policy = @{ protected_branches = $false; custom_branch_policies = $true } } |
  ConvertTo-Json -Depth 5 | gh api -X PUT "repos/$repo/environments/production" --input -
gh api -X POST "repos/$repo/environments/production/deployment-branch-policies" -f name=main -f type=branch
gh secret set CLOUDFLARE_API_TOKEN --env production --repo $repo     # paste the deploy token at the prompt
gh secret set CLOUDFLARE_ACCOUNT_ID --env production --repo $repo    # paste the account id
```

Check: `gh secret list --env production --repo $repo` lists exactly those two names, and `gh secret list --repo $repo` has no Cloudflare name.

## 3. Install and dry-run (no credentials)

```powershell
bun run setup
bun run cloud:provision --dry-run
```

The dry run prints the 14 steps it would take and calls nothing.

## 4. Provision (run it twice: the second run changes nothing)

Needs the AWS CLI (`aws`) installed, for step 6 as well.

Set the settings for this shell only. The prompts are hidden; close the shell afterwards.

```powershell
function Read-Secret($name) { Set-Item "env:$name" (Read-Host -AsSecureString $name | ConvertFrom-SecureString -AsPlainText) }
Read-Secret CLOUDFLARE_API_TOKEN          # the provisioning token, not the deploy token
Read-Secret AWS_ACCESS_KEY_ID
Read-Secret AWS_SECRET_ACCESS_KEY
$env:CLOUDFLARE_ACCOUNT_ID = "<32 hex>"
$env:CLOUDFLARE_ZONE_ID    = "<32 hex>"
$env:AWS_ACCOUNT_ID        = "<12 digits>"
$env:AWS_REGION            = "<for example eu-west-1>"

bun run cloud:provision --check    # read-only: lists what would be created
bun run cloud:provision            # creates it; prints the D1 ids at the end
bun run cloud:provision --check    # must end "Nothing to change."
bun run cloud:provision            # second real run: every line [ok], no writes
```

If a step answers 403 it names the missing token permission: add it and run again (every run is safe to repeat). It never creates access keys and never detaches IAM policies. Keep this shell open: step 6 still needs the AWS credentials. Delete the provisioning Cloudflare token in the dashboard now.

## 5. Put the printed ids into the Workers' configs and make them deployable

The four files `workers/api/wrangler.jsonc`, `workers/mcp/wrangler.jsonc`, `workers/search/wrangler.jsonc` and `site/wrangler.jsonc` each have a `TODO(` comment block that says which `vars`, `r2_buckets` and `d1_databases` to add (D1 ids are not secrets). Add them, **delete the `TODO(` line**, and open a pull request: `deploy.yml` skips a Worker whose config still has one. `CLOUDFLARE_ZONE_ID` goes in the api's `vars`. Merge after CI is green; with the secrets of step 2 set, CI passing on `main` starts the first deploy through `cd.yml`.

## 6. The Workers' own secrets

Each Worker must exist first, so run these after the first deploy (started by the merge in step 5) has created them. The AWS keys are piped from the AWS CLI straight into Wrangler and never shown. Use the deploy token for Wrangler, in this shell only.

```powershell
Read-Secret CLOUDFLARE_API_TOKEN          # the deploy token
$env:CLOUDFLARE_ACCOUNT_ID = "<32 hex>"

function Set-DynamoKey($dir, $user) {
  $k = (aws iam create-access-key --user-name $user | ConvertFrom-Json).AccessKey
  Push-Location $dir
  $k.AccessKeyId     | bunx wrangler secret put NEWS_DYNAMODB_ACCESS_KEY_ID
  $k.SecretAccessKey | bunx wrangler secret put NEWS_DYNAMODB_SECRET_ACCESS_KEY
  Pop-Location
}
Set-DynamoKey "workers/api"  "news-api-publish"
Set-DynamoKey "workers/mcp"  "news-mcp-read"
Set-DynamoKey "site"         "news-site-read"

# The write key: stored in the api Worker, and left on the clipboard to paste into Board.
$key = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32)).ToLower()
Push-Location workers/api
$key | bunx wrangler secret put NEWS_WRITE_API_KEY
Read-Secret CLOUDFLARE_PURGE_TOKEN
$env:CLOUDFLARE_PURGE_TOKEN | bunx wrangler secret put CLOUDFLARE_PURGE_TOKEN
Pop-Location
Set-Clipboard $key; Remove-Variable key
Remove-Item env:CLOUDFLARE_PURGE_TOKEN, env:CLOUDFLARE_API_TOKEN, env:AWS_ACCESS_KEY_ID, env:AWS_SECRET_ACCESS_KEY
```

Delete the admin AWS credentials in IAM now (the shell copies are gone after the block above). Then in Board's Credentials screen select **Write API key** and paste (Ctrl+V); Board hands it to the service, which keeps it in its vault. Set the origin of the live write API in `.env` and run `news service install` as in "go live" in `docs/local-deployment.md`. Clear the clipboard afterwards (`Set-Clipboard $null`). If `aws iam create-access-key` answers that the user already has two keys, delete the old one in IAM first.

## 7. Deploy

```powershell
gh workflow run deploy.yml --ref main -f target=all
gh run watch
```

The merge in step 5 already started a deploy through CD (approve it in the Actions tab as the `production` reviewer); that is the one that creates the Workers. This command is the same workflow by hand: use it after step 6 so the Workers restart with their secrets. The first deploy's smoke test is red on the feed until a page is published (step 8); that is expected. To check a branch's bundles without deploying: `gh workflow run deploy.yml --ref <branch> -f dry_run=true` (needs no secrets).

## 8. Smoke test

CD runs `bun infra/cloud/smoke.ts` after each site deploy. By hand, against any origin:

```powershell
bun run cloud:smoke https://news.karthik.nz
```

It checks `robots.txt`, home, the `/latest` hub, search, the sitemap, MCP `tools/list`, the feed, the feed's first article (from R2, with the bare path's 301 to the slash form) and the two shell assets, and that no response sets a cookie. The article check needs one published page: before the first Edition the feed is empty and that one check fails while the others pass. Start an Edition with `target=10` from Board, then run it again. The same script runs against the local mock with a throwaway page: `bun run local:smoke` (with `bun run local:up` running).

## After the first deploy

- Check that a purge by URL removes a cached page, and read one Workers log line for a client IP (invocation logs are off): ADR 0010.
- Record the analytics cookie check in `docs/launch.md` (the smoke test's no-cookie check, and the browser's storage panel after a page view).
- Continue with the Content and approvals table in `docs/launch.md`.
