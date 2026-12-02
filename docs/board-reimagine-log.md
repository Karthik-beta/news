# Board re-imagined: progress log

Running log for the WinUI 3 Board redesign (`docs/board-reimagine-prompt.md`). Newest entry last. Every decision here can be overruled by Karthik; an overrule becomes a follow-up PR.

## 1 Dec 2026: start

- **Scope:** the full brief, as written (Karthik's choice, after a "lean path" alternative was offered and declined).
- **Before the redesign:** #137–#140 are merged. #141 (automations) is green and merges itself once the site smoke check finishes.
- **Phase 0 in progress:** two Opus architects are writing independent drafts of the "Board re-imagined" ADR (0019). Draft B takes a security-first stance on the trust model. A Sonnet agent is checking current versions, release dates and signing costs. Next, a design panel picks between the drafts.
- **Phase 1 started early:** an Opus agent is writing the discovery doc (inventory, credentials, ideas, service needs, concept directions). It needs only the current code, not the ADR.
- **Usage:** the weekly allowance was at 85% with 6 h to reset, so phase 0 work started at once to use the rest.

- **Karthik's decisions (1 Dec):** no paid signing, ever: a self-signed certificate trusted on this machine only. Latest packages and technology only: .NET 11 (not the .NET 10 LTS), Windows App SDK 2.7.0, CommunityToolkit.Mvvm 8.4.2. Where support is unproven (WinUI on .NET 11, Native AOT, packaging the MSIX in CI), a phase 3 spike settles it. Azure Artifact Signing is closed to individuals in India in any case.

## 1 Dec 2026: concept decided (design panel, 3–0)

**Desk (direction A), with changes.** Discovery (`discovery.md`) proposed three directions: A **Desk** (nav rail, Today band over an attention-ordered inbox, detail pane), B **Morning paper** (one editorial Today page opening full detail pages), C **Wire** (time first: a 36-hour swimlane strip over an event feed). Two Opus judges and one Sonnet judge, who did none of the work, each voted A with changes.

Why A won:
- Approving is the most frequent job, and only A keeps the queue in view while you decide: approve-and-next costs one key and no page change. In B, every item needs a Back; in C, the feed buries it.
- Virtualized master–detail lists fit the speed targets: under 100 ms to switch screens and thousands of rows.
- It maps almost 1:1 onto the service's existing `status` reply, so the effort goes to the security-critical pieces (peer identity, the hashed bytes, credentials).

Changes the panel requires (all three or two of three):
- The Today band gets C's time strip: 24–36 h, a "now" line, due schedules, Diary releases and failed runs. It replaces the two-line text digest.
- Spend is a figure against the cap (tokens; estimated cost secondary), not prose.
- Failures and credential warnings rank inside "Needs you"; a credential warning links straight to its row.
- Approve moves to the next gate on its own.
- Moved into v1: Sources, a minimal 7-day Usage, and home versions and rollback.
- Sentence-case headings with rules, no ALL-CAPS labels. Crimson's one job is marking what needs Karthik; a failure is said in words.
- The rendered page sits beside the approval.

Losing options, kept on record:
- B has the strongest News identity and the best overnight read.
- C shows time, the real shape of the scheduler: collisions and gaps.
- A takes the best of each. Kept from discovery: no token streaming, no edition planner, search inside Ctrl+K, a palette that never sends a high-tier command, no Approve on toasts, and faster labelling on the client only.

**Still open:** discovery says secret values never cross the Hotline; rotating the database password stays with the installer. That departs from one line of the brief, so the phase 0 security review decides it, not the panel.

### Found during discovery (bugs fixed in their own PR)
- **Source keys:** the elevated service never sees the FRED, BLS, BEA or OpenAlex keys or the contact e-mail. They are read from the environment only, and under the service manager only `database.env` is loaded. Keyed sources probably fail in runs started from Board.
- **Write-API address:** the service takes `NEWS_API_ORIGIN`, where the write-API key is sent, from the user environment.
- **Secrets with no reader:** three of Board's five secrets (the Cloudflare analytics token, the AWS key pair and the GitHub token) have no reader. Not fixed yet; the credentials design decides what happens to them.

### Karthik's (K) items
Listed in "Phase 0 decided" below.

## 1 Dec 2026: Phase 0 decided (ADR 0019 accepted)

**ADR 0019, "Board re-imagined", is accepted** (`docs/adr/0019-board-reimagined.md`), with amendments appended to ADR 0007 and ADR 0008.

**Design panel: 2–1 for draft A as the base**, with B (the security-first draft) as the losing option. Folded in from B:
- the fake Bureau is Rust (`news-fake-bureau`), running the real `serve_conn` on fixtures, not a C# copy;
- the service, not Board, removes the old `Run` value and the all-users shortcut at switch-over (MSIX virtualises Board's HKCU writes); during coexistence the StartupTask is off and the old shortcut is renamed "(old)";
- `update-bureau.ps1 -Board` installs Board, and `news service install` restarts the service;
- every Board PR launches the unpackaged AOT Release build with `--self-test` (the #137 guard); the packaged smoke test runs only in the release job;
- one required check, `Board`;
- `service.ping` lists its commands, so each feature is gated on the service having it;
- single instance, jump list, Start entry, per-category notification settings, the `newsboard://` grammar, window placement;
- a malformed subject is refused, never hashed, and the C# hash copies raw tokens;
- `StartupHookSupport=false`, no downgrade pushes, CI perf fails at twice the budget. Minimum Windows build 26100 (A).
Cut from both: WebView2 for the page preview (a phase 1 question; the preview uses existing data until then), Corvus (A's in-repo generator instead), packaging and signing on every PR.

**Security review: BLOCKED, now resolved in the ADR.**
- Key-carrying origins come only from compiled constants or the admin-only `database.env` (#142 pinned `NEWS_API_ORIGIN`); every client that carries a key uses a host allow-list, no proxy and bundled TLS roots, tested with hostile environment values.
- Signing: build, sign and publish are separate jobs; the signing job checks out no code, uses no cache and verifies the build's attestation before signing. One Board key now; a service key only if service signing is ever adopted.
- **Until Karthik does K3, K4 and K5 (numbering of the corrected list below), any agent can steal the Board signing key** (agents use his admin GitHub login). With it, an attacker could ship a fake Board update that installs without a prompt and that the service obeys for every high-tier action: start runs, approve and publish pages, cancel, change settings, overwrite credentials. It cannot elevate or read any credential.
- Service self-update is out of this ADR; `update-bureau.ps1` with its UAC prompt stays.
- Vault file names come only from a contract enum; `redact_urls` masks key-like query parameters; setup is one elevated `news.exe` command, never a repo script; approval buttons are never default and wait 1 second after any change; fake pipes exist only in a Fixture build; the service's signature check is exact (one signature, pinned leaf, exact path, Medium integrity only).
- Values cross the Hotline once into an admin-only vault. The three credentials with no reader (Cloudflare analytics, AWS pair, GitHub token) are deleted.

**Next:** phase 3 starts with the spikes (S1 WinUI on .NET 11 with AOT, S2 packaging, S3 identity checks, S4 DPAPI, S5 Low children and Credential Manager, S6 `trust-board`) and the fake Bureau, while phase 1 and 2 finish.

### Karthik's (K) items (superseded by the list below)
The first list here put the signing key before the account switch, sent the key through `gh`, and listed steps whose code did not exist yet. Corrected in "ADR 0019 review fixes" below.

## 1 Dec 2026: ADR 0019 review fixes

The review of #145 (it merged before the review finished) found three majors, fixed in a follow-up PR:
- **The signing key no longer goes through `gh`.** Any Medium process can reroute `gh` (its `%APPDATA%` config, the user's certificate store), and after the account switch the laptop's `gh` login cannot set environment secrets. `news service trust-board` now calls GitHub itself through the hardened client (bundled roots, no proxy, GitHub hosts only), with a short-lived token for Karthik's own account from a device-flow sign-in, held in memory only. It refuses to run unless K4's branch rules, CODEOWNERS and `board-release` environment are in force and no GitHub credential it can find on the laptop belongs to a repository admin. The GitHub connector of Claude sessions and cloud sessions can't be checked; K5 switches them by hand. After the #150 security review, the signing-setup app has Environments write (no Administration), K4's script creates the environment, and the app is uninstalled after K9.
- **The K list is reordered** so each step needs only what exists, and every step waiting for unbuilt code says so. The account switch comes before the signing key, the first release approval before the install, and typing keys in the new Board is gone (keys entered in today's Board move to the vault by themselves).
- **The per-release approval stays** until `board/**`, `contracts/hotline/**` and `design/tokens/**` are code-owned. Until then it is the only human look before a merged Board change is signed.
- Also: the token file is `NewsTokens.g.xaml`, and crimson's jobs are the design spec's (`design/board.md`).

### Karthik's (K) items (in this order; each is one step)
"Ready now" works today; "waits for" names code not built yet. Agents say when it is ready.
1. Turn Developer Mode off: Settings › System › Advanced › For developers. *Ready now.*
2. Set UAC to "Always notify" (Start › `UAC` › top notch), or turn on Administrator protection if offered. *Ready now.*
3. ~~Create a free GitHub account for the agents.~~ Dropped 2 Dec 2026 (one login).
4. Protect the repository: in your own terminal (unelevated, your own `gh` login), run `pwsh scripts/board-ruleset.ps1 -DryRun` to see the changes, then `pwsh scripts/board-ruleset.ps1` and answer `y`. It removes any old "main: code owners" ruleset, keeps `Board` required, and sets `board-release` (you as required reviewer, self-review allowed, `main` only, admins cannot bypass). Run it again: it should say there is nothing to change. *Ready* (script and `.github/CODEOWNERS` on `main`).
5. ~~Switch the laptop to the agents' account.~~ Dropped 2 Dec 2026 (one login); `scripts/agent-identity.ps1` is deleted.
6. If not done yet, enter the FRED, BLS and BEA keys (and OpenAlex if enabled) in today's Board › Settings › Secrets. *Ready now* (#142); they move to the vault by themselves later.
7. Register the "News signing setup" GitHub App from the prepared link in `docs/karthik-tasks.md` (Environments write, Actions read, Metadata read; tick "Enable Device Flow", Create, install on `news` only). *Ready now* once the link is added.
8. Update the service: `pwsh scripts/update-bureau.ps1`, then Update in Board (one UAC prompt). *Waits for* the `news.exe` release with the vault and `trust-board`.
9. Create the signing key: in an administrator terminal, `& "$env:ProgramFiles\News\news.exe" service trust-board --github-app <Client ID>` (it refuses when not elevated), then enter the code it shows at `github.com/login/device` on your phone (only ever a code from a run you started yourself), then uninstall the app. *Waits for* steps 4, 7 and 8.
10. Approve the first Board release in GitHub (Review deployments; works from the phone). *Waits for* the release workflow and a Board build.
11. Install the new Board: in your own terminal (unelevated), `pwsh scripts/update-bureau.ps1 -Board`. It refuses until step 9 has pinned the signing key and step 10's release is published. *Ready* (the `-Board` switch is on `main`); run it after steps 9 and 10.
12. Revoke the removed Cloudflare analytics token, AWS read-only key and GitHub token at their providers. *Ready now.*
13. Approve each later Board release, as in step 10.

Steps 1–12 are once; 13 is per release.

## 1 Dec 2026: switch-over pieces (ADR 0019 §12, K4, K11)

- **K4 is ready:** `scripts/board-ruleset.ps1` and `.github/CODEOWNERS`. Karthik runs it with his own `gh` login; agents never do. Code-owner review lives in a ruleset ("main: code owners"), because `trust-board` will check `GET /rules/branches/main`, which shows rulesets only; `Board` stays in the classic branch protection. The ruleset also dismisses approvals on a new push, so an approval covers what was reviewed. CODEOWNERS adds `scripts/board-ruleset.ps1` itself to the ADR's list.
- **K11 is ready:** `pwsh scripts/update-bureau.ps1 -Board` checks the newest `board-v*` release against `board-channel`'s App Installer file, the package's hash, its attestation and the signer pinned in `board-trust.json`, then installs that verified copy with `Add-AppxPackage -Path` and registers the channel with `-AppInstallerFile` for updates (review of #175).
- **Decision: the pin file is readable by Users.** `trust-board` writes `board-trust.json` admin-only, then sets its access list to administrators write, Users read. Pins are public certificate hashes, and `-Board` must read them unelevated. No pin has been written anywhere yet, so nothing needs migrating.
- **Decision: switch-over is a release gate, not a Standing key.** `news_service::switchover::SWITCHED_OVER` is `false`; the switch-over PR sets it to `true`, and the release built from it removes the old Board's `Run` value, all-users shortcut and per-user shortcut at its first start, then writes `board-switched-over` in the install folder. Reasons: no database is needed at start, nothing that can write PostgreSQL can trigger it, and it runs only once Karthik has installed that release. Overrule by asking for a Standing key instead.
- **Coexistence:** the first time the pinned, packaged Board connects, the service renames the all-users shortcut to "News Board (old)".
- **No longer created:** `news service install` adds no log-on entry or Start shortcut, and `news board autostart on` refuses. Existing entries stay until switch-over.

## 2 Dec 2026: K5 is ready (`scripts/agent-identity.ps1`)

*Superseded the same day: see "One GitHub login" below. The script is deleted.*

- **K5 is ready:** `pwsh scripts/agent-identity.ps1 -DryRun`, then `pwsh scripts/agent-identity.ps1`. Karthik runs it himself, unelevated, after K4 (K4 needs his admin login, which K5 removes). Agents never run it, `-DryRun` included (no environment check, per ADR 0007: a real run needs a person to type `yes` and sign in).
- **What it sweeps** (the same list as `trust-board`'s K5 check): gh `hosts.yml` users and keyring (every directory gh may use), Git Credential Manager entries `git:https://github.com` and `git:https://<user>@github.com`, `~/.git-credentials` (and `~/.config/git/credentials`), `_netrc` and `.netrc` (the `default` block too), `GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN` and `GITHUB_PERSONAL_ACCESS_TOKEN` in the process, user and machine environment, and a GitHub token in `~/.claude.json`. It shows the login of each (`gh api user` with that token, read-only, token never printed; the entry's own user name where there is no readable token) and leaves alone what it cannot attribute.
- **Removal, after one typed `yes`:** `gh auth logout --hostname github.com --user <user>`, `cmdkey /delete:<target>`, deleting the `github.com` line or block from the file (other entries stay), blanking the token value in `~/.claude.json`, `[Environment]::SetEnvironmentVariable(<name>, $null, 'User')`. Files are rewritten through a temp file in the same folder and swapped in. A token in the user field (`https://<token>:x-oauth-basic@github.com`, netrc `login <token> password x-oauth-basic`) is treated as the secret, shown as `<hidden>`, and its owner is found with `gh api user`. For gh's config folders other than the first, the logout runs with `GH_CONFIG_DIR` set. Credential Manager secrets are read with `CredRead`; when a token cannot be read the script warns instead of trusting the entry name. `~/.claude.json` is edited only after Karthik closes every Claude session and types `closed` (running sessions rewrite it); otherwise it prints the manual edit. Machine-wide variables need an elevated terminal, and a token that exists only in this process is never "removed": the script says to close the terminal and check the PowerShell profile. Both are printed as manual steps. (Fix round on #180 also fixed `trust-board`'s netrc parser: `default` is a keyword only where a block starts, and a token in the user field is now collected there too.)
- **Then:** it tells him to sign in to github.com as the agents' account in the browser, runs `gh auth login --hostname github.com` (he types everything; the script never sees a password or token), and checks `gh api user` is not `Karthik-beta` and the repository role is `write`, not `maintain` or `admin`. It ends with the reminder to reconnect the GitHub connector of Claude sessions and cloud sessions, which only he can do.
- **Idempotent:** a second run finds nothing of his, skips the sign-in when the agents' account is already active, and repeats the check. `-DryRun` removes and signs in nothing.
- **Open:** `.github/CODEOWNERS` does not yet list `scripts/agent-identity.ps1` (`board-ruleset.ps1` was added the same way). Add it so the script Karthik runs with his own rights needs his review.

## 1–2 Dec 2026: the app, built

- **All 10 screens are on `main`,** each with one review (security review for Credentials and the service changes) and one fix round: the shell (#158), Credentials (#163), Sources and Usage (#164), Runs (#165), Desk (#166), Home versions and Docker (#167), Settings (#168), Start a run and Labelling (#169). #170 added what the screens lacked (ping `commands`, credential last use, `sources.probe` with a 30 s cooldown per source, usage by model and step, run tokens and AI calls, `home.list`), and #171 wired it in.
- **Fake Bureau** (#162): the real Hotline loop on the contract fixtures; a wrong approval hash gets `gated`, as the real service answers.
- **Seen, not just compiled** (#173, #174): CI opens every screen under Native AOT (warm switch 29–98 ms against 100) and takes 72 screenshots at a true 1280×800 and at 720×480. The first run caught a crash in Runs (a resource cast under AOT). A visual test of the screenshots found 3 blockers and 7 majors, all fixed in #174 (decisions V1–V11 in `design/board.md`).
- **Release and identity** (#172): `board-release.yml` builds, signs (no checkout, attestation verified, signer pinned) and publishes; a CI probe installs a throwaway-signed package and runs the service's own peer checks. Proven: the package family, a tampered copy, two signatures, a look-alike package, `Invoke-CommandInDesktopPackage` and an elevated Board are all refused. Correction: with the certificate in TrustedPeople only, Windows answers `ERROR_SUCCESS`; the pin still decides.
- **Switch-over** (#175): above.
- **Still open:** `trust-board`'s GitHub upload (K9) is in its security fix round (#176); a polish round (#178: Desk strip labels, Runs showing the run asked for, the form template drawn in CI).
- **Advisories handled:** `ws` < 8.23.0 overridden (#177, dev tooling only). RUSTSEC-2026-0620 (`curve25519-dalek` 4.1.3, AVX-512) is ignored with a reason in #176 (lands with it): it needs a nightly build, and X25519 is unaffected.

## 2 Dec 2026: one GitHub login (K3 and K5 dropped)

- **Karthik's decision:** no separate agents' account; agents keep using his own login, a repository admin. Overrule by reinstating K3 and K5.
- **On GitHub (done):** the `main: code owners` ruleset is deleted (an author can never approve their own PR, so it blocked every code-owned PR); `board-release` allows self-review, so he can approve a release his login merged. Kept: he is its only required reviewer, admins cannot bypass, `main` only.
- **`trust-board` (K9):** checks the app and `board-release` only. Removed: the ruleset and CODEOWNERS checks, the self-review check, the typed bypass confirmation and the K5 credential sweep (and its `credentials_checked` output). `scripts/agent-identity.ps1` and its tests are deleted.
- **What is lost:** an agent holding his admin login can change `board-release`'s settings or secrets, or approve a release itself. The release approval now catches accidents, not a compromised agent.

## 2 Dec 2026: the egui Board is removed with the switch-over (ADR 0019 §12)

- **Karthik's decision:** switch over and remove at once. No coexistence period and no 14-day wait. The PR deletes `cli/crates/news-board`, the `news board` subcommand, eframe, egui, `tauri-winrt-notification` and the GUI DLL delay-load rules, `set_logon_entry`, `set_start_menu_shortcut`, `Client::LegacyBoard` and its branch in `Classifier::classify`, and `cli/crates/news/tests/postgres/board.rs` (a test of the egui client). The H tier admits the packaged-Board rule only. The fonts moved to `board/assets/fonts/`.
- **Decision: the `SWITCHED_OVER` gate is gone** (it replaces the 1 Dec "release gate" decision above). Nothing is left to switch, so the one-time cleanup (the HKCU `Run` value `NewsBoard`, the all-users shortcut under either name, the per-user shortcut) runs at every service start until its marker `board-switched-over` exists. The coexistence rename of the all-users shortcut is gone. Overrule by asking for the gate back.
- **Start at sign-in:** Board (not the service) asks Windows once to enable its StartupTask (`board/src/NewsBoard.App/StartAtSignIn.cs`): `GetAsync`, then `RequestEnableAsync` only when the state is `Disabled`, then a `LocalSettings` record so it never asks again. Skipped in Fixture and self-test runs. Not built or run locally; the Board (Windows) CI job is the check.
- **Merge order:** merge only after the new Board is installed (K11). Until then the egui Board is the only Update and approval UI.
