# news-ghost

Ghost runs every `ai.*` job (Bureau Design §3.9, §7; ADR 0007, ADR 0008), inside the Bureau service. Dispatch's worker claims the job and renews its lease; `news_ghost::handle` runs one lean `claude -p`:

| What | Where |
| --- | --- |
| The §3.9 flag set, `pipeline/claude/page-call.settings.json` | `claude::argv` |
| The child environment, built from an allow-list: no `ANTHROPIC_API_KEY`, AWS, Cloudflare, database or write-API secret; `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`, `NEWS_SPAWNED_BY` (a label only) and `OTEL_RESOURCE_ATTRIBUTES` per job | `claude::child_env` |
| Windows: created suspended, put in the service's AI Job Object, then resumed (the spawn marker); no Job Object, no call | `Ghost::spawn`, `news_win::Job::adopt_suspended` |
| The output goes to `news ai accept`; an A1 Copy gets one A2 repair (errors, previous Copy, brief), then `ai_invalid_output` | `AcceptSink`, `Ghost::run` |
| A usage-limit reply is `ai_usage_limit` with `retry_after` = the reset: Dispatch pauses the `ai` pool, Chief pauses the runs and resumes them on its own | `claude::classify` |
| A run at `quota.ai_run_tokens` starts no new call (the job completes as `skipped: token_ceiling`) | `Ghost::run`, `store::Limits` |
| One `ai_calls` row per call (PostgreSQL, migration `0750`), mirrored to ClickHouse `news.ai_calls` | `store::PgStore` |
| Batches enqueued grouped by prefix file, so the prompt cache stays warm | `order_by_prefix` |

Job arguments, paths relative to the repository root (no absolute paths or `..`; `input` must resolve under `work/`, `prefix` under `work/prefix/`, `schema` under `contracts/`): `{"input", "schema", "prefix"?, "step"?}`; the step defaults from the kind (`ai.write` A1, `ai.repair` A2, `ai.classify` A3, `ai.storymatch` A4, `ai.condense` A5, `ai.spotcheck` A7, `ai.triage` A9, `ai.judge` A12). The model comes from Standing (`models.main`, `models.light`, `models.curator`).

The usage-limit reply's shape is not settled (ADR 0008 §1). `claude::classify` reads it conservatively and is the one place to fix it after the first real limit.

## Tests

`cargo test -p news-ghost` runs Ghost against `fake-claude` (`src/bin/fake_claude.rs`, built only with the `fake-claude` feature, which a dev-dependency turns on for tests), a test-only stand-in that records its argv, environment and stdin and replies as its input asks. Never the real CLI, no network. The Job Object tests are `cfg(windows)`.

## What a Low child can read

Finding M11 of ADR 0019, settled by `crates/news-win/tests/low_credman.rs` (Windows job in CI). The test writes a sentinel `news/test-sentinel-<id>` as the user, starts the test binary as a Low-integrity child exactly as `Ghost::spawn_low` does (`spawn_low_suspended`, the environment from `claude::child_env`, a Low-labelled work folder, `Job::adopt_suspended`), and records what the child can do. Observed on a GitHub Windows runner (an elevated administrator), with the same probes in the unrestricted parent as the control:

| Probe | Low child | Parent (control) |
| --- | --- | --- |
| (a) `CredReadW` on the sentinel (`news_win::cred_read`) | **succeeds, returns the secret** | same |
| (a) `CredEnumerateW("news/test-sentinel-*")` | **lists it** | same |
| (b) `%APPDATA%\Microsoft\Protect` master-key files | **readable** (2 files) | same |
| (b) DPAPI `CryptProtectData`/`CryptUnprotectData` round trip | **works** | same |
| (b) `Credentials\*` files read and `CryptUnprotectData`'d | files readable, **not decrypted** by the probe (DPAPI error 13 for child and parent alike, so the probe's guess at the file layout is wrong; inconclusive, not a "no") | same |
| (c) secret-named variables in the child's environment (every name in `news_core::secrets::SECRETS`, their `NEWS_*` forms, `WRITE_API_KEY`, `ANTHROPIC_API_KEY`, AWS, Cloudflare, `DATABASE_URL`, `GITHUB_TOKEN`) | **none**, though all were planted in the parent | |
| (c) open the parent with `PROCESS_VM_READ` | **denied** (error 5) | |

So Low integrity does not protect Credential Manager: a Low child running as the same user reads any generic credential it can name or enumerate (`news/<secret>`), including the write-API key and the source keys. The empty environment and the denied memory read do not change that. What protects the keys today is that Ghost runs `claude -p --tools ""` (no tools, no MCP), so the model cannot run code that calls `CredReadW`; that holds only while AI calls have no tools. The remedy is moving the secrets the service reads out of Credential Manager into the admin-only vault (ADR 0019 §9.7). The test fails if a secret's variable ever reaches the child's environment; it records, and does not fail on, the Credential Manager results, so a future hardening (a restricting-SID token, a separate account) shows up as a changed table in the job log and summary.

The remedy is in place: the service keeps those credentials in `%ProgramFiles%\News\vault` (SYSTEM and Administrators only, DPAPI on top) and, at its first start, moves each `news/<name>` entry there and deletes it from Credential Manager. `crates/news-win/tests/low_vault.rs` checks that a Low child spawned as Ghost spawns, and a Medium child with the same restricted token, can neither list, read nor write the vault.

## Wiring left

- The service installs Ghost when it connects (`news::registry::install_ai`, from `host::Options::on_connect`): `NewsAccept` (`news/src/steps/accept.rs`) as the `AcceptSink`, a `PgStore` on the service's pool (with `ClickHouse::from_env()`), the root marker job from `host::run` as `job`. `claude.exe` is the path `news service install` (or `news service stage`) recorded in the install folder's `tools` file (found on PATH, or in `%USERPROFILE%\.local\bin`, Claude Code's native install), read with `news_win::tool_path`; the installed service never looks it up on PATH, and a dev build falls back to PATH. What it cannot install goes to the service log Board shows. Preset A1 and A2 jobs carry their page type's prefix (`steps/pipeline.rs` `prefix`). A7, A8 and A11 jobs carry their skill's prefix (`steps/pipeline.rs` `step_prefix`; A11's is queued by `steps/rollcall.rs`). Without a root or `claude` the service logs why and the handler refuses before any call (`bug`).
- Not here yet: per-run nested Job Objects (so a pause can terminate one run's calls), the OAuth pre-refresh. (Each call already runs at Low integrity in a Low-labelled folder, ADR 0008 §8.2, #89.)
- The flag set follows Bureau §3.9 as written; the doc gives no value for `--setting-sources`, so calls pass the empty list (load no settings source); the lean-call spike must confirm that value (ADR 0014 lists what it measures).
