# News Board (WinUI 3)

The new Board: a packaged WinUI 3 app on .NET 11 and Windows App SDK 2.7.0, Native AOT, MVVM with
CommunityToolkit.Mvvm. Decisions: [ADR 0019](../docs/adr/0019-board-reimagined.md). Design: [design/board.md](../design/board.md).
**Nothing here is built on the laptop**: CI builds, tests and launches it (see [CI](#ci)).

## Layout

| Path | What | Builds on |
|---|---|---|
| `NewsBoard.slnx` | The solution CI builds | Windows |
| `Board.Linux.slnf` | The projects that build and test on Linux | Linux |
| `src/NewsBoard.App/` | The app: `Program` (start-up guard, single instance), `App` (composition root), `MainWindow` (title bar, pane, banner), `Views/`, `Themes/` | Windows |
| `src/NewsBoard.Core/` | No WinUI, no Win32: view models (`Shell/`), `NewsFormat`, `GateHash` and `CanonicalJson`, `Redact`, the Hotline frame codec and client (`Hotline/`) | Linux, Windows |
| `src/NewsBoard.Platform/` | The only Win32 code: the verified Hotline pipe (ADR 6.3) and the package check | Windows |
| `tests/NewsBoard.Core.Tests/` | xUnit v3: approval-hash goldens, frame bytes, formatting, links, the high-tier guard, redaction, the shell view model | Linux, Windows |
| `tests/NewsBoard.Windows.Tests/` | xUnit v3: `NewsBoard.Platform` on Windows, starting with the Hotline server check (ADR 6.3) against a `news-hotline-test-*` pipe the test serves | Windows |
| `Directory.Build.props`, `Directory.Packages.props`, `global.json`, `nuget.config`, `.editorconfig` | Warnings as errors, `AnalysisLevel latest-all`, NuGet audit, central versions, SDK 11.0.100, nuget.org only | |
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
  that have one, light and dark, at 1280x800 and 720x480 (artifact `board-screens`, with `perf.json`; fails when a
  warm screen switch passes 200 ms, twice the budget, or a screen looks empty in `needs-you`).

To update a package, change `Directory.Packages.props`; the lock files must be regenerated in CI (there is no SDK
on the laptop).
