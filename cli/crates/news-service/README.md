# news-service

The Bureau service host ([ADR 0007](../../../docs/adr/0007-bureau-service-and-board.md), [ADR 0008](../../../docs/adr/0008-chief-in-the-bureau-service.md) §9): startup, the singleton lock and its fence, recovery, the pools, Chief's and Rota's ticks, and the Hotline's command handlers.

## Install it (you run this, in your own terminal)

```
news service install --dry-run   print the plan; changes nothing
news service install             copy news.exe to Program Files and register the service under your account
news service stage <news.exe>    stage a new build for an update from Board
news service start | stop | status
news service uninstall           stop and remove the service and the install folder
```

`install`, `stage` and `uninstall` re-launch `news.exe` elevated if the terminal is not (Windows asks permission). Run them from the build you want, for example `cli\target\release\news.exe service install`.

`install`:

1. Checks that the account (`.\<you>`, or `--account`) resolves to your own SID (`S-1-5-21-…`); anything else is refused before an access list is touched.
2. Asks for your Windows password at a prompt that does not echo. Only you type it. It is read with `ReadConsoleW` into one buffer allocated at full size, passed from that buffer to the Service Control Manager with `ChangeServiceConfigW`, and zeroed when it is dropped; it is never in a Rust `String`, the standard input's buffer, or the `windows-service` crate. (The console host's input buffer and the SCM are Windows'.) Use the account password, not the Windows Hello PIN.
3. Copies `news.exe` to `%ProgramFiles%\News\news.exe` and sets the folder's access list: owner Administrators; SYSTEM and Administrators full control; Users read and execute; nothing inherited. A build tool or agent running as you cannot change the binary the service runs. A build staged before this install is deleted.
4. Grants your account the "Log on as a service" right (`CreateService` does not).
5. Creates `NewsBureau` (or updates it if it exists, which is how you change the stored password after changing your Windows password): runs `%ProgramFiles%\News\news.exe service run` as `.\<you>`, delayed automatic start, restart after 5 s, then 60 s, then 60 s, also after a deliberate non-zero exit (the update restart). The service keeps only `SeChangeNotifyPrivilege` (`SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO`); every other privilege is removed from its token and from the processes it starts.
6. Lets your account query, start and stop the service without elevation (one access-list entry for your SID, added with `SetEntriesInAclW`), so Board's "Start service" works.
7. (It adds no log-on entry or Start shortcut for Board: the packaged Board brings its own. See "Cleaning up the egui Board" below.)
8. Records the News repository root (`--root <path>`, default: the repository `install` is run from) in `%ProgramFiles%\News\repo-root`, in the same administrators-only folder. The service starts in `C:\Windows\System32`, so Audit finds `pipeline/eval/` through this file, not the working directory.
9. Copies `DATABASE_URL` and `NEWS_DB_SCHEMA` from the repository's `.env` to `%ProgramFiles%\News\database.env`, which only SYSTEM and Administrators can open (it holds the database password). The installed service reads only this copy: `.env` and your user environment can be changed by any process running as you, unelevated, and must not choose the database the elevated service trusts. Run `install` again after changing them; the service log says when `.env` names another database than the copy.

When the service starts (from the SCM or `--console`) it holds the repository root and its `work/` open, so neither can be renamed or swapped while it runs, and refuses to start (exit code 76, explained in Board and `news service status`) if either, or a folder above them, is a link. It also checks, on the open handles, that their real paths are the ones named, so a link swapped in above them is caught. Elevated, it then makes `work/` and everything in it admin-only (owner Administrators; SYSTEM and Administrators full control; Users read) and deletes every link (symbolic link or junction) inside it, never following one; anything left not owned by Administrators also stops the start (code 76). Your unelevated processes, and the tools the service starts, can read `work/` but not create, change or delete anything there. So in the main checkout these commands need an administrator terminal while the service is installed: `news render`, `news save`, `news ai accept` and `news ai fallback` (pages and AI files under `work\`), `news discover|fetch|parse` (the Morgue under the recorded root), `news prune`, and `news check`'s link-cache save (`work\cache\proof-links.json`). R-tier commands, `news service status` and Board only read. Updating with Board's `service.update` before re-running `install` once after this change leaves the service refusing to start (no `database.env`) until `install` is run. Under the SCM, `NEWS_ROOT` and `NEWS_WORK_DIR` must not be set in its environment. Ghost keeps its per-job folders in `%ProgramFiles%\News\ghost\`: `out\<job>\` is Ghost's own and `<job>\` the call's, the only folder opened to your account (and labelled Low). If Redirection Guard cannot be turned on, `work\service-note.txt` says so (shown by `news service status`) and so does the service log.

Audit's repository root is, in order: `NEWS_ROOT` in the service's environment (console mode only), the recorded `repo-root`, then `pipeline/eval/` at or above the working directory (console mode inside the repo). A setting that points at a folder without `pipeline/eval/` is an error. With none found the service logs a warning naming `NEWS_ROOT`, and every Audit step fails with "the repository root is not set". Run `install` again from the repository to change the recorded root.

Board and `news run status` talk only to a Hotline served by the installed binary, and the service accepts H-tier commands only from the packaged Board (the pinned package family, its image under `WindowsApps` and the pinned signer; `src/trust.rs`, ADR 0019 §6.2).

### Cleaning up the egui Board (ADR 0019 §12, `src/switchover.rs`)

The egui Board is gone, but a laptop that had it still carries what it wrote. At its start the service removes, once, the HKCU `Run` value `NewsBoard` (only when it starts the installed `news.exe` with `board`), the all-users shortcut "News Board.lnk" (or "News Board (old).lnk"), and your `%APPDATA%\…\Programs\News Board.lnk` when it targets the installed `news.exe` with `board`, then writes `board-switched-over` in the install folder. Shortcuts are touched only when they are regular files (no link of any kind); the per-user link is read by a small Rust parser, never by the shell. A failure leaves no marker, so it is tried again at the next start. Nothing writes these entries any more, so `src/switchover.rs` can be deleted once the laptop is clean.

If the first start fails with error 1069 or 1326 and passwordless sign-in is on, turn off "only allow Windows Hello sign-in for Microsoft accounts" (Settings, Accounts, Sign-in options), run `install` again, and turn it back on. The service must run as your account because `claude -p` uses your Claude login and Docker runs under your user. Updating replaces files in Program Files, so your account must be an administrator (the service's log-on token is not filtered by UAC).

`news service run` is the SCM entry point; from a terminal it falls back to console mode (`--console` forces it), Ctrl-C stops it.

## Updating from CI (no local build)

CI builds the release `news.exe` on Windows after every green push to `main` (`.github/workflows/release-exe.yml`) and signs a build-provenance attestation for it. To update without compiling on this laptop, run:

```powershell
pwsh -ExecutionPolicy Bypass -File scripts/update-bureau.ps1
```

It downloads the latest build, refuses it unless the recorded SHA-256 matches and `gh attestation verify` proves it came from that workflow on `main` at the run's own commit (GitHub-hosted runner), then stages it through the installed `news.exe` (one UAC prompt) and checks the staged copy's hash. Press Update in Board (Settings, Service) to swap it in and restart, then restart Board. The downloaded file is never run elevated. `-VerifyOnly` downloads and checks without staging.

## Updates (`news service stage`, then `service.update` from Board)

`news service stage <path>` (elevated) copies the new build to `%ProgramFiles%\News\news.exe.new`, sets the same access list on it, and writes its SHA-256 to `news.exe.new.sha256` beside it; the service downloads nothing. From Board, `service.update` refuses unless the service runs the installed binary and the staged file matches its recorded hash; it then stops new `ai` and `publish` claims, waits until no AI call or publish is in flight, checks the hash again, renames `news.exe` to `news.exe.old` and the staged file into place, deletes the hash file, and exits with code 75, which the SCM's failure actions turn into a start of the new build. A run keeps its steps in PostgreSQL, so Chief's recovery continues it at the next unfinished step. Board compares `service.ping`'s `build` with its own and asks for a restart before it sends another H-tier command.

## Docker (`docker.status|start|stop`)

Through the `docker` command line (a `Runner` trait, faked in tests). Only `news-postgres`, `news-otel` and `news-dynamodb` can be started and stopped; the shared ClickHouse is health-checked only; any other name never reaches a command line.

## Modules

`host` (the loop), `handlers` (the Hotline's commands), `reads` (R commands, shared with the terminal), `log` (the 2,000-line ring), `docker`, `update`, `install` (the plan and the Windows administration; the Win32 calls are in `news-win`).
