# news-fake-bureau

A fake Bureau service for the WinUI Board's tests and screenshots (ADR 0019 §7.4). It runs the real `news_hotline::serve_conn`, so framing, argument validation, admission and the "service not up" reply are the service's own; only the handlers' answers come from `contracts/hotline/fixtures/`, embedded at build time. It is never part of `news.exe` and no release workflow builds it.

```
cargo run -p news-fake-bureau -- [--pipe news-hotline-test-<id>] [--scenario <name>] [--exit-with-stdin]
NewsBoard.exe --pipe news-hotline-test-<id>        # the Fixture build only
```

- `--pipe`: `news-hotline-test-` and then ASCII letters, digits or `-` (the names Board's `Fixture` build accepts). Default `news-hotline-test-<pid>`. The first stdout line, once the pipe exists, is `listening \.\pipe\<name> <scenario>`. Stop it with Ctrl-C or by killing it. With `--exit-with-stdin` it also stops when its stdin closes: a test harness keeps stdin open, and the OS closes it if the harness dies.
- Every client is admitted as Board, so H-tier commands are answered.

## Scenarios

| Scenario | What Board sees |
| --- | --- |
| `needs-you` (default) | The fixtures' afternoon: a stalled Edition, a Frontpage gate with a preview, two queued runs. Each `subscribe` replays `fixtures/events.json` (one event every 200 ms). |
| `quiet` | Idle `status`; empty Lineup, sources, usage, Huddle and eval lists; every credential set (`all_set`), so nothing needs Karthik; no new log lines; no events. |
| `failures` | Each command answers its first handler error fixture (conflict, not_found, precondition, gated, validation_failed …) where it has one; `run.list` and `run.show` show the failed Flash `r_z3t6` from `status` instead; no events. |
| `service-down` | `service.ping` says `waiting_for_database`; every other command gets the real loop's `upstream_unavailable`. |
| `empty-plan` | Only a Catchup `r_c7p2` at its `plan` gate with nothing to write (0 pages, 0 chunks, no token estimate) and three groups of skipped stories with their reasons; no events. |
| `home-preview` | Only a Frontpage `r_f4v8` at its publish gate, whose preview is `{draft_id, url, sha256, views}`: Board takes the four screenshots from `url` (`http://127.0.0.1:4390/`) and shows them only when the page answers `X-News-Preview` equal to `sha256`. `board/tools/screens.ps1` serves a stand-in page there; no events. |

## Which fixture answers

Fixture cases the frame layer produces itself (`request_invalid`, `not_from_board`, `service_not_up`) are skipped: the real loop answers those. Then, per command:

1. Cases whose `args` equal the request's (as JSON). If none do, a read command uses all of its cases, so a screen renders whatever page size or filter it asks for. An H-tier request that matches a fixture except for its `subject_sha` or `form_sha` gets the command's `gated` case (`subject_changed`, `form_changed`), as the real service answers. Any other H-tier mismatch is `usage` with `details.fixture_args`, which is left out for `credential.*` because its fixture holds a sentinel value.
2. `failures`: the first error case (exact matches first), unless the scenario names a case for the command.
3. A case the scenario names (`quiet`'s empty states, `failures`' failed run, `service-down`'s ping, `empty-plan`'s and `home-preview`'s gate).
4. Otherwise the first success case, then the first case.

H-tier commands have no side effects: they return the fixture reply and every later read is unchanged.

ADR 0019 §7.4 (amended 1 Dec 2026) describes this crate as built, with the scenarios still to come.
