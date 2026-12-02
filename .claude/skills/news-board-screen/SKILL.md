---
name: news-board-screen
description: "How to build a screen of the WinUI 3 Board (board/): file layout, the view model and contract-reading pattern, Native AOT rules, tokens-only XAML, keyboard and accessibility, the high-tier (H-tier) rules, fixtures and fake-Bureau scenarios, the CI screenshot harness and perf budget, and the review checklist. Use this whenever you add or change a Board screen, a view model in NewsBoard.Core, a XAML page, a Hotline read or answer a screen sends, or Board's screenshots, even if the request only says 'the Runs screen' or 'Board UI'."
---

# Building a Board screen

Board is one person's control room (design/board.md). A screen answers one question at a glance, in the News design, from the service's data, and sends high-tier actions only with every guard in place. The Desk (`board/src/NewsBoard.Core/Desk/`, `board/src/NewsBoard.App/Views/DeskPage.*`) is the worked example: copy its shape.

Read first: the screen's rows in `design/board.md` ("Information architecture", "Screen layouts", "Keyboard map"), ADR 0019 §2, §6.4, §6.5 and §8, its commands in `contracts/hotline/commands/`, and the `news-design-system` skill. There is no .NET SDK on the laptop: build, test and screenshot in CI only.

## Files for a screen called Runs

| File | What |
|---|---|
| `src/NewsBoard.Core/Runs/RunsViewModel.cs` | One `ObservableObject`, `[ObservableProperty]` partial properties, finished strings only |
| `src/NewsBoard.Core/Runs/RunsData.cs` | Every read of a reply (records plus `JsonElement` readers), so ContractGen later replaces one file |
| `src/NewsBoard.Core/Runs/<Row>.cs` | Row types and the collection the list binds (`InboxRow`, `InboxRows` for the Desk) |
| `src/NewsBoard.App/Views/RunsPage.xaml(.cs)` | x:Bind only; code-behind does layout by width, drawing and key routing, nothing else |
| `src/NewsBoard.App/WinRTExposed.cs` | One `GeneratedWinRTExposedExternalType` line per Core type bound as items or `ItemsSource` |
| `tests/NewsBoard.Core.Tests/RunsTests.cs` | The view model against the contract fixtures |
| `MainWindow.Go` | Navigate the screen's `Screen` value to the page, `SuppressNavigationTransitionInfo`, view model as the parameter |

The shell owns the view models (`ShellViewModel`): construct yours there with the `IHotline` and the shared `Guard`, and refresh it from `ShellViewModel.RefreshAsync` (the 15 s poll). Navigation out of a view model goes through an `Action<Screen>` the window sets (`DeskViewModel.Navigate`).

## View model and contract types

- Talk only to `IHotline.RequestAsync(command, args)`. Never build frames, never touch Win32.
- Until ContractGen ships, read replies by hand in `<Screen>Data.cs`: `JsonElement` into `internal sealed record`s. Do not add to `Hotline/HotlineContracts.cs`.
- **Hashed objects are never typed.** Keep a gate's `summary` and `preview` (or a form) as received bytes (`JsonMarshal.GetRawUtf8Value`), hash them with `GateHash.TryGateSha` / `TryFormSha`, and show every key and value of them. A refused subject shows "cannot be approved" and its controls stay off (`GateSnapshot`).
- Each read fails alone: catch `IOException`, `TimeoutException`, `InvalidDataException`, `JsonException`, `KeyNotFoundException`, `InvalidOperationException`, `FormatException`, `ArgumentException`, `UnauthorizedAccessException`, and say why in words. A refresh never throws.
- Lists update in place (`InboxRows.Sync`) so a refresh keeps scroll and selection; changing text such as "waiting 12 min" updates an observable property on the kept row.
- "Now" for every time on a screen is the status board's `as_of`; zone is the reply's `time_zone` through `NewsFormat.Zone`. Every number, date, time and duration goes through `NewsFormat`; add a method there (with a test) rather than formatting in a screen.
- Words: sentence case, no middle dots, no exclamation marks, counts and states in words, never colour. Contract enum values become words (`usage_limit` → "usage limit").

## Native AOT (the build fails or, worse, the app crashes at launch)

- `x:Bind` only, never `{Binding}`. No converters: x:Bind functions in `Views/BindFunctions.cs`, layout only.
- A collection or item type bound from XAML needs a CsWinRT vtable. Types in the App project take `[WinRT.GeneratedWinRTExposedType]` and are `partial`; Core types get an assembly line in `WinRTExposed.cs`. A bare generic collection builds but fails at run time.
- Types used as `x:DataType` in a DataTemplate: get-only or `{ get; set; }` properties, **never `init`** (records' positional properties included). The XAML compiler writes setters for them in `XamlTypeInfo.g.cs` and `init` fails the Windows build with CS8852.
- No `(Brush)` cast of a resource lookup in code (see Tokens below); `Style` lookups work.
- Do not bind `Command` to a Core `RelayCommand` (an external type across the ABI): call view-model methods from Click handlers.
- No reflection, no `JsonSerializer` without a source-generated context, no `dynamic`. CsWinRT1028 and CsWinRT1030 are errors.
- The Release `--self-test` renders every screen from `BuiltInFixture` under AOT and fails if one throws, looks empty or reads something with no built-in answer. A new screen with a list goes in `MainWindow.ListScreens`; a new read is embedded (below).

## Tokens only

- Colours, faces, sizes, radii, rules: keys from `Themes/NewsTokens.g.xaml` (`NewsInkBrush`, `NewsLabelTextStyle`, `NewsBorderSection`, `NewsBoardRowDouble`…), `{ThemeResource}` for brushes. Never `#RRGGBB`, `Colors.`, `Color.FromArgb`, `FontSize=`, `FontFamily=` or `FontWeight=` (bold is `BodyStrongTextBlockStyle`, Fira Sans 600).
- Shared hand-written styles go in `Themes/NewsStyles.xaml`, referring to token keys with `{ThemeResource}` only.
- Drawn words never cover a mark and never clip: place a label only where it fits whole (inside its bar, or in free space beside it on its side of Now), else leave it out (`DeskPage.AddLabel`).
- Shapes drawn in code take their brushes and styles from hidden swatches in the page XAML (`Fill="{ThemeResource …}"`, read as `InkSwatch.Fill`) and redraw on `ActualThemeChanged`. Never cast `Application.Current.Resources[key]` to `Brush`: under Native AOT the lookup returns an untyped object and the cast throws (the Desk's first AOT self-test did).
- Crimson (`NewsBrandBrush`) has one status job: marking what needs Karthik (the Needs you rule, a waiting gate on the strip). Never for failures, counts, headings, buttons or answers.
- Rules and spacing, no boxes, no shadows, radius 0 on content. Rows are `board.row-dense` (32) or `board.row-double` (56), fixed, with a hairline under each; selected is wash plus a 2 epx ink rule at the left.

## Keyboard and accessibility

- Every list is one `ListView` (virtualizing), empty `ItemContainerTransitions`, fixed row height. Headings inside a list are disabled containers (`ContainerContentChanging`) so focus and J/K skip them.
- Single-letter keys act only when focus is not in a text field and no Ctrl or Alt is down (`DeskPage.OnDeskKeyDown`, wired to the page's `PreviewKeyDown`; do not name a handler `OnPreviewKeyDown`, which is a `Control` override). Put the key hint in the button as a chip (`NewsKeyChipStyle`) and set `AutomationProperties.AcceleratorKey`.
- Names: every icon-free control already has words; give rows `AutomationProperties.Name` (a `Spoken` property) and override `ToString`; give drawn areas (the strip) a name that says the content in words.
- Answers: `AutomationProperties.LiveSetting="Polite"` and raise `LiveRegionChanged` from code when the text changes. Headings get `AutomationProperties.HeadingLevel`.
- Focus starts on the list, never on a high-tier control. Below 960 epx two-pane screens stack and drill in, with "Back to …" and Esc.

## High-tier (H) rules

- Controls for H commands (Approve, Request changes, Reject, Start, Cancel, Pause, Resume, Save, credential set, delete and test) bind `IsEnabled` to a view-model `Can…` that includes `Guard.IsArmed`, nothing in flight, and a valid subject.
- Never the default button, never first focus, never triggered by Enter from another control.
- Call `Guard.Disarm()` whenever the subject behind the controls changes (another row, a new snapshot), and after every answer. A refresh that brings the same subject must not disarm (compare snapshots by hash).
- **Stay busy and disarmed through the refresh after an answer.** From the send until the refresh after the reply and any move to the next item have finished, `Can…` stays false. A poll already in flight is awaited, then the screen reads again; never skip the refresh because one is running (`DeskViewModel.DecideAsync`, `RefreshAfterAnswerAsync`). Otherwise a key pressed during the refresh answers the decided subject twice. Test it with a read that blocks.
- An answer is shown under the controls only while they still show the subject it answers; otherwise it goes to the answer line.
- Approvals send `subject_sha` computed by `GateHash` from the received bytes, never the service's own `subject_sha`. Send each H command once; never retry.
- Args: omit optional fields that are unset; never send null (the fake Bureau matches fixtures exactly).
- Anything that cannot be undone asks in a `ContentDialog` (`DefaultContentDialogStyle`) whose default and Close button is the safe one. Approve and Request changes need no dialog.
- **A dialog re-checks its target.** Capture the subject when the dialog opens (`DeskViewModel.Target`: row key and hash) and pass it to the action; the view model sends nothing unless the same subject is still selected (`RejectAsync(GateTarget)`). A poll can replace the selection while the dialog is open.
- Answers show under their control in words; a refusal is bold ink with Copy, never crimson. When the control has gone (approve-and-next), the answer goes to the answer line.

## Fixtures and scenarios

- The fake Bureau (`cli/crates/news-fake-bureau`) answers from `contracts/hotline/fixtures/` with scenarios `needs-you`, `quiet`, `failures`, `service-down`. To show a new state, add a fixture case (a contract change regenerates nothing by hand: follow `contracts/hotline/README.md`) and, if a scenario should pick it, a line in the crate's `NAMED` table.
- Core tests use `BuiltInFixture` (first case of each embedded fixture) plus a scripted `IHotline` that edits replies with `JsonNode` (`DeskTests.Scripted`). Copy fixture files a test reads into the test output in the test `.csproj`.
- New reads used by `--self-test` must be embedded in `NewsBoard.Core.csproj` and listed in `BuiltInFixture.Reads`.
- End to end against the real loop goes in `tests/NewsBoard.Windows.Tests` (`FakeBureauTests`): start the fake with `--exit-with-stdin`, subscribe at most once per connection.

## Screenshots and the perf budget

- `board/tools/screens.ps1` (run by CI's Board (Windows) job) starts the fake per scenario and runs the Fixture `NewsBoard.exe --pipe news-hotline-test-<id> --screen <slug> --theme light|dark --size WxH --screenshot <png>`, at 1280×800 and 720×480. Its `$Plan` says which screens each scenario shoots (every screen in `needs-you`); add a scenario for a new screen's empty or failed state. The PNGs and `perf.json` are the `board-screens` artifact of the run.
- Budget: a warm screen switch under 100 ms (CI fails at 200). Pages are cached (`NavigationCacheMode="Required"`), navigation has no transitions, and refreshes never rebuild a list.
- The harness prints `desk-rows-in-view` for the Desk and `rows-in-view <whole> <total>` for the first list of any other screen, and the window's size; at 720×480 a loaded Desk, and every screen in `screens.ps1`'s `$RowScreens`, must show at least three whole rows (all of them when there are fewer), or the job fails. A new screen with a list goes in `$RowScreens`. Below 640 epx of height, fold bands and fine print away rather than squeezing the list.
- Tables: header and item template share the same column definitions, rows use `NewsTableRowStyle`, figures never end in an ellipsis, and a table wider than its pane scrolls sideways with its first column fixed (`Views/Choices.cs`, `Sideways`; tag the first cell `FirstCell`). Rows of choices are `SelectorBar`s marked with `Choices.Mark` (design/board.md V1–V11).
- Look at your screenshots in the artifact before asking for review: both themes, both sizes, every scenario.

## Review checklist

1. Matches design/board.md for the screen; every decision not in it is written into it.
2. View model in Core with tests on Linux; view binds with x:Bind only; no Win32 outside Platform.
3. Every number and time through `NewsFormat`, in the service's zone; text from the service shown verbatim.
4. No literal colour, font, size or weight; crimson only for Needs you.
5. AOT: exposed types listed, no `init` on x:DataType types, no reflection; `--self-test` still passes.
6. H-tier: guard, no default, no first focus, hash from received bytes, one send, busy and disarmed through the refresh after it, dialog for the irreversible that re-checks its captured target.
7. Keyboard map keys work and skip text fields; names, live regions, heading levels set.
8. Fixtures cover every state the screen shows; the screenshots in all scenarios, themes and sizes look right.
9. CI green: Board (Linux), Board (Windows) with screenshots, and the `Board` gate.
