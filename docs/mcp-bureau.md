# Operate the Bureau from Claude Code (`news mcp`)

`news mcp` is a local MCP server (spec revision 2026-07-28, stdio) that lets a Claude Code session do what Karthik does in Board: read the Bureau's state, start and cancel runs, and answer approval gates, within the rights in [ADR 0020](adr/0020-agent-client-on-the-hotline.md). It talks to the Bureau service over the Hotline, the same pipe Board uses.

## Rights

| Can | Cannot, ever |
|---|---|
| Read everything Board reads: status, runs and run detail, gates with their subject, the Lineup, presets and their arguments, sources and health, usage, home versions | Credentials and the vault |
| Read the event log of a deployment (`events_summary`, default `local`) | Standing settings |
| Start any preset (arguments checked against its declaration) and cancel a run | Install, update, stop or restart the service; control containers; `trust-board` |
| Requeue dead jobs: one job, or a class of at most 50 | Publish or roll back the home page; answer forms or labels; pause, resume, Lineup cancel |
| Approve, request changes to or reject a gate, **only when the service's `NEWS_DEPLOYMENT` is `local`** | Answer a gate on live: the service says "approvals on live are Board-only" |

The service enforces this, not the MCP process: only the installed `C:\Program Files\News\news.exe mcp` is an agent client, and a process inside a run's AI job is refused every action. Every action an agent sends, allowed or refused, is in the service log (Board, Service log) and a `service` event as `agent <command> ...`.

## Tools

| Tool | Does |
|---|---|
| `bureau_status` | State of the service, heavy slot, what runs, waits, is queued or due, and what is wrong |
| `runs_list`, `run_get` | Recent runs; one run with its steps, gates and Wrap |
| `lineup_list`, `presets_list`, `sources_list`, `usage_history`, `home_versions` | The queue; presets and their arguments; sources; AI usage; home page versions |
| `gates_list`, `gate_get` | What waits for an answer; one run's open gate with its whole subject and `subject_sha` |
| `gate_answer` | Approve, request changes (note required) or reject, with the `subject_sha` `gate_get` returned. Refused unless that subject was read in this session; local only |
| `run_start`, `run_cancel` | Start a preset (`if_busy: "queue"` joins the Lineup when the heavy slot is busy); cancel a run |
| `jobs_dead`, `jobs_retry` | Dead jobs by class; requeue one job or a class of at most 50 (PostgreSQL, like `news jobs`) |
| `events_summary` | Step timeline, failed jobs and calls, AI calls, request latency and the slowest operations from ClickHouse (`since`, `deployment`, `run`) |

Results are the Bureau's own text with the structured JSON beside it. Errors say what happened and carry the hint. Figures are the Bureau's; nothing here converts currencies, units or fiscal periods.

## Turn it on

1. Update the service to a build that includes this change (it classifies the agent client): from Board, Settings, Updates, or `news service install` in an administrator terminal, then restart the service.
2. Install `news.exe` to `C:\Program Files\News\` (the same install step).
3. Restart Claude Code in this repository. It reads `.mcp.json` (entry `news`) and asks once whether to trust the project's MCP servers; approve it. `/mcp` should list `news` as connected.
4. For `jobs_dead` and `jobs_retry`, Claude Code needs `DATABASE_URL` in its environment (`.mcp.json` passes it through), as `news jobs` does. `events_summary` needs `bun` on PATH and ClickHouse up (`bun run infra:up`).
5. To let an agent answer gates, run the local mock deployment ([local-deployment.md](local-deployment.md)); its service has `NEWS_DEPLOYMENT=local` recorded by `news service install`.

For development, `cargo run -p news -- mcp` serves the same tools. It is not the installed image, so the service treats it as an ordinary terminal client: reads work, starts, cancels and gate answers are refused.

## Turn it off

Remove the `news` entry from `.mcp.json`, or deny it in Claude Code's `/mcp`. Nothing is left running: the server lives only as long as the session.

## Checking it by hand

```powershell
'{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | & "$env:ProgramFiles\News\news.exe" mcp
```

prints one JSON line with the tools. Tests: `cargo test -p news-mcp -p news-hotline` (the protocol and the rights table against the fake Bureau), `cargo test -p news-service` (the service's local-only and audit rules).
