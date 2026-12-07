# ADR 0019: Board re-imagined (WinUI 3, MSIX, signed-client trust)

- Status: accepted (design panel 2–1 for architect draft A as the base, with draft B's parts listed below folded in; security review of 1 Dec 2026 returned BLOCKED, and every finding is resolved in this record; 1 December 2026)
- Date: 2026-12-01
- Brief: `docs/board-reimagine-prompt.md` (Phase 0). Progress and votes: `docs/board-reimagine-log.md`
- Supersedes, each on the day named in §12 and not before: ADR 0007 decisions 3 (Board on egui), 4 (Board inside `news.exe`), 5 (Board at log-on), the Board half of 11 (secrets) and the Notifications section; ADR 0008 §8.2's H-tier image rule (`image_is_ours` and `argv1_is_board`), §8.3's "Board and the service are one binary" versioning rule and §14's Board build rules. Amendment sections are appended to both records.
- Builds on: ADR 0007, ADR 0008 (and its 28 Nov 2026 security amendment), PRs #125, #126, #129 (service hardening), #135, #136 (attested release `news.exe`), #137 (the release-only start crash), #142 (source keys reach the service; `NEWS_API_ORIGIN` pinned from `database.env`), #143 (approval-hash golden vectors)
- Decided by Karthik and not reopened here (chat, 1 Dec 2026): WinUI 3 on the latest stable Windows App SDK, C# on the latest .NET, MVVM with CommunityToolkit.Mvvm, Windows 11 only. **No paid signing, ever:** a self-signed certificate trusted on this machine only. Latest packages only: .NET 11, Windows App SDK 2.7.0, CommunityToolkit.Mvvm 8.4.2, CommunityToolkit.WinUI 8.2.251219; where support is unproven, a spike with a stated fallback settles it. The app lives in a top-level `board/` folder.

## Context

Board today is the egui app inside `news.exe` (`news board`). The service admits an H-tier command (start, approve, cancel, settings) only when the client image is the installed, admin-only `%ProgramFiles%\News\news.exe` started with `board`, the client is Karthik's SID at Medium integrity or above, and it is outside the AI marker job (ADR 0008 §8.2, `news_hotline::admit`). Board writes secrets straight into Windows Credential Manager, and nothing secret crosses the Hotline (ADR 0007 decision 11).

A separate WinUI 3 app, packaged as MSIX and updated by itself, breaks three things the current design leans on:

1. **Identity.** Board is no longer `news.exe`. An MSIX app runs from `C:\Program Files\WindowsApps\<PackageFullName>\`, which changes with every version. Package identity alone can be borrowed: `Invoke-CommandInDesktopPackage` runs any executable with an installed package's identity, and with Developer Mode on (as it is on this laptop, #125) any unelevated process can register a loose-file package with our name and publisher.
2. **Lockstep.** Board and the service were one binary. They now update separately.
3. **Hashing.** `subject_sha` and `form_sha` are computed in Rust (`news_core::tier`). A C# client must reproduce them byte for byte, or every approval is `gated`.

Two findings from discovery shape the credentials design: service-read secrets sit in Credential Manager, which any Medium process running as Karthik can read (`CredReadW` has no per-process access list); and three of Board's five secrets have no reader at all.

The actor that matters throughout is **a non-admin process running as Karthik at Medium integrity**: a development agent, a script, a compromised dev dependency. Low-integrity `claude -p` children are already refused the pipe (ADR 0008).

## Decision

### 1. Technology and versions

"Latest stable" means released on or before 17 Nov 2026 and not a preview. Checked 1 Dec 2026 against NuGet, the .NET release index and the runner image (`versions-research.md` in the drafts folder).

| Technology | Version | Released | Note |
|---|---|---|---|
| Windows App SDK (`Microsoft.WindowsAppSDK`, WinUI 3 inside it) | **2.7.0** | 17 Nov 2026 | Exactly 14 days old. Fallback for a 2.7.0 regression: 2.6.5 (3 Nov 2026). 2.x is "Current", serviced to 29 Apr 2027 |
| .NET | **11.0.0**, SDK **11.0.100** | 10 Nov 2026 | STS, supported to 14 Nov 2028 (the same date as .NET 10 LTS). On the `windows-2025` runner image 20261124. WinUI on `net11.0-windows` is unproven: spike S1 |
| C# | **15** (the `net11.0` default) | 10 Nov 2026 | `LangVersion` left at the default, never pinned lower. The TFM mapping is inferred from the language-version page |
| Native AOT (`PublishAot`) | the .NET 11 ILCompiler | 10 Nov 2026 | Supported for WinUI since WinAppSDK 1.6; open issues on 2.x. Spike S1 |
| CommunityToolkit.Mvvm | **8.4.2** | 25 Mar 2026 | Source generators; trim- and AOT-safe |
| CommunityToolkit.WinUI (Controls.*, Primitives) | **8.2.251219** | 20 Dec 2025 | Newest stable; 8.3.x is preview only. Used only where a control earns its place |
| Microsoft.Windows.CsWin32 | **0.3.371** | 10 Nov 2026 | Source-generated P/Invoke: pipe, process and token queries, SCM, `Shell_NotifyIcon` |
| xunit.v3 / Microsoft.NET.Test.Sdk | **4.0.3** / **18.12.0** | 9 / 11 Nov 2026 | Unit tests on Linux and Windows |
| nuget-license (dotnet tool) | **4.0.19** | 16 Nov 2026 | Licence allow-list in CI |
| actions/setup-dotnet | **v6.1.0**, SHA-pinned | 3 Nov 2026 | GitHub's own action, inside the repo's allow-list |
| Windows SDK (`signtool`, `makeappx`) | 10.0.26100 on the runner | runner image 20261124 | The first CI PR records the exact build |
| Windows | **Windows 11, `MinVersion` 10.0.26100.0** (24H2 platform; 25H2 shares it), `MaxVersionTested` 10.0.26300.0 (this laptop) | — | No Windows 10 code paths. 24H2 is also the floor for `consoleAllocationPolicy`, which `news.exe` already uses |
| Rust (service side) | unchanged: current stable toolchain, edition 2024 | — | Service additions use the existing crates |

Not used: WPF, WinForms, UWP, .NET Framework, Win32 UI controls or dialogs, WinAppDriver (unmaintained), H.NotifyIcon (newest stable is a year old), WinUIEx (`AppWindow` covers window placement), WebView2 (see §6.4), Corvus.Text.Json, NJsonSchema, JsonSchema.Net (see §8).

**Deployment.** x64 only. .NET self-contained and Windows App SDK self-contained (`WindowsAppSDKSelfContained=true`): a sideloaded install fetches no framework package, and the runtime updates with Board.

**Process model.** Packaged, `runFullTrust`, Medium integrity. Never an AppContainer (the Hotline DACL names Karthik's SID only) and never elevated (app notifications fail silently when elevated, and the service refuses an elevated Board, §6.2). An elevated Board shows a banner saying so and sends no H-tier command.

### 2. Location and structure

A new top-level `board/`: outside `cli/` so Board-only PRs don't run the Rust jobs, outside `site/` (Bun). One .NET world, one CI area.

```
board/
  NewsBoard.slnx
  Board.Linux.slnf               filter: the projects that build and test on Linux
  global.json                    SDK 11.0.100, rollForward latestPatch
  Directory.Build.props          net11.0, Nullable, TreatWarningsAsErrors, AnalysisLevel latest-all, Deterministic,
                                 ContinuousIntegrationBuild, StartupHookSupport=false, NuGetAudit (§11.4)
  Directory.Packages.props       central package versions; RestorePackagesWithLockFile; CI restores --locked-mode
  nuget.config                   nuget.org only, packageSourceMapping "*" -> nuget.org
  src/
    NewsBoard.App/               net11.0-windows10.0.26100.0, WinUI 3, single-project MSIX (Package.appxmanifest).
                                 Views (XAML, x:Bind only), shell, toasts, tray, jump list, activation, Themes/NewsTokens.g.xaml
    NewsBoard.Core/              net11.0, no WinUI: view models (CommunityToolkit.Mvvm), Format (content-style, IST),
                                 GateSnapshot and GateHash, redaction, Today and inbox rules. Tested on Linux
    NewsBoard.Contracts/         net11.0, GENERATED from contracts/hotline and contracts/cli/envelope (never hand-edited)
    NewsBoard.Hotline/           net11.0: frame codec and client behind IHotline; transport is an interface
    NewsBoard.Platform/          net11.0-windows: CsWin32 code only: pipe transport and the server check (§6.3),
                                 SCM queries, Shell_NotifyIcon
  tests/
    NewsBoard.Core.Tests/        Linux: view models against fixtures, hash goldens, formatting, redaction
    NewsBoard.Windows.Tests/     Windows: pipe client against the fake Bureau, server-check P/Invoke
  tools/ContractGen/             the generator (§8)
  (no fixtures/: the fake Bureau serves contracts/hotline/fixtures/, §7.4 as amended 1 Dec 2026)
  packaging/                     visual assets, the .appinstaller template
  signing/                       NewsBoard.cer (public) and its SHA-256 pin, for reference only
```

- One rule per layer: views bind only to view models; view models talk only to `IHotline` (`RequestAsync(cmd, args)`, `SubscribeAsync(topics)`); nothing but `NewsBoard.Platform` calls Win32. A screen never builds frames.
- MVVM: one `ObservableObject` per screen, `[ObservableProperty]` and `[RelayCommand]`, `x:Bind` only (reflection `{Binding}` breaks under AOT). A small hand-written composition root in `App`, no DI container.
- The "build a Board screen" skill (brief, "Unblock the agents") records this layout once the shell and the first screen exist.

### 3. News design rules on Fluent

News wins on content; Fluent wins on window chrome and system surfaces. This record fixes the principles; the values (radii per surface, Mica kind, overlay edges, row heights, the type ramp) belong to the Board design spec in `design/` (phase 2, decisions W1–W11) and its rows in the decisions log.

- **Tokens stay the source of truth.** `bun run tokens` gains a XAML target, `board/src/NewsBoard.App/Themes/NewsTokens.g.xaml` (the name the Board design spec, `design/board.md`, uses; both palettes, type sizes, spacing, radii, rule widths). CI fails on a stale generated file, and a test fails on a literal colour, font size or corner radius in XAML or C# outside it, as Board's Rust test does today.
- **Backdrop.** Mica on the chrome only (title bar, navigation pane). Content is opaque `color.paper`, so ink sits on a known colour and screenshots are deterministic.
- **No cards, no shadows on content.** Rules and spacing structure everything.
- **Accent is ink.** The app's accent resources are overridden to ink. Crimson's jobs are a short fixed list owned by the Board design spec (`design/board.md`, R15): one status job, marking what needs Karthik, plus the brand jobs the site already fixes (the wordmark, the current screen, form errors, charts). Never a count, a failure, a button or a toast.
- **No green or red for good or bad.** InfoBar severities are said in words with a glyph; success has no colour.
- **Type.** Fira Sans (interface) and Literata (wordmark, headings) from the frozen-`tnum` Latin subsets in `board/assets/fonts/` (moved there from the egui crate, 2 Dec 2026), packaged; Segoe Fluent Icons for glyphs only, always with words where meaning matters.
- **Motion.** Page transitions off (they cost the 100 ms switch budget); nothing animates on its own; the Windows "Animation effects" setting is respected.
- **Theme.** Follows Windows with a manual override; High Contrast uses the system resources unchanged.
- **Charts.** Drawn with XAML shapes from data by one small chart component following `design/charts.md`. No chart library.
- **Numbers and dates.** One `Format` class in `NewsBoard.Core` does every number, date and time, by `design/content-style.md` (true minus, numbers as the source states them, no unit or currency conversion), in the time zone from `service.ping` (`Asia/Kolkata`), never the machine's. An analyser bans `ToString()` on numeric and date types outside `Format`.

### 4. Packaging, identity and Windows integration

- **MSIX**, single-project packaging, x64. Identity `Name="News.Board"`, `Publisher="CN=News Board Signing"` (equal to the certificate subject byte for byte; stable forever, so no "Dev" or personal name in it), `PublisherDisplayName` "News", `DisplayName` "News Board", short name "Board", app id `Board`, executable `NewsBoard.exe`. The package family name is **`News.Board_zm4e8vt6d8a7c`** (computed by `news_service::trust::family_name` and checked against Microsoft's `8wekyb3d8bbwe`; S2 confirms it from the built package).
- **Version** `1.0.<release run number>.0`: four parts, each ≤ 65535, strictly increasing, which App Installer requires. Major.Minor live in `board/Directory.Build.props`. About shows the version, commit and its date.
- **Start menu** entry from the manifest. Taskbar pinning is Karthik's own click.
- **Start at sign-in:** `windows.startupTask` (`TaskId` `BoardAtSignIn`), shipped `Enabled="false"`. Board calls `RequestEnableAsync` once, at its first packaged run (`StartAtSignIn.cs`, 2 Dec 2026), and records that it did, so it never fights a "disabled by user" choice. Board starts minimised to the tray at sign-in.
- **Single instance:** `AppInstance.FindOrRegisterForKey("board")`. A second launch redirects its activation to the first and exits. **A redirected activation carries only a `newsboard://` link** that has passed the grammar below; command-line arguments and anything else are dropped.
- **Protocol `newsboard:`**, accepted shapes only: `newsboard://run/<run id>`, `newsboard://gate/<run id>/<gate>`, `newsboard://screen/<name>` (`<name>` from a fixed list), ids matched against the contract patterns. Anything else is ignored and logged. **Every activation only navigates** (protocol, toast, jump list, tray, command palette, command line): none can start, approve, cancel or change anything, because any program and any web page can send one.
- **Toasts** (`AppNotificationManager`, the packaged COM activator): buttons "Open run" and "Review gate" navigate only. Approvals happen in the app, beside the subject they bind to. Per-category settings in Board (gates waiting, run failed, run finished, credential warnings, service state); Windows Focus is respected by the platform; Board keeps its own notification history.
- **Tray:** `Shell_NotifyIcon` through CsWin32, a WinUI `MenuFlyout` as its menu, navigation only ("Open Board", "Today", "Needs you"). State by shape, never colour, and the tooltip says it in words.
- **Jump list:** Today, Needs you, Runs, Credentials (navigation only).
- **Window placement:** size, position, monitor and maximised state in `ApplicationData.LocalSettings`. A window that would land off-screen moves to the primary monitor.
- **App data:** everything Board writes (settings, placement, notification history, crash reports) lives under the package's `ApplicationData`, which uninstall deletes. Board stores nothing in Credential Manager (§9), so a clean uninstall leaves nothing.
- **Never crash silently** (the #137 lesson): `Program.Main` wraps start-up. A failure before the main window exists shows a plain WinUI error window with the reason and the crash-report path. If WinUI itself cannot start, the reason goes to `LocalState\crashes\` and a toast. CI launches the release build on every Board PR (§11.2).
- **Crash reports:** exception type, message and stack, passed through the same redaction as the service log (§9.6). No heap dumps: Board configures no WER LocalDumps, and its reports never include memory.
- **Identity assets** (icon set, tray shapes, badge, splash) follow the phase 2 identity decisions: a crimson tile with a paper Literata N and the chart rule and tag; monochrome tray shapes.

### 5. Signing

**Route: self-signed, trusted on this machine only.** No purchase, now or later. Cost: none.

**Keys.** One key now: the **Board key** (`CN=News Board Signing`, RSA 3072, SHA-256, EKU code signing only, `basicConstraints CA=false`, valid 3 years). It signs `NewsBoard.exe` (Authenticode, embedded, so the service can check the running image) and then the `.msix`, both with an RFC 3161 timestamp so signatures outlive the certificate. Its certificate goes into `LocalMachine\TrustedPeople` (MSIX sideloading needs a machine store; Trusted People, not Root, so it is never a CA). A separate **service key** is created only when service signing exists (§10.2), never reused from the Board key: a Board signature yields Medium code the service admits for H-tier commands; a service signature would yield elevated code.

**Setup is one elevated command from the admin-only install,** never a repo script: `news service trust-board --github-app <client id>` (Karthik runs it once, in an administrator terminal; `--rotate` adds a second pin for rotation and takes the same path). **It refuses when it is not elevated** (it does not re-launch itself: an elevated window would close with the thumbprint in it), when it is not the installed `%ProgramFiles%\News\news.exe`, and when a pin exists and `--rotate` is not given. **It runs no `gh` and no other program for the GitHub part:** `gh` reads its configuration from `%APPDATA%` (for example `http_unix_socket`) and its TLS trust from the Windows user store, both writable by any Medium process, and after the identity split the laptop's only `gh` login is the agents' Write account, which cannot create environments or set their secrets. It:
1. gets a token for **Karthik's own account by the OAuth device flow** of the "News signing setup" GitHub App (K7): it prints a code, and Karthik enters it at `github.com/login/device` **on his phone** (the laptop browser trusts `CurrentUser\Root` and the HKCU proxy, both Medium-writable). The token is held in memory only, in `Zeroizing` buffers that are zeroed on drop (best-effort: copies inside the HTTP stack, such as response buffers and the `Authorization` header value, are not zeroed; the process is elevated, so other processes cannot read them), is never written to disk, the environment or a log, and expires within 8 hours (GitHub App user tokens). The app has **Environments write, Actions read and Metadata read only** (Contents read too if S6 finds the CODEOWNERS read needs it), never Administration: a user token is limited to what both the app and the user may do, and Administration write on an admin's token would be admin. The device flow is a public client (anyone with the Client ID can start one), so **Karthik approves a device code only for a `trust-board` run he started himself**, and K9 ends by uninstalling the app (reinstalled for `-Rotate`);
2. **checks the app:** `GET /user/installations` must show exactly this app, installed with `repository_selection: selected` on `news` only, with exactly the permissions above; else it stops;
3. **checks that the identity split is in force** (amended 1 Dec 2026 by the reviews of #145 and #150), else it stops and names the missing step:
   - **K4** (amended 2 Dec 2026, one GitHub login): `GET /environments/board-release` exists with Karthik as its only required reviewer, admins unable to bypass (`can_admins_bypass: false` stated) and deployment branches `main` only. It no longer checks a `main` ruleset, CODEOWNERS or prevent self-review, and no longer asks Karthik to confirm a bypass list: with one login there is no code-owner ruleset (an author cannot approve their own PR), and Karthik must be able to approve a release his own login merged;
   - **K5 is dropped** (2 Dec 2026): `trust-board` no longer looks for GitHub credentials on the laptop, because Karthik's own admin login is meant to be there;
4. generates the key pair and self-signed certificate in memory with Windows CNG; the private key never touches the disk;
5. calls the GitHub REST API **itself, through the §9.5 client** (host allow-list `github.com` and `api.github.com`, `.no_proxy()`, bundled `webpki-roots`, same-host redirects only); it does not create or change the environment (K4's script does, with Karthik's own login): it fetches the environment's public key, encrypts the PFX (base64) and its random password with the environment's public key (a libsodium sealed box, RustCrypto `crypto_box`) and sets them as `BOARD_SIGNING_PFX` and `BOARD_SIGNING_PFX_PASSWORD`, and sets the pin as the environment variable `BOARD_SIGNER_SHA256`;
6. imports the public certificate into `LocalMachine\TrustedPeople`;
7. writes the pin `%ProgramFiles%\News\board-trust.json` (`{"family": "News.Board_zm4e8vt6d8a7c", "signers_sha256": ["<hex>"]}`, at most two entries) through `write_admin_private`;
8. drops its buffers and every token (zeroed on drop, best-effort as in step 1), and prints the certificate's SHA-256 and SHA-1 thumbprints and its PEM.

**The order is generate, upload, import, pin:** the upload comes before the import and the pin, so a failed upload leaves no pin for a key nobody holds. **Status (1 Dec 2026): all eight steps are built** (#156 the key, import and pin; `phase-board/service/trust-board-upload` the device flow, the checks of steps 2 and 3, and the upload, in `cli/crates/news-service/src/trust/github.rs`). Decisions made in building it, which Karthik can overrule: the device-flow token must belong to `Karthik-beta`; the app's installation must be on his account and carry the given `client_id` (a missing one refuses); CODEOWNERS must name `@Karthik-beta` **alone** for each listed path, the last line covering a path decides it, and any later line that could match part of it (a wildcard or a bare name) must also name him alone; `board-release` must have him as its **only** required reviewer, `can_admins_bypass: false` stated, and custom deployment branch policies that are exactly one branch policy, `main`; a GitHub answer other than success, 404 or (for a K5 credential's `/user`) 401 stops the run; the ruleset bypass list is confirmed by hand (step 3); a failure after GitHub may have changed says exactly what GitHub and the laptop now hold and how to recover (run again, with `--rotate` when a pin exists, or delete the two environment secrets; after a failed pin write, also remove the certificate from `LocalMachine\TrustedPeople` by the printed thumbprint). Tested against a mock GitHub for every refusal, with a sealed-box test against `crypto_box`'s libsodium vector; never run for real by an agent. **Amended 2 Dec 2026:** the CODEOWNERS, ruleset, self-review and bypass-confirmation checks and the K5 credential sweep are removed (see "The identity split"); the rest of this list stands.

It reads no `.cer` or any other file from a user-writable path. An agent exports the public certificate from `Cert:\LocalMachine\TrustedPeople` by thumbprint and commits it to `board/signing/` for reference. Losing the key costs one `--rotate` run; the subject stays, so the package family stays. Because the certificate sits in `LocalMachine\TrustedPeople`, Windows trusts anything signed with the Board key machine-wide, not only this package (#172's probe); a leaked key is therefore rotated at once and the old certificate removed from TrustedPeople.

**CI signs in three jobs** (`.github/workflows/board-release.yml`, §11.3): `build` has no secrets and no cache and attests the unsigned package; `sign` checks out no code, uses no cache, verifies that attestation with `gh attestation verify`, then signs; `publish` holds no signing secret, smoke-tests the signed package and publishes. So a valid signature implies the provenance was verified at signing time.

**The identity split (K3, K4, K5).** **Amended 2 Dec 2026, by Karthik's decision: there is no separate agents' account.** Agents keep using his own login, a repository admin. K3 and K5 are dropped, `scripts/agent-identity.ps1` is deleted, the `main: code owners` ruleset is deleted (GitHub never lets an author approve their own PR, so it blocked every code-owned PR), and `board-release` allows self-review, so Karthik can approve a release that his login merged. Kept: Karthik as the only required reviewer of `board-release`, admins unable to bypass, deployment from `main` only. **What is lost:** an agent holding his admin login can change the environment's settings and secrets, or approve a release itself, so the release approval now catches accidents, not a compromised agent. Karthik can overrule this by reinstating K3 and K5 (an agents' account with Write, his login removed from the laptop, the ruleset back, self-review prevented). The original plan, kept for that case:

Today every agent acts through Karthik's own GitHub login, which is a repository admin. Branch rules, code owners and environment reviewers cannot stop an admin. So:
- a separate free GitHub account for the agents, with the **Write** role (not Maintain, not Admin); every agent session, local or cloud, uses it;
- Karthik's admin login removed from `gh` and Git Credential Manager on the laptop;
- `.github/CODEOWNERS` names Karthik for all of `.github/**`, `board/signing/**`, `board/packaging/**`, `cli/crates/news-win/**`, `cli/crates/news-hotline/**`, `scripts/update-bureau.ps1`, the service's trust, vault and install code (`cli/crates/news-service/src/trust.rs`, `trust/`, `vault.rs`, `install.rs`) and the §9.5 client (`cli/crates/news-wire/src/runner.rs`); the `main` ruleset requires code-owner review. `board/**`, `contracts/hotline/**` and `design/tokens/**` are **not** code-owned for now, so Board PRs merge without Karthik;
- `board-release` requires Karthik's approval with self-review prevented, so each Board release waits for one tap from him (phone-friendly). Because the Board's own source is not code-owned, this tap is the only human look before a merged Board change is signed, and **it stays until `board/**`, `contracts/hotline/**` and `design/tokens/**` are added to `CODEOWNERS`** (open question 2).

**Until Karthik has done K3, K4 and K5, any agent can exfiltrate the Board signing key:** with his admin login it can change the release workflow or the environment's rules, merge, and have the `sign` job send the secret anywhere. With the key, an attacker can build a package of the `News.Board` family that this laptop installs as a Board update with no prompt (App Installer or `Add-AppxPackage`, both unelevated), and that the service then admits for every high-tier action: start any preset (spending the AI allowance), approve gates (publishing pages to the public site), cancel runs, change Standing and Rota, and overwrite stored credentials. It gives no elevation and cannot read the vault, the install folder or a credential's value. What is enforced: `trust-board` (the only route that creates `BOARD_SIGNING_PFX`) refuses unless K4's rules and environment are in force and no GitHub credential it can find on this laptop belongs to a repository admin (step 3). What is not: it cannot see the GitHub connector Claude sessions use or the identity of cloud sessions. K5 switches those to the agents' account by hand, and that part rests on Karthik doing it. Its laptop checks also guard against steps done out of order, not against a Medium process hiding a credential. (2 Dec 2026: with one login this exposure stays open by Karthik's choice; `trust-board` now checks only the app and `board-release`.)

**Rejected routes and their cost:** an OV certificate is about USD 130–400 a year and needs an HSM or USB token, and a USB token cannot sign on hosted runners; Azure Artifact Signing is USD 9.99 a month on a paid subscription and is not available to individuals in India. Karthik ruled out paid signing; on one machine it would add no protection.

### 6. The trust model (security-critical)

**Unchanged:** the pipe (`\\.\pipe\news-hotline`, DACL `D:P(A;;GA;;;<Karthik SID>)`, `FILE_FLAG_FIRST_PIPE_INSTANCE`, `PIPE_REJECT_REMOTE_CLIENTS`); disconnect without reply for another SID or integrity below Medium; R tier for any same-user Medium client; H tier never from a process in the root marker job; every `claude -p` at Low integrity inside the job; approvals bound to `subject_sha`; the G-tier rule; refused H commands recorded at most 10 a minute per pid.

#### 6.1 Who can do what

| A Medium process running as Karthik… | egui Board today | WinUI Board (this ADR) |
|---|---|---|
| Opens the Hotline and sends R commands | yes | yes (unchanged) |
| Sends an H command from its own image (a script, the CLI) | refused | refused (`not_board`) |
| Runs another exe with Board's package identity (`Invoke-CommandInDesktopPackage`) | n/a | refused: wrong image, no pinned signature |
| Registers a look-alike package (Developer Mode, loose files, same name and publisher) | n/a | refused: its files are outside `WindowsApps` (`not_installed_package`). Developer Mode goes off anyway (K1) |
| Installs a package signed by another key | n/a | cannot: sideloading needs that certificate in a LocalMachine store (admin) |
| Adds a certificate to `CurrentUser\Root` | possible | no effect: the service pins the leaf (`unpinned_signer`) |
| Replaces Board's files | no (admin-only folder) | no (`WindowsApps` is TrustedInstaller-owned) |
| Changes the pin, the installed `news.exe`, the vault or `database.env` | no | no (admin-only; UAC on "Always notify", K2) |
| Starts the real Board and injects code, debugs it or drives it with UI Automation | **yes** (accepted risk) | **yes** (same accepted risk) |
| Loads code into Board through the .NET runtime (`DOTNET_STARTUP_HOOKS`, profiler variables) | n/a | no under Native AOT; `StartupHookSupport=false` in every configuration; under the S1 fallback a profiler adds nothing beyond injection |
| Sends a deep link, toast or jump-list activation | navigation | navigation only (§4) |
| Reads service-read secrets (write-API key, source keys) | **yes** (Credential Manager) | **no** (admin-only vault, §9) |
| Points a key-carrying request at its own host (environment, Standing, proxy variables, a user root) | yes (`NEWS_API_ORIGIN` from the environment, until #142) | no (§9.5) |
| Writes approvals straight into PostgreSQL with `DATABASE_URL` from `.env` | yes | yes (unchanged; ADR 0008's accepted risk) |

**The WinUI Board is no weaker than the egui Board on any row, and stronger on three:** secrets, key-carrying origins, and the elevated binary shedding its GUI stack after removal. A Low-integrity process cannot open the pipe, send input to Board (UIPI) or inject into it, as today.

The remaining hole is shared Medium code acting as Karthik. Closing it needs, in order, separate PostgreSQL roles (only the service writes `runs`, `gates`, `approvals`, `publish_outbox`), then a presence check the service can verify (a Windows Hello-backed key signing `cmd + args + nonce`). A presence check alone is theatre while the database path stays open, so neither is built now.

#### 6.2 The service's H-tier rule

At connect the service reads from the client's token (opened once with `TOKEN_QUERY`, as ADR 0008's "peer facts from the token at connect" asks): user SID, integrity level, package family name (`GetPackageFamilyNameFromToken`) and package full name (`GetPackageFullNameFromToken`). It holds the process handle for the connection, so the pid cannot be reused under it.

`admit` for `Tier::H`:
1. same user SID; **integrity exactly Medium** (`S-1-16-8192`: below is refused at connect, above is an elevated client and is refused); not in the marker job; in this order, unchanged apart from the integrity ceiling;
2. then **either** the legacy rule (image is the installed `%ProgramFiles%\News\news.exe` and argv[1] is `board`), which existed only until removal and was deleted on 2 Dec 2026 (§12, note);
3. **or** the package rule, every part in this order, each a distinct refusal:
   1. the token's package family equals the pinned family in `board-trust.json`, else `not_board`; a missing or unreadable pin file refuses with `board_not_trusted` and Board shows the one command that fixes it;
   2. the image's final path equals `<FOLDERID_ProgramFiles>\WindowsApps\<package full name from the token>\NewsBoard.exe`, compared case-insensitively. The path is taken from `QueryFullProcessImageNameW`, the file is opened with `FILE_FLAG_OPEN_REPARSE_POINT` (a reparse point anywhere refuses) and share-read, deny-write, and normalised with `GetFinalPathNameByHandleW`; else `not_installed_package`. The known-folder path comes from `SHGetKnownFolderPath`, never the environment. This defeats Developer Mode look-alikes and `Invoke-CommandInDesktopPackage`; if Karthik ever moves app storage to another drive it fails closed and Board says why;
   3. `WinVerifyTrust` (`WINTRUST_ACTION_GENERIC_VERIFY_V2`, `WTD_STATEACTION_VERIFY`, revocation off, the file passed **by the handle opened in step ii**) returns **`ERROR_SUCCESS` or `CERT_E_UNTRUSTEDROOT`, nothing else** (any digest, signature, format or other chain result refuses: `bad_signature`); the file carries **exactly one signature** (`WINTRUST_SIGNATURE_SETTINGS` with `WSS_GET_SECONDARY_SIG_COUNT` reports none); the **leaf certificate is taken from the provider data of that same call** (`WTHelperProvDataFromStateData`, `WTHelperGetProvSignerFromChain`, then `WTD_STATEACTION_CLOSE`), and the SHA-256 of its DER is in the pinned set, else `unpinned_signer`.
4. **Verdict cache.** Files under `WindowsApps` cannot change without administrator rights, and the path includes the version, so a passed step iii is cached for the service's lifetime, keyed by the image's (volume serial, 128-bit file id) and final path. Steps i and ii run once per connection (a pipe connection's client process cannot change), and the pin is re-read at every connect; step iii runs once per installed version.

A required test, not an assumption (S3): a copy of a pinned-signed `NewsBoard.exe` with one byte changed in its code section must return `TRUST_E_BAD_DIGEST`, not `CERT_E_UNTRUSTEDROOT`. **Proven by the CI MSIX probe (#172, see "Still to verify"), so the fallback below is not taken.** If Windows reports the chain before the digest, the fallback is to import the certificate into `LocalMachine\Root` too (it cannot issue certificates: CA=false) and accept only `ERROR_SUCCESS`; that widens machine trust, so it needs Karthik's agreement and is recorded here if taken.

**Rust interface.**

```rust
// news-hotline
pub enum Client { PackagedBoard { full_name: String }, Other(Refusal) }
pub struct Peer { pub pid: u32, pub same_user: bool, pub integrity: Integrity,
                  pub in_marker_job: bool, pub client: Client, pub image: Option<String> }
pub enum Refusal { WrongUser, LowIntegrity, Elevated, InAiJob, NotOurImage, NotBoard,
                   NotInstalledPackage, BadSignature, UnpinnedSigner, BoardNotTrusted }
pub fn admit(tier: Tier, p: &Peer) -> Result<(), Refusal>
// news-service::trust (not news-win: news-win stays the Win32-only crate with no dependency on
// news-hotline, and the policy is pure Rust behind a `Platform` trait, so Linux tests every refusal)
pub struct BoardTrust { pub family: String, pub signers_sha256: Vec<[u8; 32]> }
pub fn board_trust(dir: &Path) -> Option<BoardTrust>
impl<P: Platform> Classifier<P> {
    pub fn classify(&self, facts: &PeerFacts, trust: Option<&BoardTrust>) -> Client
}
```

`PeerFacts` (in `news-win`) gains `package_family` and `package_full_name`; the image's file id comes from `open_image`. `admit` stays a pure function with a table test over every combination; refusal strings in `details.refusal` and `hotline_refusals` are the snake-case names above. The Windows CI job installs a test MSIX signed with a throwaway certificate and runs a probe client from it: packaged and pinned → `ok`; loose-registered look-alike → `not_installed_package`; `Invoke-CommandInDesktopPackage` with another exe → `not_installed_package`; another key → `unpinned_signer`; tampered → `bad_signature`; two signatures → `bad_signature`; elevated → `elevated`; inside a test marker job → `in_ai_job`; no pin → `board_not_trusted`.

#### 6.3 Board's check of the service

`NewsBoard.Platform` sends nothing until all of these hold, on every new connection:
1. `GetNamedPipeServerProcessId` gives the pid; Board opens it with `PROCESS_QUERY_LIMITED_INFORMATION` and **holds the handle** for the connection;
2. the server image's final path is `<FOLDERID_ProgramFiles>\News\news.exe` (from `SHGetKnownFolderPath`, never the environment; case-insensitive);
3. `ProcessIdToSessionId(pid) == 0`: a squatter in Karthik's session, even the real `news.exe` run as `service run --console`, fails here;
4. the pid equals `QueryServiceStatusEx("NewsBureau").dwProcessId`, checked after the handle is held.

Board opens the pipe with `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION` (identification level only) and does not use `PipeOptions.CurrentUserOnly` (the pipe's owner is the elevated token's default owner, Administrators, so that option would refuse the real service; S3 confirms). **Every request that carries a secret (`credential.set`) opens a fresh connection, re-runs these checks, sends one request and closes.** A failed check shows the offline banner with the reason.

#### 6.4 Approvals bind to what was shown

- One immutable `GateSnapshot` per displayed gate holds the reply's raw bytes. The view renders from it and the hash is computed from it (§8). The renderer shows every key and value (known shapes as rows and tables, anything else as raw JSON), so nothing hashed is hidden from Karthik. A refresh replaces the snapshot.
- **H-tier controls** (Approve, Request changes, Reject, Start, Cancel, Pause, Save settings, Set, Delete and Test credential) are **never the default button, never take initial focus, and are not triggered by Enter from another control.** Each is **disabled for at least 1 second after any window activation, any navigation and any change of the snapshot behind it**, so a click or key aimed at one subject cannot land on another. Approve-and-next obeys the same guard on the next gate.
- The rendered page beside an approval: WebView2 is not used. A Frontpage gate shows the home page's four screenshots (light and dark, phone and desktop), which Board takes itself (ADR 0005; amended 7 Dec 2026, #201) with a headless Microsoft Edge that it starts for the purpose (`NewsBoard.Platform.EdgeCapture`) and drives over Edge's DevTools WebSocket on 127.0.0.1. Edge is part of Windows 11, so Board ships and loads no browser, runtime or user-data folder, nothing from the page runs in Board's process (which holds the Hotline pipe) and nothing about it changes under Native AOT or MSIX; it needs only `runFullTrust`, which Board already has. Board opens only an `http` page on this computer (loopback), never what the service names beyond that. Edge runs in a Windows job object with kill-on-close, so it dies with Board, and the capture is cancelled when the window closes; its temp profile folder is deleted afterwards. The gate's preview carries the draft's `sha256`; Board shows the screenshots only when the page's `X-News-Preview`, read from the very load that is photographed, equals it. A different or missing header, no Edge or a failure to load shows no screenshots, a plain message and a disabled Approve (Request changes and Reject stay). The hash binds summary plus preview JSON (ADR 0008 §6.3), `sha256` included, and the screen says so. Other gates show the data Board already has.

#### 6.5 Board process hardening

- Native AOT (S1); `StartupHookSupport=false` in every configuration; `x:Bind` only.
- **Release builds compile the Hotline pipe name as a constant.** A fake pipe exists only in the `Fixture` build configuration (never published, never signed), which accepts `--pipe` names starting `news-hotline-test-` only, shows a permanent "Fixture data: not connected to the Bureau" bar, disables credential entry, and skips §6.3.
- `--self-test` (any configuration) renders the first screen from built-in fixture data, opens **no** pipe, measures start-up and exits.
- Rejected: the `MicrosoftSignedOnly` image-load mitigation (blocks the GPU driver's user-mode DLLs); hardening Board's own process DACL (whoever starts Board already holds a full handle).

#### 6.6 Machine settings the model relies on (K1, K2)

- **Developer Mode off.** It lets any Medium process register look-alike packages and create symbolic links (#125). The package rule refuses look-alikes anyway; turning it off removes the planting surface. Nothing in News needs it.
- **UAC on "Always notify"** (or Windows' Administrator protection where this build offers it). At the default level, auto-elevating Windows binaries give Medium processes known silent UAC bypasses, which would defeat every admin-only boundary this record relies on (the pin, the vault, the install folder, `database.env`).
- `service.ping` reports both settings (read from the registry by the service) and Board's Today view warns while either is wrong.

### 7. The Hotline: frozen v1, additions, versioning, the fake Bureau

#### 7.1 Frozen

The contract is `contracts/hotline/` and `contracts/cli/envelope.schema.json` as merged with the contract-freeze PR (JSON Schema 2020-12), protocol `v: 1`, frames as in ADR 0008 §8.1 and §8.3. From then on changes are additive only within `v: 1` (a new command, a new optional field, a new event topic); a breaking change is a new `v`. A contract change regenerates C#, updates the fixtures and passes the drift checks in the same PR.

#### 7.2 Additions (additive within v1)

| Command or topic | Tier | What |
|---|---|---|
| `service.ping` gains `commands` (names), `gate_hash_version: 1`, `developer_mode`, `uac_level` | R | Per-feature gating (§7.3); machine-setting warnings (§6.6) |
| `credential.list` | R | Metadata for every credential (§9). Never a value, nor its length |
| `credential.set` | H | `{name, value, expires_on?}` → `{name, set: true, changed_at}` |
| `credential.delete` | H | `{name}` → `{name}` |
| `credential.test` | H | `{name}` → `{name, result, http_status?, code, text, took_ms}` |
| event `credential` | — | `{name, set, changed_at}` |

Phase 1 adds more (Today aggregates, run timeline and logs, usage history, search, source health), each with its contract and fixtures first.

#### 7.3 Versioning

ADR 0008 §8.3's "one binary; a build mismatch means restart Board" is replaced. Board requires `v == 1` and `gate_hash_version == 1` for any H-tier command. Each feature checks that its commands appear in `service.ping.commands`; a missing one disables only that feature with "Update the service to use this". A service update no longer requires restarting Board.

#### 7.4 The fake Bureau

*Amended 1 Dec 2026 (review of #162) to match what was built: a crate of its own, the contract fixtures, a fixed event gap and four scenarios. The follow-ups are listed at the end of this section.*

- **`news-fake-bureau`**, a Rust binary in its own crate, `cli/crates/news-fake-bureau`, not a feature of `news-hotline`. Nothing in `news.exe` depends on it: a Rust job step fails if `cargo tree -p news -i news-fake-bureau` finds a path. No release workflow builds it. It runs **the real `news_hotline::serve_conn`** with a `FixtureService`, so Board meets the real framing, argument validation and error envelopes. Replies come from `contracts/hotline/fixtures/` (the frozen contract, embedded at build time and checked by `news-hotline`'s drift tests); there is no second tree under `board/`. Events come from `contracts/hotline/fixtures/events.json`, replayed on each `subscribe` at a fixed 200 ms gap (the file has no timings). H-tier commands have no side effects: each returns its fixture reply. Their args must be a fixture's exactly. A request that differs only in `subject_sha` or `form_sha` gets the command's `gated` fixture (`subject_changed`, `form_changed`), as the real service answers. Any other mismatch is `usage` (`details.fake_bureau`). So every approval path, a wrong hash included, runs end to end in CI.
- Every client is admitted as Board. It listens only on `\\.\pipe\news-hotline-test-<id>` (`--pipe`, ASCII letters, digits and `-`, Board's `Fixture` rule; default `<id>` is its process id). `--exit-with-stdin` stops it when its stdin closes, so a test harness that dies cannot leak it.
- **Scenarios** as built: `needs-you` (default: a stalled Edition, a Frontpage gate with a preview, two queued runs, the events replayed), `quiet` (idle and empty; the draft's `today`), `failures` (each command's handler error fixture; the draft's `errors` without the refusals), `service-down` (`waiting_for_database`; everything but `service.ping` is the real loop's `upstream_unavailable`).
- **Follow-ups**, in this order: `thousands` (a seeded generator: 5,000 runs, 50,000 jobs, a long log paged under the 1 MiB frame limit, a large preview; needed before the `Board screens (Windows)` performance budget); `starting` (needs a `service.ping` `starting` fixture first); `lagged` (more than `LAG` events at once); `credentials` (set, unset, failing, expiring); `offline` (Board side: no fake started); and a non-Board admit option (`--peer not-board`) so the `not_from_board` refusal fixtures are served.
- **Drift fails CI:** a Rust test in the Rust job validates every fixture reply and event against the contracts (`news_hotline::contracts().check_output` and `check_event`); the C# tests parse every fixture into the generated types; Board builds from the same files.
- **Recording:** fixtures are recorded from the real handlers by a PostgreSQL integration test (`NEWS_UPDATE_GOLDEN=1`), re-run whenever a contract changes; synthetic large scenarios come from a seeded generator. Only the final end-to-end check uses the real service.

### 8. Contract types and the approval hash

- **Types.** `board/tools/ContractGen`, a small in-repo C# console tool, reads `contracts/hotline/` and `contracts/cli/envelope.schema.json` and writes `NewsBoard.Contracts`: one `record` per `$defs/input` and `$defs/output`, enums for string enums, a `CommandTable` with each command's tier and its `x-` annotations (`x-hotline-from`, `x-news-secret`), a System.Text.Json source-generated `JsonSerializerContext` (AOT, fast start), and `ContractsSha256`. CI runs it and fails on any diff. Rejected: NJsonSchema (reflection-heavy output), Corvus.Text.Json (too new at the two-week line, unaware of our `x-` annotations), quicktype (a Node dependency).
- **Hashed objects are never typed.** A gate's `summary` and `preview`, and a form, stay as the received raw UTF-8.
- **The definition** (`news_core::tier::gate_sha`, `form_sha`): `gate_sha` is SHA-256 of `serde_json::to_vec` of `{"preview":<preview or null>,"summary":<summary>}` built without `preserve_order`; a `null` preview equals an absent one; `form_sha` is SHA-256 of the form. Lower-case hex. The canonical bytes are:
  - object keys sorted by **UTF-8 byte order** of the unescaped key (Rust `String` order), not .NET's UTF-16 ordinal (they differ for characters above U+FFFF against U+E000–U+FFFF);
  - no whitespace;
  - strings escaped exactly as serde_json does: `\"`, `\\`, `\b \f \n \r \t`, other code points below U+0020 as `\u00xx` in lower-case hex, nothing else escaped (not `/`, not U+007F, not U+2028, not non-ASCII, which stays raw UTF-8);
  - numbers as serde_json 1.0.154 writes them (`contracts/cli/golden/README.md` rule 6): a written integer in the `i64`..`u64` range as plain digits; every other number as a double in the shortest round-trip digits, positional with a fractional part when the decimal point position is in (-5, 16], else scientific with the exponent's sign always written (`0.1`, `100.0`, `1e+21`, `5e-324`, `-0.0`).
- **The C# implementation (`NewsBoard.Core.CanonicalJson`, called by `GateHash`) parses and re-serialises** (amended 1 Dec 2026 by the review of #158; this bullet first said it copied raw tokens and never re-serialised). It follows `contracts/cli/golden/README.md` ("Never hash the received text"): it parses the received summary and preview into a tree, **decodes** every string and key (all escapes, including `A`, `\/` and surrogate pairs) and every number (`1E2`, `1e+2` and `100.0` are the same double), then writes the tree by the rules above: keys in UTF-8 byte order, no whitespace, serde_json's escapes, integers kept as integers, and doubles through its own printer in serde_json's layout (never .NET's `"R"` layout or `Utf8JsonWriter`, which give `1E+21` and `é`). Copying raw tokens cannot pass the golden cases, which need escapes and number spellings decoded. **A subject with a duplicate key, a lone surrogate (raw or escaped), invalid UTF-8 or a number out of range (one that overflows a double, such as `1e400`) is refused, never hashed:** the gate shows "cannot be approved: the service sent a malformed subject". A non-canonical escape is not refused: it is decoded like any other.
- **Golden tests, byte for byte.** `contracts/cli/golden/subject-sha.v1.json` (#143, rebuilt from the real `gate_sha`, `subject_sha`, `form_sha` and `shown_summary` by a Rust test; `NEWS_UPDATE_GOLDEN=1` rewrites it) gains: every fixture gate in `board/fixtures`; keys `é`, `z`, U+E000, U+1F600 (the UTF-16 trap); every control character, quotes, backslashes, `/`, U+007F, U+2028; floats `0.1`, `1.0`, `1e21`, `1.5e-7`, `5e-324`, `-0.0`; `u64::MAX`, `i64::MIN`; nested arrays and empty containers; `preview` null and absent; and 1,000 seeded random values (fixed, committed seed). A separate C#-only list of malformed frames (duplicate keys, lone surrogates, invalid UTF-8, numbers out of range) must each be refused. `NewsBoard.Core.Tests` checks the canonical bytes and the hash of every case. Both tests run in both languages' CI areas, so a change to either side fails until both agree. Changing the definition needs a new `gate_hash_version`.

### 9. Credentials

**Rule.** Karthik types every value, once, into Board. A value is never shown (nor its length), copied out, echoed, logged, stored in PostgreSQL or Standing, put in a crash report or a screenshot. Rotation is a new set; deletion asks for confirmation naming what stops working. Agents build the feature and use sentinel values only.

#### 9.1 Inventory and storage

| Credential | Read by | Stored in | Set by | Test (harmless real call) |
|---|---|---|---|---|
| `write-api-key` | the service: Press publish, `home.rollback`, Errata's pull | **vault** | Board, `credential.set` | the authenticated read-only report listing Errata pulls |
| `fred-api-key`, `bls-api-key`, `bea-api-key`, `openalex-api-key` (every registry source with `auth_env`) | the service's Runner | **vault** | Board, `credential.set` | the connector's cheapest documented read (FRED one series' metadata; one BLS series for one year; BEA `GETDATASETLIST`; OpenAlex `/works?per-page=1`) |
| Database settings and `NEWS_API_ORIGIN` (`database.env`) | the service | `%ProgramFiles%\News\database.env`, admin-only (#126, #142) | `news service install`, elevated, from `.env` | the service's own state (`up` or `waiting_for_database`) |
| Service log-on password | the SCM | the SCM's LSA secret | `news service install` | service state and last log-on error |
| SEC and Crossref contact e-mail (`wire.contact_email`) | the Runner | Standing; **not a secret** (it is sent in every SEC User-Agent), so Settings shows it | Board, `standing.set` | SEC `company_tickers.json` with that User-Agent |
| Board signing key | the `sign` job | GitHub environment `board-release` | `news service trust-board` (K9) | none; Board warns 90 days before its own package certificate expires |
| Cloud deploy keys, Worker secrets, DynamoDB keys | CI, Cloudflare | GitHub `production` environment, Worker secrets | not managed; shown as "held by GitHub / Cloudflare" | none from Board |
| Local `.env` bootstrap (`NEWS_PG_PASSWORD`, `NEWS_CH_PASSWORD`, DynamoDB Local keys) | dev tooling | `.env`, never committed | not managed (a note says so) | `bun run doctor` |
| Claude login (`.credentials.json`) | Ghost | Claude Code's own | not managed | the service reports the last call's login state |

**Removed: the three credentials with no reader** (`cloudflare-analytics-token`, `aws-access-key-id` with `aws-secret-access-key`, `github-token`). They are in `news_core::secrets::SECRETS` and stored by today's Board, but nothing reads them (the "cloud views", "development views" and Ticker's analytics pull were never built). Keeping them is exposure without use: any Medium process can read them from Credential Manager. They leave the registry; the service's one-time migration (§9.2) deletes their Credential Manager entries and logs their names, and "What's new" tells Karthik to revoke them at Cloudflare, AWS and GitHub (K12). A future reader adds its credential back to the registry as a vault entry. With them gone, **Board itself stores no credential** and does not use Credential Manager.

#### 9.2 The vault

- `%ProgramFiles%\News\vault\<name>.bin`. Folder and files admin-only (`make_admin_only`; files written with `write_admin_private`, created fresh), so Karthik's Medium processes cannot read them.
- Content: `CryptProtectData`, user scope (the service runs as Karthik; S4 confirms the profile is loaded under the SCM; fallback machine scope), entropy `news-vault/<name>`, `CRYPTPROTECT_UI_FORBIDDEN`. The ACL is the boundary; DPAPI protects the files at rest. An administrator *reset* (not change) of Karthik's password makes them unreadable; Board then shows "set but unreadable: enter again".
- **File names come only from a contract enum (M4).** `credential.set`, `credential.delete` and `credential.test` take `name` from an enum in the contract; a Rust test fails unless that enum equals the registry's vault entries. The handler checks the name against `SECRETS` (kind vault) again before building any path, and the path is the vault folder plus the registry's own name plus `.bin`. No path, file name or fragment is ever taken from Hotline input.
- **Reader:** `news_core::secrets::read(name) -> Option<Zeroizing<String>>`, installed at start: the installed service reads the vault only (no Credential Manager, no environment); the terminal CLI reads environment variables, as today, for dev runs and tests. `write_api_key()` keeps its guard and counter. This supersedes #142's interim "Credential Manager first, then the environment" for the service.
- **Metadata** (no values) in PostgreSQL `credential_status`: name, `changed_at`, `last_used_at`, `last_ok_at`, `last_error_code`, `expires_on` (Karthik enters it). Written by `credential.set`, `credential.test` and the code that uses a credential (auth failures by class). Today and the Credentials screen warn on missing, failing and expiring (under 30 days) credentials, and a credential warning links straight to its row.
  *Note, 1 Dec 2026 (#170):* `credential.list` already returns `last_used_at`, `last_ok_at` and `last_error_code`, but for now they are kept in the service's memory (`news_core::secrets::note_use`, marked `shortcut:`), recorded when Wire's Runner or Press sends a key (2xx or 304 accepted; 401 or 403 refused). They reset when the service restarts. PostgreSQL `credential_status` above is still the target.
- **One-time migration** at the new service's first start: each service-read `news/<name>` entry in Credential Manager (`write-api-key` and #142's four source keys) is imported, read back from the vault, then deleted from Credential Manager; one log line per name, never a value. Nothing is re-entered.

#### 9.3 Crossing the Hotline

- The value travels **once**, Board to service, in one `credential.set` frame on a fresh connection that has passed every check of §6.3. It is never in a reply, an event, a log line, a refusal row, Standing, PostgreSQL, a crash report or a screenshot.
- Crossing is accepted (both drafts and the security review agree): the pipe is DACL'd to Karthik's SID, local only, and the server is verified as the session-0 SCM service. A process able to read the frame could equally read the keystrokes, and crossing removes the existing ability to read the value back from Credential Manager.
- Contract: `value` is a string of 1–4,096 characters, UTF-8 with no control characters, `writeOnly: true`, `"x-news-secret": true`. `credential.test` at most once per credential per 30 seconds.
- **Service-side rules for any command whose contract has `x-news-secret`:** the frame layer never logs its `args`; a schema error returns the field path and keyword only, never the instance (today `check_args` puts the first schema error in `details`, which can include the value); `hotline_refusals` stores the command and refusal, never args; bus events carry no value; the frame buffer is `Zeroizing<Vec<u8>>` and the handler deserialises straight into a struct whose `value` is `Zeroizing<String>`, wiped after the vault write.
- A `credential.test` reply carries the call's status and a code-rendered reason, never the URL with its query or the response body.

#### 9.4 Zeroing, stated honestly

Rust: the frame buffer and the value are zeroed on drop; serde may make a transient copy while unescaping an escaped string, which is not guaranteed zeroed. C#: WinUI's `PasswordBox` exposes the value only as an immutable `string`, which .NET cannot zero. Board reads `Password` exactly once, clears the box at once, encodes into a pinned pooled buffer, builds the frame in it, wipes it with `CryptographicOperations.ZeroMemory` after the write, never binds the value to a view-model property, never logs it, and takes no memory dumps. Copies left in managed memory until the GC reuses them are an accepted platform limit.

*Amended 1 Dec 2026 (#163, security review m2 and m3), to record what was built.* Board does not build the frame in one pinned buffer. The value passes through several ordinary, unpinned buffers, and each one is zeroed with `CryptographicOperations.ZeroMemory` (or `ArrayBufferWriter.Clear`) once it is no longer needed: the view model's args buffer (after the reply), the request body `HotlineFrame.Request` builds (its working buffer at once, the body after the write, or in a `finally` if the connect fails), and the length-prefixed frame (after the write). Each buffer is sized so it never grows. Two copies are not zeroed: the `PasswordBox` string, which .NET cannot zero, and, for a value with more than 128 characters of escapes (`"`, `\` or a character outside the BMP; real API keys have none), the `char` array `Utf8JsonWriter` rents from `ArrayPool<char>.Shared` and returns without clearing. A compacting GC may also leave stale copies of the unpinned buffers. This residue is accepted: another Medium process can already read Board's memory (§6.1), so zeroing narrows exposure to dumps, the pagefile and hibernation files, not to live processes.

#### 9.5 Key-carrying requests (B1)

- **Origins.** The host a key is sent to comes only from a compiled constant per credential (FRED `api.stlouisfed.org`, BLS `api.bls.gov`, BEA `apps.bea.gov`, OpenAlex `api.openalex.org`) or, for the write-API key, from `NEWS_API_ORIGIN` in the admin-only `database.env` (pinned by #142; HTTPS only). Never from the environment, Standing or PostgreSQL (Medium code can write all three).
- **One client builder** for every HTTP client that carries a key, used by the Runner, Press, Errata, `home.rollback`, `credential.test` and `trust-board`'s GitHub calls (`github.com`, `api.github.com`): a per-credential host allow-list checked on every request and every redirect (only same-host HTTPS redirects are followed); `.no_proxy()`; TLS roots from the bundled `webpki-roots`, never the Windows user store (a Medium process can add to `CurrentUser\Root`, which a platform verifier would trust).
- **Tests with hostile environment values:** with `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `SSL_CERT_FILE`, `SSL_CERT_DIR` and `NEWS_API_ORIGIN` pointing at a local listener, and Standing rows pointing elsewhere, no keyed request reaches the listener and the key is sent only to the allowed host.

#### 9.6 Redaction (M5)

`news_win::redact_urls` today hides URL userinfo and `password=`, `passwd=` and `pwd=` values. It also masks the value of any query parameter whose name, case-insensitive, contains `key`, `token`, `secret`, `sig` or `pass`, or equals `userid` (BEA's key parameter): FRED's `api_key=`, BLS's `registrationkey=`, OpenAlex's `api_key=`. A test runs each source's real parameter name with a sentinel through `redact_urls` and the service log path and finds no sentinel. Board's crash reports use the same rules (ported to C#, with the same test vectors in a shared JSON file).

#### 9.7 Low children and sentinel tests (M11)

- **Laptop sentinel test (S5):** a Low-integrity child started as Ghost starts `claude -p` calls `CredReadW` on a sentinel entry; the result is recorded here. Whatever it is, after the migration no service-read secret remains in Credential Manager.
- A Ghost test asserts that no vault value enters a child's environment, with a sentinel for every vault name (extends #142's `FRED_API_KEY` sentinel).
- A sentinel set through Board against the fake, and through `credential.set` against the real handler in Rust tests, is afterwards absent from every log, reply, event, `hotline_refusals`, a `pg_dump` of the test schema, Board's crash and log folders and its screenshots; present only in the vault blob (decrypted by the test).
- A `security-reviewer` signs off this section and each credentials PR.

### 10. Updates

#### 10.1 Board: App Installer

- Each release is a GitHub release `board-v1.0.<n>.0` with the signed `.msix`, its SHA-256 and the attestation bundle. A fixed release `board-channel` holds `NewsBoard.appinstaller`, replaced on each release (`gh release upload --clobber`).
- `UpdateSettings`: `OnLaunch` (`HoursBetweenUpdateChecks="0"`, `ShowPrompt="false"`, `UpdateBlocksActivation="false"`) plus `AutomaticBackgroundTask`; **`ForceUpdateFromAnyVersion="false"`**, so a downgrade can never be pushed; a bad release is fixed forward.
- Windows installs only a higher version of our family signed by a certificate this machine trusts for sideloading; the service's pin is the second check.
- About shows the version, commit, signer thumbprint, "provenance verified at signing" with the attestation link, and "Check now" (`Package.CheckUpdateAvailabilityAsync`). "What's new" is `whatsnew.json`, generated in the build job from the titles of PRs merged since the previous `board-v*` tag and packed before signing.
- **First install and fallback:** `pwsh scripts/update-bureau.ps1 -Board`. In its unelevated part it downloads the `board-channel` App Installer file, verifies the current release's attestation with `gh attestation verify`, and runs `Add-AppxPackage -AppInstallerFile` (the `ms-appinstaller:` link is disabled by Windows). No developer environment is needed.

#### 10.2 The service: unchanged in this record

Service self-update is **out of this ADR.** `news.exe` keeps reaching the admin-only folder through `scripts/update-bureau.ps1` and Karthik's UAC prompt, then Update in Board (`service.update`). One change: **`news service install` restarts a running service** (stop, then start), so a fresh build never waits behind an old running image.

Recorded as a future option, to be decided in its own ADR with a `security-reviewer` sign-off (it once waited for the identity split, dropped on 2 Dec 2026, so that ADR must weigh the one-login risk): `release-exe.yml` gains a `sign` job in a `service-release` environment (Karthik as required reviewer, the no-checkout pattern of §11.3) using a separate service key pinned in the service only (in no certificate store); Board downloads a signed `service-v<n>` release and sends `service.stage {path}`; the service copies it with `create_fresh` into the admin-only folder and verifies on the copy exactly one Authenticode signature with a pinned service leaf, a `FileVersion` higher than its own and the x64 machine type; it applies at a safe point through the existing `UpdateGate`, keeps `news.exe.old` for `news service rollback`, and never fetches anything from the network or parses Sigstore bundles itself.

#### 10.3 Amendment, 2 Dec 2026: updates from Board's Settings, Updates

*By Karthik's request of 2 Dec 2026.* App Installer's own updates never worked on the laptop (`Add-AppxPackage -AppInstallerFile` times out on his link), and the service update needed a terminal. Board now does both from **Settings, Updates**, with the checks `scripts/update-bureau.ps1` makes and no new ones. The script stays for a first install and as the fallback.

- **bureau-channel.** `release-exe.yml` gains a `publish` job (ubuntu, `contents: write`, no checkout) that replaces the public rolling release `bureau-channel`'s `news.exe`, `news.exe.sha256`, `news.exe.intoto.jsonl` (the attestation bundle) and, last, `bureau.json` (`commit`, `sha256`, `built_at`, `run_id`). The `news-exe` artifact and the attestation stay as they were. The build sets `NEWS_BUILD_COMMIT`, so `service.ping`'s `build` reads `<version>+<commit>` (no contract change).
- **What Settings, Updates shows.** The installed Board (`Package.Current`) and service build (`service.ping`), the newest of each (board-channel's App Installer file, bureau-channel's `bureau.json`), Check for updates, and Update Board and Update the service as H-tier controls (guard, no default, busy through the read after). Board checks once at start, quietly, and the Desk shows one line when something is newer.
- **Update the service.** Board downloads `news.exe` to its own LocalState, refuses it unless its SHA-256 is `bureau.json`'s and `gh attestation verify --bundle` passes with the script's policy (this repository, `release-exe.yml`, `refs/heads/main`, the manifest's commit, no self-hosted runners), then runs the **installed** `%ProgramFiles%\News\news.exe service stage <path>` elevated (one UAC prompt), checks the staged copy's hash is the verified one, and sends `service.update` once. A build the script already staged is not staged again. While the service restarts (exit 75, Windows restarts it in 5 to 60 s) the title bar says "Service restarting" for up to 10 minutes and the section waits for the new build. **The service still never downloads anything.** `gh` comes from PATH; without it Board refuses and says how to install it.
- **Update Board.** The same checks as the script's `-Board`: the service's pins in `board-trust.json`, the newest `board-v*` release equal to board-channel's, the release's SHA-256, `gh attestation verify --bundle` (`board-release.yml`, the tag's commit), and `WinVerifyTrust` valid with a pinned leaf. Then `PackageManager.AddPackageAsync` with `ForceTargetApplicationShutdown`, after `RegisterApplicationRestart` so Windows opens Board again.
- **No `packageManagement` capability.** Microsoft documents it as needed for managing *other* publishers' packages; a full-trust app updating its own family does not declare it. If the laptop shows otherwise (an access-denied refusal from Update Board), add `<rescap:Capability Name="packageManagement" />` to the manifest; that is the only change.
- §10.1's "Check now" and §10.2's "unchanged in this record" are superseded by this section; the future signed-service option in §10.2 stays a future option.

### 11. CI

#### 11.1 The `board` area in `ci.yml`

- `Changed areas` gains a `board` output: true on a push to `main`, or when a changed file matches `^board/`, `^contracts/`, `^cli/crates/news-hotline/`, `^cli/crates/news-core/src/tier\.rs$`, `^design/tokens/` or `^\.github/workflows/(ci|board-release)\.yml$`.
- `rust`, `rust_native` and `web` add `^board/` to their excluded patterns, except `^board/fixtures/hotline/`, which stays in `rust` (the fixture-validation test is Rust). A Board-only PR skips the site, Workers and PostgreSQL jobs; a site PR skips Board's.
- Every Board job has `needs: changes` and a job-level `if: needs.changes.outputs.board == 'true'`. Never workflow-level `paths:`.

#### 11.2 Board jobs per PR

| `name:` (stable) | Runner | Does | Cache |
|---|---|---|---|
| `Board (Linux)` | ubuntu-latest | `dotnet format --verify-no-changes`; `-warnaserror` build of `Board.Linux.slnf`; ContractGen and `NewsTokens.g.xaml` drift; hash goldens; Core tests; locked restore; NuGetAudit; nuget-license | NuGet |
| `Board (Windows)` | windows-latest | Release x64 Native AOT build of the whole solution, `-warnaserror` (trim and AOT warnings IL2xxx and IL3xxx are errors); Windows tests (pipe client against `news-fake-bureau`, server-check P/Invoke, the §6.2 probe-client cases); then **launches the unpackaged AOT Release `NewsBoard.exe --self-test`** (opens no pipe), which must render its first screen and exit 0: the #137 guard | NuGet, rust-cache for the fake |
| `Board screens (Windows)` | windows-latest | `Fixture` configuration against `news-fake-bureau`: every screen at 1100, 1440 and 1920 px, light and dark, in one job (no matrix slots); artifacts kept 7 days; one PR comment with the images (same-repo PRs only); `perf.json` (cold start, screen switch, 5,000-row scroll frame time, idle CPU over 30 s, working set). **CI fails at 2× budget** (start 1 s, switch 100 ms, idle CPU near 0%, 200 MB), a regression guard on shared runners | NuGet, rust-cache |
| `Board` | ubuntu-latest | **The one required check** (added by the CI PR now open). `needs:` all of the above and `changes`, `if: always()`; fails unless `changes` succeeded and each Board job succeeded or was skipped because the area was false | none |

No packaging or signing on PRs. Per Board PR: Changed areas, Secret scan, the `validate.yml` checks, three Board jobs and the `Board` gate, so six or more agent PRs fit in the 20 slots. Suites shard by assembly past about 3 minutes (the gate keeps its name). `concurrency` cancels superseded PR runs (already set).

#### 11.3 `board-release.yml` (new)

Triggered like `release-exe.yml` (CI `workflow_run` on `main`, succeeded and still `main`'s head; or `workflow_dispatch` on `main`). A first step ends the run successfully when nothing under `board/`, `contracts/hotline/` or `design/tokens/` changed since the last `board-v*` tag. **No cache of any kind in any of its jobs:** a cache any `main`-ref job can write would flow into a signed binary (#135).

1. **`build`** (windows-latest; `contents: read`, `id-token: write`, `attestations: write`; no secrets): checkout at the run's commit, locked restore, cold `dotnet publish` of the unsigned `.msix` with `Version=1.0.<run number>.0` and `whatsnew.json`; attest it; upload.
2. **`sign`** (windows-latest; environment `board-release`; `contents: read`, `id-token: write`, `attestations: write`): **checks out no code**. Downloads the unsigned package; `gh attestation verify` (this repository, workflow `board-release.yml`, `refs/heads/main`, the run's commit, GitHub-hosted runner); decodes the PFX into `$RUNNER_TEMP` under a random name; `makeappx unpack`, `signtool sign` `NewsBoard.exe`, `makeappx pack`, `signtool sign` the package (`/fd SHA256 /tr <public RFC 3161 server> /td SHA256`); checks both signatures' leaf SHA-256 equals `BOARD_SIGNER_SHA256`; deletes the PFX in an `if: always()` step; attests the signed package; uploads it. Only the Windows SDK tools and `gh` touch the secret.
3. **`publish`** (windows-latest; no environment, no signing secret; `contents: write`): checks out no code. Downloads the signed package; imports its signer certificate into the runner's `TrustedPeople`; installs it; launches the **packaged** `NewsBoard.exe --self-test`, which must exit 0; only then writes the `.appinstaller` from an inline template, creates `board-v1.0.<n>.0` and replaces `board-channel`'s App Installer file.

`release-exe.yml` is unchanged by this record, except for its bureau-channel `publish` job and `NEWS_BUILD_COMMIT` (§10.3, amended 2 Dec 2026).

#### 11.4 .NET supply chain

- Dependabot: `package-ecosystem: nuget`, `directory: /board`, weekly, the repo's cooldown and grouping; patch and minor auto-merge as today, majors handled by an agent.
- `packages.lock.json` committed; CI restores `--locked-mode`.
- NuGetAudit: `NuGetAuditMode=all`, `NuGetAuditLevel=low`, **NU1901–NU1904 as errors**; any `NuGetAuditSuppress` carries a comment naming the advisory and why. `dotnet package list --vulnerable --include-transitive` as a second source.
- Licences: nuget-license with `board/licences.json`: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, OFL-1.1 (fonts), plus named package-id exceptions for Microsoft's own licence texts (WinAppSDK, SDK BuildTools), each with a reason. Anything else fails.
- Actions stay SHA-pinned and inside the allow-list.

### 12. Coexistence, switch-over, removal, migration

1. **Coexistence.** The service admits both Boards (§6.2). The coexistence `news.exe` release renames the all-users shortcut to "News Board (old)" so Start never shows two identical entries. The new Board's StartupTask ships disabled; the egui Board keeps the HKCU `Run` entry.
2. **Switch-over** (when the definition of done is ticked; agents do it and tell Karthik):
   - the switch-over `news.exe` release's **service** removes, once: the HKCU `Run` value `NewsBoard` (only if its data is the installed `news.exe` with `board`), the all-users shortcut (`News Board.lnk` or "(old)", regular files only, no reparse points) and the per-user `%APPDATA%\…\Programs\News Board.lnk` if it targets `news.exe board`. **The service does this, not Board:** an MSIX app's writes to HKCU and AppData are virtualised into its private store and would not touch the real entries;
   - `news service install` stops creating them, and the egui Board stops writing its `Run` value (`set_logon_entry`), so running it by hand as the fallback does not bring it back;
   - the Board release enables its StartupTask once.
3. **Removal**, 14 days after switch-over unless Karthik objects: one PR deletes `cli/crates/news-board`, the `board` subcommand, eframe, egui and their delay-load build rules, `set_logon_entry`, `set_start_menu_shortcut`, `Client::LegacyBoard` and its branch in `Classifier::classify`, and moves the fonts to `board/`. After it the H tier admits the package rule only, and the elevated binary carries no GUI code.

**Note, 2 Dec 2026 (Karthik's decision): switch over and remove at once.** There is no coexistence period and no 14-day wait; one PR does items 2 and 3 together. It is merged only after the new Board is installed (K11), because until then the egui Board is the only Update and approval UI. Where this differs from the text above:

- There is no `SWITCHED_OVER` release gate. The service's one-time cleanup (the HKCU `Run` value `NewsBoard`, the all-users shortcut under either name, the per-user shortcut, then the marker `board-switched-over`) runs at every service start until the marker exists, so a laptop that had the egui Board is left clean. The coexistence rename to "News Board (old)" is gone; the cleanup still removes a shortcut under that name. `set_logon_entry` became the delete-only `remove_logon_entry`, which only the cleanup calls; `news service install` and `uninstall` no longer touch either entry.
- The removal list is done in full, with `copy_text`, `logon_entry_exists`, `detach_console_if_alone`, `tauri-winrt-notification`, `Classifier::new`'s installed-`news.exe` parameter and the egui client's PostgreSQL test (`cli/crates/news/tests/postgres/board.rs`) removed too. A client without a package identity is now `Other(not_board)`; `not_our_image` is no longer produced but stays in the contract and the table. The fonts are in `board/assets/fonts/`.
- The one-time StartupTask enable (item 2, third bullet) is in Board itself (`StartAtSignIn.cs`): on its first packaged run, outside Fixture and self-test, it calls `StartupTask.GetAsync("BoardAtSignIn")`, calls `RequestEnableAsync` only when the state is `Disabled` (never `DisabledByUser` or `DisabledByPolicy`), and records in `LocalSettings` that it asked, so it never asks again. The manifest still ships `Enabled="false"`.

| Migrated item | Where it is today | Migration |
|---|---|---|
| Theme preference | not persisted (eframe persistence off; defaults to Follow Windows) | nothing to copy; the new Board defaults to Follow Windows and persists an override in `LocalSettings` |
| Labelling progress | PostgreSQL (`eval.items`, labels, Huddle answers) | nothing to copy; the DoD checks the counts match in both Boards |
| Log-on entry (HKCU `Run` `NewsBoard`) | `set_logon_entry` | removed by the switch-over service (above) |
| All-users Start shortcut | `news service install` (#139) | renamed during coexistence, removed at switch-over |
| Per-user manual shortcut | `%APPDATA%` | removed at switch-over if it targets `news.exe board` |
| Service-read credentials | Credential Manager `news/<name>` | moved to the vault at first start (§9.2) |
| Credentials with no reader | Credential Manager | deleted at first start; revoke upstream (K12) |

### 13. Spikes (phase 3, first, each one PR with measurements, merged before what depends on it)

| Spike | Proves | Fallback, taken in order, recorded here with the failing issue link and re-tried on each patch |
|---|---|---|
| S1 | WinUI 2.7.0 on `net11.0-windows10.0.26100.0` with Native AOT, packaged; cold start, memory and package size against trim+ReadyToRun | (1) .NET 11 with trim and ReadyToRun; (2) .NET 10.0.15 LTS with AOT; (3) .NET 10 with ReadyToRun. Under (1) or (3) profiler variables can load code into Board: nothing beyond injection |
| S2 | `dotnet publish` produces the `.msix` on the runner without Visual Studio's packaging project; unpack, sign, repack, sign with a throwaway key; App Installer installs from `board-channel` through GitHub's redirect to the asset host; an update arrives and a downgrade is refused; the family name is recorded | Host the `.appinstaller` and packages on GitHub Pages (static, no redirect); releases kept for history |
| S3 | From the elevated service: the token's package family and full name for a Board client; read access to the exe under `WindowsApps`; `WinVerifyTrust` codes for the pinned self-signed signature with the certificate in TrustedPeople only, and `TRUST_E_BAD_DIGEST` for a tampered copy; exactly-one-signature check; look-alike and `Invoke-CommandInDesktopPackage` refused; the pipe owner and `CurrentUserOnly` behaviour | Reading under `WindowsApps` fails: verify through a handle from `OpenProcess` plus `GetMappedFileNameW`. Chain reported before digest: `LocalMachine\Root` plus `ERROR_SUCCESS` only, with Karthik's agreement (§6.2) |
| S4 | DPAPI user scope from the SCM-started service; the Credential Manager import at first start; `Zeroizing` through `serve_conn` | DPAPI machine scope (the ACL stays the boundary) |
| S5 | Whether a Low-integrity child can `CredReadW` (sentinel, on the laptop) | None needed: after migration nothing service-read is in Credential Manager; the result is recorded |
| S6 | `news service trust-board`: CNG key generation in memory; the GitHub App device flow; that Environments write, Actions read and Metadata read cover every call (secrets, variable, public key, environment rules, branch rules, CODEOWNERS, collaborator permission), and whether Contents read is needed; the `/user/installations` check; the sealed box matching libsodium in a real GitHub round trip; finding every credential of step 3 | A fine-grained personal access token (this repository only, the same permissions, never Administration, one-day expiry) typed by Karthik at a no-echo prompt, held in memory only; still no `gh` |

## Still to verify

**Proven in CI (1 Dec 2026, #172).** The job `Board MSIX probe (Windows)` in `ci.yml` packs the Release AOT MSIX, signs it as `board-release.yml` does with a throwaway `CN=News Board Signing` key made in the job, trusts that certificate in `LocalMachine\TrustedPeople` only, installs it and asks the service's own `host::hotline::peer` (pins, then `Classifier::classify` on the real Win32 calls) and `admit` about each client (`board/packaging/msix-probe.ps1`, `cli/crates/news-service/examples/msix_probe.rs`). It runs on every Board PR, so each item below stays proven:

- The token of the installed, packaged Board carries the family `News.Board_zm4e8vt6d8a7c` (matching `family_name`) and the full name `News.Board_1.0.<n>.0_x64__zm4e8vt6d8a7c`; pinned, it classifies `ok`; with no pin file `board_not_trusted`; with another key pinned `unpinned_signer`.
- An elevated process opens `NewsBoard.exe` under `C:\Program Files\WindowsApps\<full name>\` (link-free, share-read) and `WinVerifyTrust` reads it.
- **Corrected:** with the certificate in `TrustedPeople` only, `WinVerifyTrust` returns **`ERROR_SUCCESS`**, not `CERT_E_UNTRUSTEDROOT` (Trusted People is trusted for Authenticode). A self-signed key in no store gives `CERT_E_UNTRUSTEDROOT`. The rule in §6.2 iii accepts both, so nothing changes: the pin, not the chain, is what admits Board.
- A copy with one byte changed in its `.text` section returns `TRUST_E_BAD_DIGEST` (refused `bad_signature`), both when its signer is in `TrustedPeople` and when its signer is in no store (an untrusted root), so the digest is reported before the chain and the `LocalMachine\Root` fallback is not needed.
- A file with two signatures (`signtool /as`) reports 2 and is refused `bad_signature` though `WinVerifyTrust` succeeds; an unsigned file is refused (`TRUST_E_NOSIGNATURE`); a file signed by another key with the same subject is refused `unpinned_signer`.
- `Invoke-CommandInDesktopPackage` running `powershell.exe` with Board's identity, and a loose-registered look-alike (Developer Mode, same name and publisher, so the same family and full name in its token), are both refused `not_installed_package`, end to end over the Hotline pipe name.
- An elevated packaged Board (High, `0x3000`) is refused `elevated` by `admit`.

**Not provable on a GitHub runner,** left to the definition of done on the laptop: a Medium-integrity packaged Board admitted end to end (runner processes are High, so the real Board stops at `elevated`; the Medium path is covered by the probe's file cases, which use synthetic Medium facts with the real signature check) and a packaged client inside the marker job (`admit` checks integrity before the job, so an elevated client never reaches that rule; `admit`'s table test covers `in_ai_job`). The release's RFC 3161 timestamp and the PFX secrets are exercised only by `board-release.yml` itself, after K9.

## Definition of done (ticked before switch-over)

- [ ] Every job Karthik does in today's Board works in the new one: the phase 1 inventory, item by item, each with the PR, a screenshot and a fixture test.
- [ ] Performance measured on the installed release build on the laptop and recorded: cold start under 1 s to first useful paint, screen switch under 100 ms, smooth scrolling over the `thousands` scenario, idle CPU near 0% (one minute idle, subscription open), working set under 200 MB.
- [ ] It installs from the signed CI release through `update-bureau.ps1 -Board`, one update arrives on its own, a downgrade is refused, and the service admits the updated Board without any elevated step; uninstall leaves no files.
- [ ] The §6.2 refusals are reproduced against the installed service on the laptop (look-alike package, `Invoke-CommandInDesktopPackage`, copied exe, unpinned key, tampered file, two signatures, elevated Board, marker job); `security-reviewer` signed off the trust code.
- [ ] Board's server check refuses a squatter on the pipe name while the service is stopped, and a console-run `news.exe`.
- [ ] Hash goldens pass in both languages, malformed subjects are refused, and one real approval of each gate kind from the new Board is accepted by the live service.
- [ ] H-tier controls: never default or focused, the 1-second guard after activation, navigation and snapshot change, tested.
- [ ] Credentials: each row sets, tests and deletes with confirmation; the vault migration has run on the laptop with nothing re-entered; the readerless entries are gone; sentinel, hostile-environment and redaction tests pass; S5's result is recorded; `security-reviewer` signed off design and code.
- [ ] Developer Mode is off and UAC is on "Always notify" (or Administrator protection), as `service.ping` reports.
- [ ] Notifications, per-category settings, tray, single instance, deep links (and redirected activations), jump list, window placement, multi-monitor, 100–400% scale and StartupTask checked on the installed app; no activation can cause an action.
- [ ] The release build has been launched for real on the laptop, and a forced start-up failure shows its reason.
- [ ] An Opus tester who did not build it has run every job end to end on the installed app against the live service (read-only where an action cannot be undone).
- [ ] The new Board ran beside the old one for three days with no blocker.
- [ ] `docs/board-guide.md`, `board/README.md`, the READMEs of crates touched and `docs/karthik-tasks.md` are updated.

## Karthik's steps (K), each one step, in this order

Amended 1 Dec 2026 after the review of #145: reordered so each step needs only what exists before it. **"Ready now"** means the step works today; **"waits for"** names code that is not built yet, and agents tell Karthik when it has merged or been released.

1. **K1. Turn Developer Mode off:** Settings › System › Advanced › For developers › Developer Mode: Off. *Ready now.*
2. **K2. Set UAC to "Always notify":** Start › type `UAC` › Change User Account Control settings › top notch › OK (or turn on Administrator protection if Windows offers it). *Ready now.*
3. **K3. Dropped (2 Dec 2026, one login).** Was: **create the agents' GitHub account:** sign up a free account, then from your own account invite it to `Karthik-beta/news` with the **Write** role and accept the invitation in it.
4. **K4. Protect the repository:** run `pwsh scripts/board-ruleset.ps1` (unelevated; it shows the change, then applies it with your own `gh` login): `Board` kept among the required checks, any old `main: code owners` ruleset removed, and the environment `board-release` set (you as required reviewer, self-review allowed, deployment branches `main` only, admins cannot bypass). *Ready* (amended 2 Dec 2026: one login, so no code-owner ruleset and self-review allowed).
5. **K5. Dropped (2 Dec 2026, one login):** the laptop keeps your own GitHub login, and `scripts/agent-identity.ps1` is deleted.
6. **K6. Enter the source keys in today's Board,** if not done yet: Settings › Secrets, the FRED, BLS and BEA keys (and OpenAlex if enabled). *Ready now* (#142). The vault release (K8) moves them, and the write-API key, out of Credential Manager by itself; nothing is typed again.
7. **K7. Register the signing-setup GitHub App:** open the prepared link in `docs/karthik-tasks.md` (GitHub's new-app form, filled in: name "News signing setup", no webhook, Environments write, Actions read, Metadata read, nothing else), tick "Enable Device Flow", Create, then Install App › Only select repositories › `news`. Note its Client ID. *Ready now* (the link is added with K9's code).
8. **K8. Update the service:** `pwsh scripts/update-bureau.ps1`, then Update in Board (one UAC prompt, as today). *Waits for:* the `news.exe` release with the vault (§9.2), `trust-board` and the new H-tier rule.
9. **K9. Create the signing key:** in an administrator terminal, `& "$env:ProgramFiles\News\news.exe" service trust-board --github-app <Client ID>` (it refuses when not elevated), then enter the code it prints at `github.com/login/device` **on your phone**. Approve a device code only for a run you started yourself, never one an agent asks you to enter. It refuses, naming the step, unless you signed in as yourself, the app is installed on `news` only with exactly its permissions (K7) and `board-release` is as K4 sets it. It then uploads the key to `board-release` and only after that trusts and pins it, printing the certificate's SHA-256, SHA-1 and PEM; if anything fails, it says exactly what GitHub and the laptop now hold and how to recover (usually: run it again, with `--rotate` if a pin exists). Finish by uninstalling the app (GitHub › Settings › Applications › Installed GitHub Apps › News signing setup › Uninstall); reinstall it only for a `--rotate` run. *Waits for:* K4, K7, K8.
10. **K10. Approve the first Board release:** GitHub › Actions › the waiting `board-release` run › Review deployments › Approve (works from the phone). *Waits for:* `board-release.yml` and a Board build on `main`.
11. **K11. Install the new Board:** `pwsh scripts/update-bureau.ps1 -Board`. *Waits for:* the `-Board` switch in `update-bureau.ps1` and K10's release.
12. **K12. Revoke the three removed credentials** at their providers: the Cloudflare analytics token, the AWS read-only key, the GitHub token. *Ready now* (nothing reads them).
13. **K13. Approve each later Board release** as in K10.

No purchase. K1–K12 are once; K13 is per release.

## Consequences

- The H-tier boundary rests on Windows package identity, the `WindowsApps` ACL, the image path from the token's full name and a leaf pin written by an elevated step, instead of one admin-only path. Board self-updates without elevation, and the service admits each new version without a new pin.
- Two programs must agree on hashing; the golden corpus in both CI areas keeps them aligned, and a malformed subject is refused rather than hashed.
- Service secrets leave Credential Manager for an admin-only vault: a development agent or compromised package running as Karthik can no longer read the write-API key or source keys. Values cross the Hotline once per change. Key-carrying requests can no longer be redirected by environment, Standing, proxy variables or a user root. Three unused secrets are deleted.
- Releases depend on a GitHub secret, code-owner review and one approval tap per release from Karthik. Until the identity split is done, any agent could exfiltrate the signing key (§5).
- Board and the service version independently; contracts are the only coupling, checked from both sides. "Restart Board after a service update" goes.
- Board-only PRs run about seven jobs instead of about fifteen; release packaging runs only when Board changed.
- The C# side has its own supply chain, held to the `cargo deny` standard by NuGetAudit errors, locked restore and a licence allow-list.
- After removal, `news.exe` (elevated) has no GUI stack and no delay-load rules.
- Service self-update stays manual (one UAC prompt per service update) until its own ADR.

## Alternatives considered (rejected)

**Trust model**
- *Package family name alone:* borrowable with `Invoke-CommandInDesktopPackage` and imitable with Developer Mode.
- *Image path alone* (`WindowsApps`): changes every version and says nothing about who built the files.
- *Exe hash pinned at install:* an elevated re-pin on every self-update.
- *Chain trust alone* (`WinVerifyTrust` success): a Medium process can add a `CurrentUser\Root` certificate, and a publicly trusted certificate with a matching subject would pass. The leaf pin stops both.
- *A token or secret Board presents:* readable by any same-user process (ADR 0008).
- *Windows Hello presence on H actions now:* theatre while `DATABASE_URL` allows direct writes, and friction on approve-and-next. Recorded as the path after PostgreSQL roles are split.
- *Board elevated or in an AppContainer:* UAC per launch and broken notifications; or a widened Hotline DACL for little gain.
- *A downgrade floor in the service:* only matters to an attacker who can already inject into Board.

**Packaging and signing**
- *Unpackaged Board in `%ProgramFiles%\News\board\` with today's path rule:* strong but loses clean uninstall, StartupTask, toast identity and self-update; every update would need UAC.
- *A signed MSI or EXE installer:* no package identity, no `WindowsApps` protection, no App Installer updates.
- *Paid OV certificate* (USD 130–400 a year plus HSM or token, tokens unusable on hosted runners) and *Azure Artifact Signing* (USD 9.99 a month, unavailable to individuals in India): Karthik ruled out paid signing.
- *One key for Board and service:* gives the Medium-code key elevated reach.
- *A repo script for signing setup* (both drafts): it would run elevated from a user-writable folder and read a `.cer` from one; replaced by `news service trust-board` from the admin-only install.
- *`trust-board` calling `gh` for the GitHub part* (this record as first merged): `gh` takes its configuration (`http_unix_socket`) from `%APPDATA%` and its TLS trust from the Windows user store, both Medium-writable, so the PFX could be rerouted; and after the split the laptop's `gh` login cannot set environment secrets. Replaced by the §9.5 client with a device-flow token held in memory.
- *Administration write on the signing-setup app, and keeping it installed* (#150 as first written): with an admin's user token that is admin, and the public device flow lets anyone holding the Client ID ask Karthik to approve a code. The environment is created by K4's script instead; the app gets Environments write only and is uninstalled after use.
- *Signing in one job with the build:* a job holding the secret would run repository code; split into build, sign and publish.
- *Packaging and signing on every PR:* slow, and a signing key near PR code; PRs get the unpackaged `--self-test` launch, the release job gets the packaged one.
- *`ForceUpdateFromAnyVersion="true"`:* allows downgrade pushes.

**Credentials**
- *Service-read credentials stay in Credential Manager:* readable by any Medium process.
- *Values never cross the pipe:* only possible by keeping them readable to Medium processes, the larger exposure.
- *Board writes an admin-only file directly:* UAC per change.
- *Keep the three readerless credentials as "not used yet"* (discovery's provisional choice): exposure with no use.
- *Vault file names from the request:* a path from Hotline input; names come from the contract enum only.

**Updates**
- *Service self-update in this record* (draft B §10.2): its human gate depends on GitHub controls that agents can bypass until the identity split; moved to a future ADR.
- *Board verifies Sigstore bundles in-app:* large code for nothing; the `sign` job verified provenance before signing.

**Tooling**
- *A C# fake service* (draft A): a second server loop drifts; the Rust fake reuses `serve_conn`.
- *Corvus.Text.Json, NJsonSchema, quicktype:* see §8.
- *Re-serialising JSON in C# for the hash:* number and escape forms differ from serde_json's.
- *WebView2 for the rendered page beside an approval* (draft B): a browser engine in Board before phase 1 has decided how the page is shown; open question 1.
- *H.NotifyIcon, WinUIEx, WinAppDriver, a chart library:* small CsWin32 code, `AppWindow`, an in-app screenshot mode and XAML shapes instead.
- *A screenshot matrix of six jobs per PR:* one job runs the six combinations in sequence.
- *Separate required checks per Board job, or `Changed areas` as a required check:* one aggregator `Board` keeps the required set stable.
- *Workflow-level `paths:` filters:* required checks would wait forever.
- *`MinVersion` 26200 (draft B):* 24H2's servicing date was from memory; 26100 is the platform both 24H2 and 25H2 share.
- *.NET 10 LTS as the target:* the same end-of-support date and older; kept only as an S1 fallback.

## Open questions (decided provisionally; Karthik can overrule)

1. **The rendered page beside an approval.** Decided 7 Dec 2026 (#201): Board takes four screenshots with a headless Microsoft Edge out of process (section 6.4), not an embedded browser and not an image Plate renders. Karthik can overrule it.
2. **The approval tap per Board release (K10, K13).** Required by the security review, and **it stays until `board/**`, `contracts/hotline/**` and `design/tokens/**` are added to `CODEOWNERS`.** After the split, agents cannot change workflows, the environment or the signing paths without Karthik, but they can still merge changes to Board's own source, the contracts it builds from and its tokens, all of which end up in the signed package; the tap is the only human look at those before signing. Karthik picks one: review every Board PR as code owner and drop the tap, or keep the tap and let Board PRs merge on green.
3. **Readerless credentials deleted.** If Karthik wants any kept, it returns as a vault entry with a reader.
4. **Service self-update:** its own ADR after the identity split.

## Open risks

- WinUI 3 on .NET 11 and Native AOT on WinAppSDK 2.7.0 are unproven (S1); the sub-1-second cold start is unmeasured for WinUI at all.
- App Installer following GitHub's redirect is unproven (S2); `dotnet`-only MSIX packaging, repack-and-sign and a packaged launch run in CI on every Board PR (#172).
- Agents act through Karthik's admin login (one login by his decision, 2 Dec 2026), so they can change `board-release` or approve a release and could exfiltrate the signing key; the release approval guards against accidents only (§5).
- Medium code acting as Karthik can still drive or inject into Board and write PostgreSQL directly: ADR 0008's accepted risk, unchanged.
- Strings from `PasswordBox` cannot be zeroed in .NET.
- The public timestamp server is a dependency of every release; an outage fails the release until retried.
- WinAppSDK 2.7.0 is exactly 14 days old; a regression means 2.6.5 for a patch cycle.

## References (checked 1 Dec 2026 unless marked)

- Drafts, research and panel inputs: `D:\dev\.worktrees\board-reimagine-drafts\` (`adr-draft-A.md`, `adr-draft-B.md`, `versions-research.md`, `discovery.md`, `design-board-winui.md`, `identity\identity.md`)
- Windows App SDK release channels: https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/release-channels ; NuGet `Microsoft.WindowsAppSDK`
- .NET releases: https://raw.githubusercontent.com/dotnet/core/main/release-notes/releases-index.json ; C# language versions: https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/configure-language-version
- CommunityToolkit.Mvvm, CommunityToolkit.WinUI.Controls.Primitives, Microsoft.Windows.CsWin32, nuget-license on nuget.org
- MSIX self-signed certificates: https://learn.microsoft.com/en-us/windows/msix/package/create-certificate-package-signing
- App Installer: https://learn.microsoft.com/en-us/windows/msix/app-installer/app-installer-file-overview ; https://learn.microsoft.com/en-us/windows/msix/app-installer/update-settings
- `Invoke-CommandInDesktopPackage`: https://learn.microsoft.com/en-us/powershell/module/appx/invoke-commandindesktoppackage
- `GetPackageFamilyNameFromToken`, `GetPackageFullNameFromToken`, `WinVerifyTrust`, `WTHelperProvDataFromStateData` (Win32 docs; not re-read here)
- App notifications: https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/app-notifications-quickstart ; StartupTask: https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.startuptask ; app instancing: https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/applifecycle/applifecycle-instancing
- Azure Artifact Signing eligibility: https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart
- NuGet audit: https://learn.microsoft.com/en-us/nuget/concepts/auditing-packages
- Runner image: https://raw.githubusercontent.com/actions/runner-images/main/images/windows/Windows2025-Readme.md
- Repo: `cli/crates/news-hotline/src/lib.rs` (`admit`, `serve_conn`), `cli/crates/news-win/src/imp.rs` (`peer_facts`), `cli/crates/news-win/src/startup.rs` (`redact_urls`), `cli/crates/news-core/src/tier.rs`, `cli/crates/news-core/src/secrets.rs`, `.github/workflows/release-exe.yml`, `scripts/update-bureau.ps1`
