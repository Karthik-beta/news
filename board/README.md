# News Board (WinUI 3)

The new Board: a packaged WinUI 3 app on .NET 11 and Windows App SDK 2.7.0, Native AOT, MVVM with
CommunityToolkit.Mvvm. Decisions: [ADR 0019](../docs/adr/0019-board-reimagined.md). Design: [design/board.md](../design/board.md).
**Nothing here is built on the laptop**: CI builds, tests and launches it (see [CI](#ci)).

## Layout

| Path | What | Builds on |
|---|---|---|
| `NewsBoard.slnx` | The solution CI builds | Windows |
| `Board.Linux.slnf` | The projects that build and test on Linux | Linux |
| `src/NewsBoard.App/` | The app: `Program` (start-up guard, single instance), `App` (composition root), `MainWindow` (title bar, pane, banner), `WindowsUpdateHost` (Settings, Updates on Windows), `Views/`, `Themes/` | Windows |
| `src/NewsBoard.Core/` | No WinUI, no Win32: view models (`Shell/`), `NewsFormat`, `GateHash` and `CanonicalJson`, `Redact`, the Hotline frame codec and client (`Hotline/`) | Linux, Windows |
| `src/NewsBoard.Platform/` | The only Win32 code: the verified Hotline pipe (ADR 6.3) and the package check | Windows |
| `tests/NewsBoard.Core.Tests/` | xUnit v3: approval-hash goldens, frame bytes, formatting, links, the high-tier guard, redaction, the shell view model | Linux, Windows |
| `tests/NewsBoard.Windows.Tests/` | xUnit v3: `NewsBoard.Platform` on Windows, starting with the Hotline server check (ADR 6.3) against a `news-hotline-test-*` pipe the test serves | Windows |
| `packaging/pack.ps1` | Packs the unsigned Release AOT MSIX and checks its manifest (identity, version, StartupTask off) | CI (Windows) |
| `packaging/msix-probe.ps1` | The §6.2 probe: signs, installs and launches a test MSIX, then asks the service's classifier about it | CI (Windows) |
| `Directory.Build.props`, `Directory.Packages.props`, `global.json`, `nuget.config`, `.editorconfig` | Warnings as errors, `AnalysisLevel latest-all`, NuGet audit, central versions, SDK 11.0.100, nuget.org only, the version (`1.0.<BoardBuildNumber>.0`) | |
| `*/packages.lock.json` | Locked restore; CI restores with `--locked-mode` | |
| `licences.json` | The licence allow-list CI enforces | |

Rules every screen follows (ADR 0019 section 2):

- Views bind only to view models, with `x:Bind` (never `{Binding}`, which breaks under AOT). View models talk only to
  `IHotline`. Nothing but `NewsBoard.Platform` calls Win32. A screen never builds frames.
- One `ObservableObject` per screen, `[ObservableProperty]` on partial properties, `[RelayCommand]`.
- A collection bound from XAML is a project-defined partial type marked `[WinRT.GeneratedWinRTExposedType]`
  (`public sealed partial class RunRows : ObservableCollection<RunRow>;`). A bare generic collection builds but
  crashes at launch under AOT; CsWinRT1028 and CsWinRT1030 are errors so the build says so.
- Every number, date and time goes through `NewsFormat` (invariant culture, comma thousands, U+2212, the service's
  zone). The view model hands the view finished strings.
- High-tier controls (Approve, Request changes, Reject, Start, Cancel, Pause, Save, the credential actions) bind
  `IsEnabled` to `Shell.Guard.IsArmed`, are never the default button, never take initial focus and are not
  triggered by Enter from another control. The shell disarms the guard on activation and navigation; call
  `Guard.Disarm()` whenever the snapshot behind the controls changes.
- Gate answers hash the reply's raw bytes with `GateHash.TryGateSha`; a refused subject cannot be approved.
- Contract types: `Hotline/HotlineContracts.cs` is hand-written for `service.ping` only. Do not add to it; the
  generated contracts project (ContractGen, ADR section 8) replaces it after the contract freeze (#147).

## How to add a screen

The full procedure, with the AOT, high-tier, fixture and screenshot rules, is the `news-board-screen` skill
(`.claude/skills/news-board-screen/SKILL.md`); the Desk (`src/NewsBoard.Core/Desk/`, `Views/DeskPage.*`) is the example.

1. Add a view model in a folder for the screen (`src/NewsBoard.Core/<Screen>/`) with tests in `tests/NewsBoard.Core.Tests/`.
2. Add `src/NewsBoard.App/Views/<Screen>Page.xaml` with `Background="{ThemeResource ApplicationPageBackgroundThemeBrush}"`,
   taking its view model as the navigation parameter (see `DeskPage`).
3. In `MainWindow.Go`, navigate that screen to the new page instead of `PlaceholderPage`. Its name, link slug and
   pane group are already in `Screens.All`.
4. Styles and colours come from the token dictionary only: no `#RRGGBB`, `FontSize=` or `FontFamily=` literals.

## Tokens

`src/NewsBoard.App/Themes/NewsTokens.g.xaml` is generated from `design/tokens/tokens.json` and `winui.json` by
`bun run tokens`; never edit it by hand. `App.xaml` merges it after `XamlControlsResources` and the compact density
styles. Refer to its keys (`NewsPaperBrush`, `NewsLabelTextStyle`, `NewsBoardPaneNav`, …) only.

## Command line

| Argument | Configurations | Does |
|---|---|---|
| `--self-test` | all | Renders every screen from built-in data (`BuiltInFixture`), then times a warm switch to each; opens **no** pipe. Prints `self-test switch-ms <screen> <ms>` per screen and `self-test first-frame-ms <n> screens ok`, and exits 0. Exit 1 on a start-up failure (with a crash report), 2 if a screen threw, looked empty (no page, almost no words, a list that drew no rows, a read with no built-in answer) or switched in over 200 ms; each reason goes to stderr |
| `--pipe news-hotline-test-<id>` | `Fixture` only | Talks to the fake Bureau on that pipe, skips the server check and puts "Fixture data, not the Bureau:" before the title-bar status (design/board.md D9). Any other name is refused. Release has no such code: its pipe is the constant `news-hotline` |
| `--theme light\|dark`, `--size <w>x<h>`, `--screen <slug>`, `--screenshot <png>` | `Fixture` only | The screenshot harness (`tools/screens.ps1`): fixed theme and window size; shows the screen (`desk` by default, slugs as in `newsboard://screen/` links), prints `switch-ms <slug> <ms>` (a warm switch to it) and `screen-check ok` or why it looks empty, writes the window as a PNG and exits 0 (3 on a failure) |
| `--open-form`, `--switch-theme light\|dark` | `Fixture` only | With `--screenshot`: `--open-form` opens the chosen preset's form on Start a run (drilled in where the layout is stacked) and prints `form-in-view yes\|no`; `--switch-theme` (with `--screen settings`) picks that theme on the Theme bar once loaded and prints `theme-switch <theme> paper <before> <after>`, the window's paper as `#AARRGGBB` |
| `--updates current\|available\|failed` | `Fixture` only | Settings, Updates (and the Desk's update line) from canned data that never reaches GitHub; with `--screen settings` the page opens on its Updates section |

Anything else on the command line is ignored. A second launch hands its activation to the first instance, which
acts only on a `newsboard://run/<run>`, `newsboard://gate/<run>/<gate>` or `newsboard://screen/<name>` link
(`DeepLink`), and links only navigate.

Start-up failures are never silent: the reason shows in a plain window and a redacted report goes to
`LocalState\crashes\` (unpackaged: `%LOCALAPPDATA%\NewsBoard\crashes\`).

## CI

In `.github/workflows/ci.yml`, gated on the `board` area; the required check is `Board`.

- **Board (Linux):** locked restore, `dotnet format --verify-no-changes`, build of `Board.Linux.slnf` with warnings
  as errors, tests, vulnerable packages, licences (`nuget-license` against `licences.json`).
- **Board (Windows):** locked restore, Release build of the whole solution, tests (with `NewsBoard.Windows.Tests`),
  the `Fixture` configuration build and a check that a `Fixture` publish is refused, the Native AOT publish, then a launch of the unpackaged Release `NewsBoard.exe --self-test`; the first-frame
  time and each screen's warm switch go to the job summary. The step also fails if the Release exe contains the fixture pipe prefix. It builds
  `news-fake-bureau` first: `FakeBureauTests` approve a gate against it end to end, and `tools/screens.ps1`
  screenshots every screen in `needs-you`, the Desk in every scenario and the empty or failed states of the screens
  that have one, light and dark, at 1280x800 and 720x480, Start a run again with its form open, and Settings with a live
  theme switch each way (artifact `board-screens`, with `perf.json`; fails when a
  warm screen switch passes 200 ms, twice the budget, or a screen looks empty in `needs-you`).

- **Board MSIX probe (Windows):** packs the MSIX (`packaging/pack.ps1`), signs it as the release does with a
  throwaway certificate made in the job, installs it, runs the packaged `--self-test`, and runs the ADR §6.2 cases
  through the service's own classifier (`cli/crates/news-service/examples/msix_probe.rs`). The cases go to the job
  summary.

Releases: `.github/workflows/board-release.yml` (ADR §11.3), after CI passes on `main` when `board/`,
`contracts/hotline/` or `design/tokens/` changed: `build` (no secrets: unsigned MSIX, version
`1.0.<run number>.0`, attested), `sign` (environment `board-release`, no checkout: verifies the attestation, signs
`NewsBoard.exe` and the package with `BOARD_SIGNING_PFX`, checks the leaf against `BOARD_SIGNER_SHA256`), `publish`
(no secret: installs and self-tests the signed package, then the release `board-v<version>` and `board-channel`'s
`NewsBoard.appinstaller`). Until `news service trust-board` has made the secrets, `sign` fails saying so and nothing
is published. The StartupTask `BoardAtSignIn` ships `Enabled="false"`; Board asks Windows to enable it once, at its first packaged run (`StartAtSignIn.cs`), and never again.

To update a package, change `Directory.Packages.props`; the lock files must be regenerated in CI (there is no SDK
on the laptop).

## Updates (Settings, Updates)

Board updates itself and the Bureau service from the public releases (ADR 0019 §10.3), with the checks
`scripts/update-bureau.ps1` makes. Core logic is in `src/NewsBoard.Core/Updates/` (`UpdateChannel`: manifests and
decisions; `UpdatesViewModel`: the flows); the Windows side is `src/NewsBoard.App/WindowsUpdateHost.cs` (downloads,
`gh`, the elevated stage, `PackageManager`) and `src/NewsBoard.Platform/PackageUpdate.cs` (`WinVerifyTrust`,
`RegisterApplicationRestart`).

- **Needs:** the GitHub CLI on PATH, signed in (`winget install GitHub.cli`, then `gh auth login`), started before
  Board so Board's PATH has it. Without it the update buttons refuse and say so.
- **Update the service:** downloads bureau-channel's `news.exe` to `LocalState\updates\`, checks its SHA-256 against
  `bureau.json` and its attestation (`release-exe.yml`, main, the manifest's commit), stages it through
  `%ProgramFiles%\News\news.exe service stage` (one UAC prompt), checks the staged hash, sends `service.update`, and
  waits for the service to come back with the new commit (it says "Service restarting" meanwhile).
- **Update Board:** downloads the newest `board-v*` package, checks its SHA-256, attestation (`board-release.yml`) and
  signer against `%ProgramFiles%\News\board-trust.json`, then installs it over itself; Windows closes Board and opens it
  again.
- **First install** of Board, or when Board cannot update: `pwsh scripts/update-bureau.ps1 -Board` (Board) and
  `pwsh scripts/update-bureau.ps1` (the service).
- **Screenshots:** the Fixture build's `--updates available|current|failed` shows Settings, Updates (or the Desk's
  line) from canned data (`CannedUpdateHost`), which never reaches GitHub; `--self-test` uses `current`.
