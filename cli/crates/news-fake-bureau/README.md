# news-fake-bureau

A fake Bureau service for the WinUI Board's tests and screenshots (ADR 0019 §7.4). It runs the real `news_hotline::serve_conn`, so framing, argument validation, admission and the "service not up" reply are the service's own; only the handlers' answers come from `contracts/hotline/fixtures/`, embedded at build time. It is never part of `news.exe` and no release workflow builds it.

```
cargo run -p news-fake-bureau -- [--pipe news-hotline-test-<id>] [--scenario <name>]
NewsBoard.exe --pipe news-hotline-test-<id>        # the Fixture build only
```

- `--pipe`: `news-hotline-test-` and then ASCII letters, digits or `-` (the names Board's `Fixture` build accepts). Default `news-hotline-test-<pid>`. The first stdout line, once the pipe exists, is `listening \.\pipe\<name> <scenario>`. Stop it with Ctrl-C or by killing it.
- Every client is admitted as Board, so H-tier commands are answered.

## Scenarios

| Scenario | What Board sees |
| --- | --- |
| `needs-you` (default) | The fixtures' afternoon: a stalled Edition, a Frontpage gate with a preview, two queued runs. Each `subscribe` replays `fixtures/events.json` (one event every 200 ms). |
| `quiet` | Idle `status`, empty Lineup, sources, usage, Huddle, eval and credential lists, no new log lines; no events. |
| `failures` | Each command answers its first handler error fixture (conflict, not_found, precondition, gated, validation_failed …) where it has one; no events. |
| `service-down` | `service.ping` says `waiting_for_database`; every other command gets the real loop's `upstream_unavailable`. |

## Which fixture answers

Fixture cases the frame layer produces itself (`request_invalid`, `not_from_board`, `service_not_up`) are skipped: the real loop answers those. Then, per command:

1. Cases whose `args` equal the request's (as JSON). If none do, a read command uses all of its cases, so a screen renders whatever page size or filter it asks for. An H-tier command answers `usage` with `details.fixture_args` (left out for `credential.*`, whose fixture holds a sentinel value): its args, `subject_sha` and `form_sha` included, must be a fixture's exactly, so a Board that hashes a gate wrongly fails in CI instead of being approved.
2. `failures`: the first error case (exact matches first).
3. A case the scenario names (`quiet`'s empty states, `service-down`'s ping).
4. Otherwise the first success case, then the first case.

H-tier commands have no side effects: they return the fixture reply and every later read is unchanged.

## Decisions against ADR 0019 §7.4 (overrule here)

- A crate of its own rather than a `fake` feature of `news-hotline`, so a workspace build can never compile fake code or the test pipe prefix into `news.exe`.
- Replies come from `contracts/hotline/fixtures/` (the frozen contract, checked by `news-hotline`'s drift tests), not a separate `board/fixtures/hotline/<scenario>/` tree.
- The hash check is exact args matching: a sent `subject_sha` or `form_sha` that is not a fixture's gets `usage` (`fake_bureau: true`), not `gated`. To test the `gated` path, send the hash in the `subject_changed` / `form_changed` fixture.
- Four scenarios, not the ADR's ten; `thousands`, `lagged`, `offline` and `credentials` are not built yet.
