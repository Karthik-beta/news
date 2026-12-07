# ADR 0020: Agent client on the Hotline (`news mcp`)

- Status: proposed (decided by the building agent on 2 Dec 2026 from Karthik's brief: "build a MCP server (version 2), so that you can operate the news board"; Karthik can overrule any decision below)
- Date: 2026-12-02
- Context documents: ADR 0007 (Hotline, H tier), ADR 0008 §8, ADR 0019 §6 (trust model) and §7 (the Hotline), Technical Design "MCP v2 server" (the cloud one, `workers/mcp`), `docs/local-deployment.md`
- Amends: ADR 0019 §6.1 (a new row) and §6.2 (a client kind); ADR 0007's "H-tier from Board only" gains one exception, for a short list, below

## Context

Until now only Board could act on the Bureau: every H-tier command (start, approve, cancel, settings, credentials) is accepted from the packaged, signed Board and from nothing else; a terminal reads and runs low-risk commands. Karthik now wants Claude Code sessions to operate the Bureau the way he does from Board, especially to test a full run against the local mock deployment (`docs/local-deployment.md`) without him clicking through every gate.

## Decision

1. **`news mcp`**: a local MCP server over stdio, spec revision 2026-07-28, the same revision as `workers/mcp`, in a crate of its own (`cli/crates/news-mcp`) wired into the `news` binary. It is stateless and has no handshake for 2026-07-28 clients; for earlier revisions it answers `initialize` without a session, as the cloud server does. Over stdio there are no HTTP headers, so the version and capabilities are read from `params._meta` only (the headers the cloud server mirrors them in do not exist here). It talks to the service over the Hotline exactly as Board does (same pipe, same frames, same check that the pipe's server is the installed `news.exe`). It does not fork the protocol: it uses `news_hotline::call` and the contracts' commands.
2. **A new Hotline client kind, `Client::Agent`**: the installed `%ProgramFiles%\News\news.exe` running with `mcp` as its first argument (the image path is the kernel's, compared as text and never opened; the folder is admin-only; the same rule the retired `news.exe board` used). No package identity and no pin. `admit` for an agent is: same user, Medium integrity exactly, not in the marker job (so a process inside a run's AI job can never answer its own gate), and then only the commands in `news_hotline::AGENT_COMMANDS`. Every other H command from an agent is refused as `not_board` (an existing refusal value, so the `hotline_refusals` check constraint and the `status` contract need no change).
3. **Rights.**
   - Reads: everything Board reads and the terminal can read over the Hotline (status board, runs, run detail with gates and their subject, Lineup, presets with their arguments, sources and health, usage, home versions), plus the local event log summary (`scripts/local-events.ts --json`, ClickHouse, `deployment` filter, default `local`), plus `jobs dead` (PostgreSQL, as the terminal's).
   - Actions: `run.start` (any preset; the args are checked against the preset's declaration in the MCP process and again by Chief), `run.cancel`, `jobs retry` (the terminal's own function: a job id, or a class of at most 50 jobs, otherwise gated), and `gate.approve`, `gate.changes` (note required) and `gate.reject` **only when the service's recorded `NEWS_DEPLOYMENT` is `local`**. On any other value (including unset, which means `live`) the service refuses with "approvals on live are Board-only". The service decides, not the MCP process.
   - Amended 7 Dec 2026 (#20 security review): `local` also needs the pinned `NEWS_API_ORIGIN` on loopback (`localhost`, `127.0.0.1` or `[::1]`, any port), otherwise gate answers are refused the same way, and `news service install` refuses `NEWS_DEPLOYMENT=local` with any other origin, so a `local` tag left beside the live origin cannot let an agent publish.
   - Never: credentials and the vault, Standing, service install, update and stop, docker control, `trust-board`, home rollback or publish, forms and labels (`form.submit`, `huddle.answer`, `eval.label`), pause, resume and Lineup cancel. The tool set does not contain them and the service refuses them for an agent anyway.
4. **Approvals stay bound to what was read.** `gate_get` returns the open gate's whole subject (summary and preview) and recomputes `subject_sha` from it (`news_core::tier::gate_sha`, as Board does); a service claim that does not match is flagged and never answerable. `gate_answer` accepts only a `subject_sha` that `gate_get` returned in this session, and the service checks it against the gate's current subject as for Board (`subject_changed`).
5. **Audit.** Every H-tier command an agent sends, allowed or refused (including "approvals on live are Board-only"), is a line in the service log and a `service` event with the client named `agent` (command, run, gate, round or preset, and the outcome; never a note). Runs and approvals an agent causes carry origin `board` in PostgreSQL, because their check constraints name only `board` and `schedule`; the log line is the record that it was an agent.
6. **Jobs and events do not go over the Hotline.** The Hotline has no commands for dead-job detail or retry, and adding two (with C# types, fixtures and Board's drift checks) is a bigger change than the agent needs. `jobs_dead` and `jobs_retry` run the terminal's `news jobs dead` and `news jobs retry` in the MCP process against PostgreSQL (`DATABASE_URL` in its environment, as for `news jobs`), with that command's 50-job limit. That is no new power (the terminal can already do it and a Medium process holds the database URL, ADR 0008's accepted risk) and it is not in the service's audit log; the CLI's own event row records the call. If it should be, add `jobs.dead` and `jobs.retry` to the Hotline later.
7. **Registration.** A project `.mcp.json` entry `news` runs `C:\Program Files\News\news.exe mcp`. Only the installed binary is an agent client; `cargo run -p news -- mcp` works for development but its reads only (the service refuses its H commands, as for any other image).
8. **Turning it off.** Remove the `news` entry from `.mcp.json` (or do not approve it in Claude Code). The service has no setting to refuse agents, because every setting is Board's and none was asked for; emptying `AGENT_COMMANDS` in `news-hotline` and updating the service does it.

## Consequences

- One more row in ADR 0019 §6.1: a Medium process running the installed `news.exe mcp`, or any process that can make the installed `news.exe` run with `mcp` as its first argument (any same-user process can), may start and cancel runs on live as well as local, and answer gates on local. This widens what unprivileged same-user code can do on live to starting and cancelling runs. It already could write approvals straight into PostgreSQL with `DATABASE_URL` (ADR 0008, ADR 0019 §6.1 last row), so the accepted risk grows by "start and cancel through the service" and not by approvals on live, which stay Board-only.
- A run an agent starts costs the same AI budget as one Karthik starts; Standing's caps and quiet hours apply because the same Chief starts it.
- The Hotline contracts do not change: no new command, no new field, no new refusal value. Board needs no update.
- A client that is the installed `news.exe` with `mcp` first and nothing else is trusted on that argument alone. The service reads argv from the process, and the image is not opened or signature-checked (it is under the admin-only install folder). If Karthik wants the same strength as Board's pin, the agent would need its own signed identity, which this record does not build.
- An agent that reads a gate subject can be steered by its text (the model reads page content). The subject hash and read-first rule keep an answer tied to what was read, not to what is right; on live, Board decides.

## Alternatives considered

- Run the agent as Board (give it Board's identity): rejected, it would defeat the signed-client rule.
- A separate agent pipe or token: rejected for the smallest change; the same pipe, DACL and admission code already do the work.
- Allow gate answers on live with Karthik's confirmation elicited through MCP: rejected, Karthik's brief says Board-only; a prompt the model itself fills in is not a second factor.
- Hotline commands for jobs: see decision 6.

## Open questions (decided provisionally)

- Whether `run.start` on live from an agent should also be Board-only. Allowed here because the brief lists "start a run (any preset)" without a deployment condition.
- Whether agent runs should carry their own `origin` (`agent`) in PostgreSQL. Needs a migration that widens two check constraints; not done.
