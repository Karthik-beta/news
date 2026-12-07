# Board (WinUI)

1 Dec 2026 · Board re-imagined, Phase 2 (`docs/board-reimagine-prompt.md`, "Phase 2: design") · Reconciled from the rules draft (W1–W15), the clickable Desk prototype, the app-identity draft and the design panel's concept decision (`docs/board-reimagine-log.md`, "concept decided") · Every decision can be overruled by Karthik by its id

How the News design system (Direction E) maps onto WinUI 3 and Fluent 2 for the new News Board. `tokens.json` wins for values and `principles.md` for rules; this document only decides what Fluent's defaults become in Board. Decisions keep the draft's ids (W1–W15) so they can be overruled by name; the conflicts settled while reconciling are listed under [Reconciliation](#reconciliation-1-dec-2026) with their ids (R1–R16).

Board is the WinUI app in `board/`. The egui Board and its rules (formerly `layout.md`, "Board (the desktop app)") were removed on 2 Dec 2026.

Inherited unchanged from the egui Board (removed 2 Dec 2026): tokens only, generated from `tokens.json`; light and dark follow Windows with a manual override; rules and spacing instead of boxes; label buttons carry no colour; bold is Fira Sans 600; answers sit under the control that sent them; every target at least 24 epx high.

**Items marked "to confirm in spike"** depend on WinUI behaviour that has not been tried on Windows App SDK 2.7 yet. The Phase 3 spike settles each one before the shell is built on it; if one fails, the fallback named next to it applies and the spike PR updates this file.

## Design plan

**Subject.** A one-person newsroom's control room: approve a plan, check a run, start a preset, label, look at cost. One reader (Karthik), on one Windows 11 laptop, several times a day, often for under a minute. Primary job: "what needs me" answered before the eye has to search.

**First pass, and why it was revised.** A generic prompt ("a WinUI 3 admin console for a pipeline service") lands on: icon rail, rounded SettingsCards on Mica, accent-blue selection, coloured InfoBars, 8 epx radius everywhere. That is the dashboard look the brief rules out, and two parts break News rules outright: the Windows accent adds a second brand colour, and InfoBar severities are red and green for bad and good (principle 3). So:
- Mica only on the chrome; content on opaque paper (W1).
- The Windows accent becomes ink (W6).
- No SettingsCards; Settings is rows under rules (W12).
- A words-only navigation pane (W10).
- One neutral banner that says the state in words (W11).
- "Windows in the chrome, News in the content": title bar, caption buttons, window corners, backdrop, focus behaviour and system dialogs are native; everything on the paper sheet follows News.

**The one memorable thing.** The sheet on the desk: an opaque News paper sheet, ruled and set in Literata and Fira Sans, on a Mica desk that belongs to Windows. Everything else stays quiet.

## Backdrop (W1)

- The window backdrop is **Mica, base kind**. It shows only behind the title bar and the navigation pane, which are transparent.
- Every content surface (Desk, every screen, dialogs, flyouts, the palette) is **opaque `color.paper`**: Fluent's `LayerFillColorDefaultBrush`, `CardBackgroundFillColorDefaultBrush` and `ApplicationPageBackgroundThemeBrush` map to paper (W14).
- The sheet's edge against the chrome is a 1 epx `color.rule` line on its top and left. **Radius 0** (Fluent's content layer has an 8 epx top-left corner) and no shadow.
- When Mica is off (inactive window, Battery Saver, transparency off) Windows shows its solid fallback. Nothing in Board depends on the backdrop.

Why: ink tokens are checked for 4.5:1 on `paper` and `wash` only, and Mica's tint follows the wallpaper. The chrome carries only ink, ink-2 and the crimson wordmark, which hold 4.5:1 on Mica's near-paper or near-black tint; `ink-3` never sits on Mica. **Mica Alt is rejected** (R1): its stronger tint is for tabbed title bars, and Board has no tabs.

## Corner radius (W2)

| Surface | Radius | Fluent default |
|---|---|---|
| Content: the sheet, panes, lists, rows, tables, the rendered-page frame | `radius.none` (0) | 8 |
| Overlays: flyouts, menus, tooltips, ContentDialog, TeachingTip, the Ctrl+K palette | `radius.none` (0) | 8 (`OverlayCornerRadius`) |
| Controls: buttons, text boxes, combo boxes, toggles, checkboxes, the palette field | `radius.control` (5) | 4 (`ControlCornerRadius`) |
| Chips (key hints such as `A`, `Ctrl`) | `radius.chip` (3) | — |
| The window | Windows decides | same |

## Overlays (W3)

- Flyouts, menus, tooltips, dialogs, teaching tips and the palette sit on `color.paper` with a 1 epx `color.control-border` edge (the 3:1 token; `color.rule` is too faint for an edge floating over paper). **No shadow, no acrylic, radius 0** (R5).
- ContentDialog and the palette keep Fluent's smoke layer: the dimmed window says the rest is unavailable, and it separates the overlay without a shadow.
- A dialog's buttons sit on paper under a hairline, not on Fluent's tinted command band.

## Density and rows (W4)

- Merge Fluent's **compact density** (`Microsoft.UI.Xaml/DensityStyles/Compact.xaml`): buttons, text boxes and combo boxes are 32 epx high.
- **Two list-row heights only** (W15 tokens):
  - `board.row-dense`, 32 epx: one line of `type.ui` (22 epx line) plus 5 above and below. History, AI calls, logs, sources, usage, credentials, every list that can reach thousands of rows.
  - `board.row-double`, 56 epx: the inbox row. The run in Fira Sans 600 on a 22 epx line, what it does or waits for in `type.label` (18 epx), `space.3` (8) above and below.
- **A 1 epx `color.rule` hairline under every row.** No zebra striping, no row box. A running run's row draws its progress as a 2 epx ink rule on that hairline's place (ink on `color.rule`), so the row keeps its fixed height (R12).
- **Tables** follow `charts.md` "Tables as charts": header row in `type.label`, `ink-2`, weight 400, with a 1 epx `color.ink` rule under it (R11); figures right-aligned (Fira Sans has tabular figures frozen in); text left-aligned; column gap `space.5` (16).
- **Lists with thousands of rows:** one `ListView` with its virtualizing `ItemsStackPanel` and a fixed item height from the tokens; `x:Bind` with `Mode=OneTime` where the value does not change and `x:Phase` for secondary text; no converters or formatting in bindings (the view model hands over finished strings, W13); no item transitions (W8). A table is a `ListView` whose item template is a `Grid` sharing column widths with its header. No DataGrid (the Toolkit DataGrid is unmaintained and brings a Fluent-1 look).
- Text fields use `type.ui` (15). The site's `font.size.control` (16) exists to stop iOS zooming on focus; that does not apply here.

## Type ramp (W5)

Board ships five static faces (`board/assets/fonts/`, copied as content to `Assets/Fonts/`): Fira Sans 400, 500 and 600 (tabular figures frozen in), Literata 400 (opsz 16) and Literata 700 (opsz 18). Each face is its own `FontFamily` resource. **Code never sets `FontWeight`**: on a single-weight face Windows would synthesise a fake bold. `ContentControlThemeFontFamily` (the default for every Fluent control) is Fira Sans 400; Segoe UI Variable never appears.

| WinUI style key | Fluent default | Board face | Size token (epx) | Line (epx) | Use |
|---|---|---|---|---|---|
| `CaptionTextBlockStyle` | Segoe 12 | Fira Sans 400 | `font.size.source` (12.5) | 18 | Hashes, ids, source lines, timestamps in meta |
| `NewsLabelTextStyle` (new) | — | Fira Sans 400 | `font.size.label` (13.5) | 18 | Second line of rows, column headers, meta lines, hints |
| `BodyTextBlockStyle` | Segoe 14 | Fira Sans 400 | `font.size.ui` (15) | 22 | Interface text, table cells, buttons, logs |
| `NewsNavTextStyle` (new) | — | Fira Sans 500 | `font.size.ui` (15) | 22 | Navigation items (the site's navigation weight, R4) |
| `BodyStrongTextBlockStyle` | Segoe 14 semibold | Fira Sans 600 | `font.size.ui` (15) | 22 | Run names in rows, group and section headings, failed or refused states |
| `NewsReadingTextStyle` (new) | — | Literata 400 | `font.size.body-s` (15.5) | 24 | Notes, Wrap text, preset descriptions, labelling quotes: anything read, not scanned |
| `SubtitleTextBlockStyle` | Segoe 20 semibold | Literata 700 | `font.size.headline-s` (18.5) | 23 | Detail-pane headings ("Publish home page curation v42"), dialog titles |
| `TitleTextBlockStyle` | Segoe 28 semibold | Literata 700 | `font.size.headline-l` (23) | 29 | Screen headings (Desk, Runs, Sources…) |
| `NewsFigureTextStyle` (new) | — | Fira Sans 600 | `font.size.figure` (28) | 32 | Key figures (tokens today, 7-day totals) |
| `NewsFigureSmallTextStyle` (new) | — | Fira Sans 600 | `font.size.figure-s` (24) | 24 | Figures in a digest line |
| `NewsWordmarkTextStyle` (new) | — | Literata 700, `color.brand` | `font.size.headline-s` (18.5) | 23 | "News Board" in the title bar |
| `TitleLargeTextBlockStyle`, `DisplayTextBlockStyle` | Segoe 40, 68 | not used | — | — | The lint rejects both keys |

- Line heights are the line-height token × size, rounded to whole epx, set with `LineStackingStrategy="BlockLineHeight"`. Tokens per style: Caption `source` (1.40), Label `label` (1.35), Body, Nav and BodyStrong `ui` (1.45), Reading `reading` (1.55), Subtitle, Title and Wordmark `heading` (1.25), Figure `figure` (1.15), Figure small `figure-s` (1.0). Five of these (`source`, `label`, `reading`, `figure`, `figure-s`) are in `typography.md` but not yet in `tokens.json`; they are added under `font.line-height` in the generator PR, so `winui.json` holds references only (W14).
- Key figures are Fira Sans **600**, as `typography.md` says (R11; the prototype used 500).
- **No third face, no monospace.** Logs, ids, hashes and raw JSON are Fira Sans (R11; the prototype used Consolas). Segoe Fluent Icons is allowed only as the glyph source for Fluent's functional icons (chevrons, close, overflow, the error glyph), never for words.
- Group headings ("Needs you", "Running"…) are sentence case in `BodyStrongTextBlockStyle`. No all-caps labels.
- **To confirm in spike:** Literata 700's ascenders are not clipped at `BlockLineHeight` 23 for 18.5 epx (spike item 3). Fallback: line 24.

## Colour roles (W6)

All values come from `color.*` in `tokens.json` (`$value` light, `news.dark` dark). Board adds one colour token, `color.live` (below), and no derived colour: no `color-mix`, no opacity tints for hover or press (R10).

| Role | Token | Where in Board |
|---|---|---|
| Content paper | `color.paper` | The sheet, overlays, dialogs, button rest fill, text box fill |
| Desk (chrome) | Mica base; Windows' solid fallback | Title bar, navigation pane |
| Wash | `color.wash` | Hovered and selected rows, hovered buttons, the state banner, note blocks (commentary, Wrap text), the preview canvas |
| Pressed | `color.rule` | Pressed buttons and rows |
| Hairline | `color.rule` | Row rules, the sheet edge, dividers, the progress track |
| Ink | `color.ink` | Text; ink rules (column headers, 2 epx section rules, the selected-row rule); checked, on and primary controls (the accent role) |
| Ink-2 | `color.ink-2` | Secondary text, column headers, chrome text other than the wordmark |
| Ink-3 | `color.ink-3` | Tertiary text on paper only (timestamps, hashes, source lines) |
| Control border | `color.control-border` | Borders of inputs and buttons, overlay edges |
| Focus | `color.focus` | The focus ring (W7) |
| Selection | `color.selection` | Selected text; the row the palette or a link just jumped to |
| Crimson | `color.brand` | Only the five jobs below |
| Error | `color.error` | Form errors: glyph and words |
| Live | `color.live` | The words of a running or healthy state, and only those: "Running" and "Healthy" on Docker, "Healthy" on Sources, "Running" in the Runs table (a run the status board calls stalled reads "Stalled" there, in ink: run.list has no stalled flag, so Runs takes it from the Desk's last status board), "Running." at the start of a Desk inbox row for a run that is not stalled, "Live" on Home versions (bold), "Service up" in the title bar |

- **Live states are green (Karthik's request, 2 Dec 2026).** A running or healthy state's words are `color.live` (`NewsLiveTextStyle`, `NewsLiveLabelTextStyle` through `BindFunctions.StateStyle` and `StatusStyle`). The word always says the state; the colour only repeats it, so colour is never the only signal. This is a status colour, not a data colour: the "no red/green" rule (principle 3) still holds for rises and falls, and nothing failed, stopped or unhealthy turns red (those stay ink, failures bold ink). Contrast: light `#1B7340` 5.3:1 on paper, 4.8:1 on wash; dark `#4FBF7D` 7.7:1 on paper, 6.7:1 on wash. A step's status ("Running, 41 of 120, 2 failed") stays ink, because the green would cover the failures in the same words.

- **The Windows accent never shows.** `SystemAccentColor` and its six steps map to `color.ink`; accent fills map to ink and text on accent to paper. A checked box, a switched-on toggle, the primary button and a focused text box's bottom line are ink.
- **Severity colours are not used.** `SystemFillColorCritical`, `Caution` and `Success` (and their background and InfoBar brushes; `SystemFillColorAttention` does not exist in Windows App SDK 2.7.0, so the InfoBar informational keys carry that role) map to ink or wash; only `Critical` maps to `color.error`, used for form errors alone.
- **Charts in Board** follow `charts.md` completely (R14): the crimson rule and tag, takeaway title, subtitle, source line, one highlight in `chart.highlight` (or `chart.neutral-highlight` when the subject fell), the rest in `chart.context`. The Desk time strip is an interface control, not a chart: no rule and tag, runs in `chart.context`, running in ink, failed in `chart.neutral`.
- **High contrast.** In a Windows contrast theme, the generated `HighContrast` dictionary points every News colour at a system colour (W14); Fluent's own contrast resources stay untouched.

### Crimson's jobs, exactly (R15)

The panel asked that crimson's job in Board be "marking what needs Karthik", and the brief asks for a small, fixed set. Board has one *status* job for crimson and keeps only the brand jobs the site already fixes in principle 2:

1. **Needs you.** The 2 epx rule at the left edge of every Needs you row, and the mark of a gate waiting on the Desk time strip. This is the only state crimson ever shows.
2. **The wordmark** "News Board" in the title bar.
3. **The current screen**: the selection indicator of the current navigation item (principle 2, item 5; the egui Board's current-screen underline).
4. **Form errors**: the error glyph and the words, in `color.error`.
5. **Charts**: the rule and tag and the one highlight, under `charts.md`.

Never crimson: counts and badges (the Needs you count is ink), group headings (the Needs you heading has the same 2 epx ink rule as the others, R9), failed, stalled or refused states (bold ink and words), the state banner, answers, toasts, the tray icon, progress, toggles, Approve or Reject, a credential test that failed, or anything meaning down, bad or urgent. The app icon's crimson tile (`identity.md`) sits outside the window and is the brand mark, not a state.

## Controls (W11, W12)

**Buttons** (R7)
- **Standard:** the site's secondary button. Paper fill, 1 epx `color.control-border`, radius 5, ink text, `type.ui`. Hover `wash`, pressed `rule`. Fluent's elevation borders (`ControlElevationBorderBrush`, `TextControlElevationBorderBrush`, `AccentControlElevationBorderBrush`, `CircleElevationBorderBrush`) are gradients; all become solid `control-border` (ink on accent controls).
- **Primary (`AccentButtonStyle`):** ink fill, paper text, at most one per screen. Hover: ink at 85% opacity (the site's rule, an opacity on the token, not a new colour). On the Desk it is "Approve and go to next"; on Start a run, "Start"; in Settings, "Save".
- **Text button:** underlined ink-2 text, for actions inside a sentence or table cell.
- Every command has words; an icon is optional and never alone. Key hints sit inside the button as chips (`Approve and go to next A`).

**Text boxes, combo boxes:** paper fill, 1 epx `control-border` on all sides, radius 5. Focused: Fluent's bottom line becomes 2 epx ink, and the focus ring shows on keyboard focus (never removed, R8).

**Toggles, checkboxes, radio buttons:** ink when on or checked, a paper knob or glyph; a `control-border` outline and an `ink-2` knob when off.

**A chosen item in a row of choices** (preview Rendered / Data / Raw, Light / Dark, Desktop / Phone, filters, label sets, Appearance): plain text with a 2 epx ink underline, weight 600 when chosen; not a filled segmented control.

**Lists:** hover `wash`; selected `wash` plus a 2 epx `color.ink` rule at the left edge (R9). Fluent's accent pill is off (`ListViewItemPresenter.SelectionIndicatorVisualEnabled="False"`; the rule is drawn in the item template). A selected Needs you row keeps its crimson rule. **To confirm in spike:** `SelectionIndicatorVisualEnabled` and the severity brushes exist under these names in 2.7 (spike item 5). Fallback: a `ListViewItem` style that sets the pill brush to transparent.

**Progress:** 2 epx, ink on `color.rule`. Indeterminate is the same bar moving. No ProgressRing for loads.

**The state banner (InfoBar, layout B's banner)** (R6)
- One banner, only while Board cannot act: connecting; the service is stopped (offers Start service); starting or stopping; running but unreachable (reason and Copy); not installed; a different build. Never for success and never for an answer.
- Docked at the top of the sheet, full width, under the title bar: `color.wash`, a 2 epx `color.ink` rule along its top, radius 0, no shadow, no icon (`IsIconVisible="False"`). Severity is always `Informational`; all severity brushes map to wash and ink.
- Title in `BodyStrongTextBlockStyle` states the state ("The service is stopped"), message in `type.ui`, one standard button.

**Answers** (R6). The service's reply to an action shows in `type.label` directly under the control that sent it, and stays until the next action there. A refusal is in bold ink, in words, with Copy: `color.error` is crimson and is kept for form-field errors only (crimson job 4), so a refusal never turns crimson. When the control has gone (Approve moved to the next gate, a dialog closed), the answer shows in the **answer line**: one line of `type.label` on paper with a hairline above it, at the foot of the sheet, replaced by the next answer. No toasts inside the window, no floating InfoBars.

**ContentDialog** (R13)
- Only for actions that cannot be undone: Cancel run, Reject a gate, Take out of the lineup, Roll back the home page, Delete a credential, Stop a container.
- Paper, radius 0, no shadow, smoke layer kept, `control-border` edge. `DefaultContentDialogStyle`, and `RequestedTheme` set from the page's `ActualTheme`: a dialog sits in the popup layer, outside the element whose theme Settings sets, and would otherwise open in Windows' theme.
- Title in `SubtitleTextBlockStyle`, asking with the object named ("Cancel Catchup r_51d2?"); one or two lines on what happens.
- **The safe button is the default and the ink one.** WinUI gives the default button the accent style, so `DefaultButton="Close"` makes "Keep running" ink and Enter-safe; the action ("Cancel run") is a standard button to its left (WinUI's order: primary, secondary, close). No red destructive style: the words carry it.
- Approve and Request changes need no dialog: the gate shows what is approved, and the subject hash binds the answer.

**TeachingTip:** only to point once at something new after an update ("Ctrl+K opens the palette"). Paper, `control-border` edge, radius 0, no shadow, tail kept. Title `SubtitleTextBlockStyle`, body `NewsReadingTextStyle`, button "Got it". Never for errors or status.

**CommandBar** (list toolbars): `DefaultLabelPosition="Right"`, transparent, no border; buttons rest without fill, hover wash, pressed rule; at most four primary commands, the rest in "More". A gate's Approve, Request changes and Reject are ordinary buttons, not a CommandBar.

**Rendered page preview (WebView2):** a 1 epx `color.rule` frame on the `wash` canvas, radius 0, no shadow. The page inside keeps its own design.

**Form errors:** the Segoe Fluent Icons error glyph (`E783`) and the words, both `color.error`, under the field. This closes the egui "no icon yet" item.

**Toasts and the tray:** Windows draws them. Words state what happened and what to do ("Frontpage r_9a1c waits for your approval"), no emoji, no exclamation marks. Toast actions open Board ("Review gate"); they never approve. Tray states are shapes, never colour (`identity.md`).

**Not used** (the Board lint rejects the names): `SettingsCard`, `SettingsExpander`, Expander as a card, card borders with a fill around content; `AcrylicBrush`, `DesktopAcrylicBackdrop`; `PersonPicture`, `RatingControl`, coloured `InfoBadge`, `ProgressRing` for loading, `ParallaxView`, `AnimatedVisualPlayer`, `TitleLargeTextBlockStyle`, `DisplayTextBlockStyle`. No middle-dot strings in labels: separate with spacing, commas or line breaks (`content-style.md`).

## App icon

Karthik chose direction B on 2 Dec 2026: paper, the chart's ink hairline with the crimson tag at its left end, and a Literata Bold "N" in ink, the same rule and tag every News chart carries. At 24 px and below the hairline is dropped and the tag and "N" grow, so both still read. `board/tools/icons.py` draws every size from the tokens and the packaged font (`python board/tools/icons.py`); never edit the PNGs by hand.

## Focus (W7)

- `FocusVisualKind` stays **HighVisibility**: outer rect `color.focus` at `border.focus` (2 epx), inner rect `color.paper` at 1 epx (the site's offset, drawn the Windows way). `FocusStrokeColorOuterBrush` and `FocusStrokeColorInnerBrush` map to them.
- The ring takes the radius of what it surrounds: 5 on controls, 0 on rows and panes.
- List and inbox rows take focus as a whole row, one target each. Arrow keys, J and K move selection and focus together.
- The ring shows on keyboard focus only (Fluent's behaviour) and is never removed.

## Motion (W8)

| Motion | Status | Why |
|---|---|---|
| Control state changes (hover, pressed, checked) | Kept, Fluent's 83–167 ms | Direct response to the pointer |
| Flyout, menu, tooltip open | Kept, Fluent's default (fade and short slide, under 200 ms) | A response to an action; retemplating every popup to drop the slide costs more than it gives |
| ContentDialog and palette open and close | Kept (Fluent scale and fade) | Shows the window behind is now blocked |
| Navigation indicator sliding between items | Kept | Confirms which screen opened. Fluent animates it in code; the one accepted exception to the 200 ms ceiling |
| Page transitions (`NavigationThemeTransition`, drill-in, entrance) | **Removed**: `SuppressNavigationTransitionInfo` on every `Frame.Navigate` | The 100 ms screen-switch budget; ~300 ms of motion nobody asked for |
| List item transitions (add, delete, content, reorder) | **Removed**: empty `ItemContainerTransitions` on every `ListView` | Rows arriving from the service would move on their own |
| Entrance, connected animations, parallax, implicit animations | Not used | Principle 9 |
| Board's own (expanding a preview, an answer appearing) | `motion.fast` (120 ms) or `motion.base` (200 ms), opacity only | The site's values |

When Windows' "Animation effects" is off (`UISettings.AnimationsEnabled == false`), WinUI turns its theme animations off and Board's own animations jump to their end state.

## High DPI and the window (W9)

- Per-monitor DPI awareness v2. **One token px is one effective pixel (epx)**; Windows scales 100–400%.
- Hairlines are 1 epx with layout rounding on; at 125% and 150% they round to 1 or 2 physical pixels. Never 0.5 epx; never `RenderTransform` scaling.
- Icons are vector (Segoe Fluent Icons; the app icon set in `identity.md` supplies every MSIX scale, 100–400%, and the unplated variants).
- Moving between monitors re-lays out without a restart. CI screenshots cover 100%, 150% and 200%.
- **Smallest window 720 × 480 epx** (`board.window-min-width`, `-height`).
- **Title bar:** WinUI `TitleBar` with `ExtendsContentIntoTitleBar`, tall, 48 epx (`board.titlebar`), on Mica. Left to right:
  - the wordmark "News Board" (`NewsWordmarkTextStyle`, crimson) with `space.5` before it (R3: the full name, not "Board" alone as `identity.md` proposed: the title bar is where the brand sits, and "Board" alone is ambiguous in Alt+Tab);
  - the palette field, centred in the space between wordmark and status, filling it up to `board.palette-max-width` (560 epx; Karthik, 2 Dec 2026: it had sat at its placeholder's width): "Search runs, pages and commands" ("Search" below 960 epx, where the long one would clip) with `Ctrl` `K` chips;
  - the status in words, `type.label`, `ink-2` (`color.live` while the service is up): "Service up" and, when it matters, "Docker healthy";
  - Windows' caption buttons, foreground `color.ink`, hover `color.wash` (close keeps Windows' own red hover: it is the OS's control), pressed `color.rule`, inactive foreground `ink-2` (never `ink-3`, which does not sit on Mica), background transparent, all in **Board's** theme, not Windows': with content in the title bar Windows draws them in its own theme, so a light Board under dark Windows had white glyphs (Karthik, 2 Dec 2026). `MainWindow.PaintCaptionButtons` sets them from swatches at start, on every theme change of the window and when Windows' colours change; in a contrast theme Windows' own colours stand.
  - Nothing else: no app icon (the taskbar shows the tile), no hamburger, no global Back, no theme button (R2). Theme lives in Settings and the palette.

## Navigation (W10)

- **Left pane, always open, words only** (R4). `PaneDisplayMode="Left"`, `IsPaneToggleButtonVisible="False"`, `IsBackButtonVisible="Collapsed"`, `IsSettingsVisible="False"`. Width 168 epx (`board.pane-nav`).
- Items are `NewsNavTextStyle` (Fira Sans 500, 15) in ink. Hover `wash`. The selected item has **no fill and no weight change**; the indicator is `color.brand`.
- A count follows its item at the right edge in ink figures, never in a chip: "Desk 8" (open Needs you items), "Credentials 2" (credentials to fix). Tooltips say it in words ("8 items need you").
- The indicator keeps Fluent's shape (a 3 × 16 epx bar in Left mode, an underline in Top mode); a square 2 epx rule would need a copy of a private template. Its colour carries the News rule.
- **To confirm in spike:** a `NavigationViewItem` with no icon in Left mode does not keep an empty 48 epx icon column (spike item 1). Fallback: set the icon column to 0 through the `NavigationViewItemPresenter` resources, not a template copy.
- **Below 960 epx** (`board.stack-below`) the pane becomes `Top`: the same words with the crimson underline; the upkeep group goes under "More", which carries the indicator while one of its screens is open (V4).

## Numbers, dates and times (W13)

- **One formatting culture, not the laptop's.** Every number and date goes through one `NewsFormat` class built from a clone of `CultureInfo.InvariantCulture` with `NumberFormat.NegativeSign = "−"` (U+2212). Comma thousands: `167,045`, **never the laptop's en-IN lakh grouping** (`1,67,045`). Never `CurrentCulture`; CA1304, CA1305 and CA1307 are errors in the Board project.
- Formats follow `content-style.md`: thousands `1,204,330`; percentages `2.4%` (the source's digits for rates); signed changes in compact columns `+12.9%`, `−7.1%`, sign from the value by code, never coloured; ranges with an en dash `08:00–11:00`; approximations "About". No middle dots.
- **Cost** in the currency the provider bills (`$1.92`), labelled "Est." where it is an API-equivalent estimate. Never converted to rupees.
- **Times in India Standard Time.** Board shows every time in the Rota time zone from the status board (`rota.time_zone`, `Asia/Kolkata`), not the laptop's zone, converted with `TimeZoneInfo.FindSystemTimeZoneById`. If unset, Windows' local zone. The zone is named once per screen at the top of anything that lists times ("Times in IST", or in a heading "08:40 IST"), not after each time. A time from a source that is explicitly UTC keeps "UTC".

| When | Format |
|---|---|
| Today | `16:02` (24-hour) |
| Earlier this year | `12 Nov 16:02` |
| Earlier years | `12 Nov 2025 16:02` |
| Full dates in headings | `Tuesday 1 December 2026` (no comma) |
| Waits and durations | `42 s`, `12 min`, `2 h 5 min`, `3 days` |

- Relative times ("waiting 12 min") update from one shared one-minute timer, so idle CPU stays near 0%.
- Hashes and ids in `CaptionTextBlockStyle` (Fira Sans, no monospace); full length where an answer binds to it (the gate's subject hash), the short run id elsewhere (`r_9a1c`).

## Information architecture

Ten screens in two groups. The daily group is at the top of the pane; the upkeep group sits at its foot (`FooterMenuItems`) under a hairline.

| Group | Screen | Answers |
|---|---|---|
| Daily | **Desk** | What needs me, what is running, what is next, what it cost today |
| | **Runs** | Every run, newest first; one run's steps, AI calls, log and Wrap |
| | **Start a run** | Each preset, what it does, due and heavy markers, its form |
| | **Sources** | Each source's health, last success, key state, on or off, Probe |
| | **Usage** | The last 7 days: tokens against the cap, by preset, model and step |
| | **Labelling** | Judge items and story pairs, one at a time |
| Upkeep | **Home versions** | Curations of the home page, which is live, roll back |
| | **Credentials** | Each credential's state, last use and last test; set, replace, test, delete |
| | **Docker** | Containers, state and health; start and stop |
| | **Settings** | Appearance, schedules (Rota), service, log, updates (Board and the service) |

### The Desk

The Desk is the default screen and opens at start. Top to bottom:

1. **Today band**, under the screen heading. Heading row: "Desk" (`TitleTextBlockStyle`), then in `type.label` `ink-2` the date and time with the zone ("Tuesday 1 December 2026, 08:40 IST") and "Since you were last here (23:12): 1 finished, 1 failed, 3 gates opened". Below it, side by side:
   - **The time strip** (the panel's change, from direction C): 36 hours, from 12 hours ago to 24 hours ahead, with a "Now" line in ink. Lanes "Heavy", "Light" and "Releases" (Diary releases, tier 1 with a 2 epx tick). Past runs in `chart.context`, the running run in ink with its estimated end dashed, a failed run in `chart.neutral` with "Salvage failed 07:44" in bold ink, scheduled runs as dashed outlines, a gate waiting as a crimson tick and dotted crimson line from when it opened to now (crimson job 1). Hour labels every 3 h (every 6 h when the strip is under 700 epx). Clicking a run selects it in the inbox, or opens it in Runs.
   - **Spend**: "AI tokens today", the figure (`NewsFigureTextStyle`), a 6 epx meter (ink on `color.rule`) with a 1 epx ink-2 tick where the gate reserve starts, "of 3,000,000 cap, 13.7% used", the reserve and reset time in `CaptionTextBlockStyle`, then "Est. cost $1.92" in ink-2 with "(API-equivalent; you pay a subscription)".
   - A 1 epx rule under the band.
2. **Inbox** (left) and **detail** (right), separated by a 1 epx rule.
   - **Next line** at the top of the inbox: "Next" in caption, then one sentence ("Review Frontpage r_9a1c, publish approval") with its button, and "Start a run".
   - **Groups** in attention order, each headed in `BodyStrongTextBlockStyle` under a 2 epx ink rule, with its count and order in `type.label` ("8 waiting, oldest gate first"): **Needs you** (gates oldest first, then forms, then paused runs, then open failures, then credential warnings, which link straight to their Credentials row), **Running** (stalled first), **Lineup**, **Recent**. Empty groups are left out; with nothing in Needs you, one quiet line says so and when the next gate is likely.
   - **Where each group comes from.** Gates, forms and paused runs are the status reply's `waiting` (kinds `gate`, `form`, `paused`), as in today's Board (`logic::inbox`). A **paused run** row reads "Paused. Edition r_8e44 at Write pages" and its detail offers **Resume** (primary) and Cancel…. Running is `running`, Lineup is `queued`. Credential warnings come from the credentials status read.
   - **An open failure** is a failed run (from `problems.failed_runs`) that is **newer than the last successful run of the same preset**. It enters Needs you when the run fails, and leaves it by itself when a later run of that preset finishes, so a fix is the acknowledgement and there is no dismiss button to forget. A failure that a later success has superseded moves to Recent, in bold ink with no crimson rule. Each `failed_runs` item carries `superseded_by`: null, or `{run, finished_at}` of the newest later run of the same preset that succeeded (`run` is a short id), computed in `news-chief`'s status board from the runs table. Open means `superseded_by` is null.
   - **Recent** (the last 7 days, finished, failed, skipped and cancelled, newest first) is not in the status reply, which carries failures only. Board reads it with the existing `run.list` read (`news-chief` `board::run_list`), limited to 7 days and 20 rows, refreshed when the status reply's run counts change rather than on every poll.
   - **Rows** are `board.row-double`: bold run or subject, right-aligned wait or time in caption `ink-3`; second line "Gate. Publish approval: curation v42". Needs you rows carry the crimson rule.
   - **Detail** by kind:
     - *Frontpage gate:* the **stage** (preview bar: Rendered / Data / Raw; for Rendered, Light / Dark and Desktop / Phone; "Hide the inbox" for proofing, key P) with the WebView2 page on the wash canvas, beside the **decision column**: heading ("Publish home page curation v42"), meta line (preset and run, gate, round, waiting), "Answer bound to 9c1e5d7a40b2, recomputed from the fields it covers" in caption, Note, then **Approve and go to next** (primary, A), **Request changes** (C, needs a note), **Reject…** (dialog), the key hints and "3 gates open. Approving moves to the next one."
     - *Errata gate:* heading, meta, hash; the reader's report in `NewsReadingTextStyle`; the proposed fix as a three-column table (field, now, proposed); the source check line; then the same decision block.
     - *Huddle form:* the questions one per row with their answers, then Send.
     - *Run* (running, lineup, recent, failed): heading "Catchup r_51d2", meta ("Running, started 07:00, estimated end 11:40, 40 of 112 pages"), failure reason in bold ink under a 2 epx ink left rule with Copy, Pause and Cancel…, the step timeline (one `board.row-dense` row per step: name, a bar on the run's time span, status words), then tabs AI calls / Log / Wrap.
     - *Credential warning:* what is wrong, since when, what it stops, and "Open its row in Credentials".
3. **Answer line** at the foot of the sheet (W11).

**Built 1 Dec 2026 (Desk PR), decisions D1–D7** (each can be overruled by id):
- **D1** Every time on the Desk, the strip's Now line included, is as of the status board's `as_of` in its `time_zone`, not the laptop clock: the 15-second poll keeps it current and screenshots are repeatable.
- **D2** A run's lane on the strip comes from `run.presets` (`heavy`), read once. Scheduled starts are a 12 epx dashed outline at their start time (no duration is known); the running run has no dashed estimated end yet (no estimate in the contract).
- **D3** Credential warnings are `credential.list` items that are not set. (The fake Bureau's `quiet` scenario sets them all, `all_set`, so the empty Needs you state is screenshotted.)
- **D4** Spend is `usage.bureau_today` against `usage.cap_today` (the cap counts Bureau tokens); the cost is today's `est_cost_usd` from `usage.history`, labelled with its `cost_note` verbatim instead of "(API-equivalent; you pay a subscription)".
- **D5** The gate detail has no rendered page stage: ADR 0019 §6.4 rules out WebView2, so the decision column shows the summary and every key and value of the hashed subject as text ("What your answer covers"). P (proofing) waits for the stage.
- **D11** (7 Dec 2026, #201; overrule it if you disagree) A **Frontpage gate** (its preview has `url`, `sha256` and four `views`) shows "The home page with this draft" **below the decision buttons** (so Approve and every field the answer covers stay in view at 1280 x 800; CI checks it): one screenshot at a time in a 1 epx rule frame on the wash, with two rows of choices, Light / Dark (this window's theme first) and Desktop / Phone, and a caption ("Light, desktop, 1,440 by 900"). Board takes all four with a headless Microsoft Edge (ADR 0019 §6.4, not WebView2); the page is only ever an `http` page on this computer. They show only when the page's `X-News-Preview` equals the gate's `sha256`. While they are taken the section says so; if the header is different or missing, Edge is missing or the page does not load, it says why in bold ink and **Approve is off** (Request changes and Reject stay on, since neither publishes). A load failure is tried once more by itself; after any refusal that can change (a failure, another draft, no header) a **Try again** button takes them again, and the message says `news home preview <draft id>` puts the draft back on the preview server. Approve turns on, after the usual second, once all four have loaded. The screenshots are taken once per gate version (a refresh that brings the same gate keeps them; another row stops the browser). The fake Bureau's `home-preview` scenario shows it (CI shots `desk-home-preview-*` with the hashes matching, `desk-home-preview-stale-*` with another hash). P (proofing) is still waiting.
- **D6** Group headings are rows of the one inbox list (same 56 epx, disabled so focus and J/K skip them), so the inbox virtualizes as one list.
- **D7** The first load selects the first Needs you item; after Approve the selection moves to the next gate in the list, else stays.
- **D8** Below a 640 epx window height (the 720 × 480 minimum) the Today band folds into one spend line ("AI tokens today 1,840,000, no daily cap"; the strip goes, the inbox carries its runs) and the Next line keeps only its buttons, so at least three inbox rows stay in view; CI fails otherwise. Strip labels go only where they fit whole: inside a running bar (paper on ink) ending before Now, or in free space beside their mark on its side of Now; otherwise they are left out. Nothing covers a mark, and no label covers another: failed runs' labels are placed first, and each label placed counts as taken for the next. An hour label next to Now, or one that would run past the strip's right edge, is left out. The self-test and the screenshot harness fail when two strip labels overlap or one is cut. The spend meter shows only when a cap is set and the figure known.
- **D9** The state banner is a docked grid in the InfoBar's place (wash, 2 epx ink top rule, radius 0, title and reason in ink, one standard button: Copy), because Fluent's InfoBar template keeps its rounded border. The Fixture build says "Fixture data, not the Bureau:" before the title-bar status words instead of a second bar (ADR 0019 §6.5's permanent notice, moved), so banner and status never disagree and the minimum window keeps its height. Below 960 epx the title bar's words shorten so the palette field keeps a usable width: the notice drops "not the Bureau", and while the banner is open (it sits directly below and says the state in full) the status words step aside. The Desk's Today band (strip and spend) shows only once a status board has been read: before that, an empty strip with a lone Now line and a blank gap said nothing.
- **D10** (2 Dec 2026, overrule it if you disagree) A **plan gate** (Edition's and Catchup's `plan`) reads in words, not as fields: "12 pages to write.", "Chunks: 4.", "Estimated tokens: 1,500,000." ("not known yet" when the estimate is null), then one line per reason a story was skipped ("9 stories skipped: no data points yet (cb-fed has no rate series source yet). For example policy:fed:2026-10-28."); a plan with no pages says "Nothing to write." and why, and "Approving ends the run without writing anything." Approve is then "Approve and end the run", still allowed (it only ends the run) but a plain button, not the primary one. The hash line is small caption: "Answer bound to <hash>, recomputed from the fields it covers." Every field the hash covers (`subject_hash`, `subject_items`, `whole_subject`, `text`, and the rest) is still listed, behind the tick "Show every field the answer covers", so nothing hashed is hidden (ADR 0019 §6.4); any other gate lists them at once, as before. The fake Bureau's `empty-plan` scenario shows this state (Catchup `r_c7p2`, nothing to write, three groups of skipped stories).

**Visual fix round, 1 Dec 2026, decisions V1–V11** (from the CI screenshot review of PR #173; each can be overruled by id):
- **V1** Runs never ends a figure in an ellipsis. Beside the detail the list is 464, 500 and 560 epx (sheet under 1100, under 1500, wider) and shows Run, Started and Result; Took and Tokens show only when the list fills the sheet (stacked), and otherwise sit in the detail as "Took 2 h 59 min, 2,061,000 AI tokens" under the meta line. Only the Run name may end in an ellipsis, as a last resort.
- **V2** Runs opens a run on its first load: the newest failed run in the list, else the newest run, so the detail is never an empty pane. The fake Bureau's `failures` scenario lists and shows the Desk's failed Flash `r_z3t6` (fixtures `run.list` `recent_with_a_failure`, `run.show` `failed_flash`).
- **V3** Tables (Credentials, Sources, Runs): the header and the item template have the same column definitions, and rows stretch to the header's width (`NewsTableRowStyle`: no inset margin, radius 0). Text columns wrap; figure and date columns are fixed and wide enough for a whole "12 Nov 16:02". A table wider than its pane scrolls sideways in its own area with the first column fixed (Credentials from 840 epx, Sources from 928). Sources' Health is the star column, and Turn on or off and Probe sit in the source's own cell, so they stay in view.
- **V4** Top navigation (below 960 epx) keeps the daily screens in view: the upkeep group moves under a "More" item after them (a hierarchical item that opens a menu and is never a screen), and while an upkeep screen is open the crimson indicator sits on "More". In Left mode the group is back at the pane's foot.
- **V5** An empty Usage window is one plain line, "No AI calls recorded in the last 7 days." (the reply's window), with no figures, chart or tables. With no daily cap the chart's takeaway is the busiest day ("Tue 1 Dec counted the most tokens: 2,232,000"), which is then the one highlight.
- **V6** Refresh is called "Refresh" and sits at the right of the heading row on every screen that has one (Runs, Docker, Settings; on Settings after Save).
- **V7** At the 720 × 480 minimum, every list screen keeps at least three whole rows of its first list in view (all of them when it has fewer): Runs, Start a run, Sources, Home versions, Credentials and Docker, besides the Desk's inbox (D8). Usage opens with its chart, so it is not checked. CI fails otherwise.
- **V8** A row of choices is Fluent's `SelectorBar` with its item retemplated in `NewsStyles.xaml`: the words, and a 2 epx ink underline with Fira Sans 600 on the chosen one (`Choices.Mark`). No pill, no fill.
- **V9** A credential's last refusal is in words under its name, in bold ink: "Refused 1 Dec 09:40: unauthorised (HTTP 401)" (the time is when it was last sent; with no send time recorded, "Refused: unauthorised (HTTP 401)"). Codes without words show as "HTTP 418"; others with spaces for underscores.
- **V10** Start a run stacks below 960 epx like the other two-pane screens: the presets fill the sheet, a preset opens its form with "Back to presets" (Esc and Alt+Left; Esc leaves a text field first). Start and Queue sit under the form's scrolling area, so they are always in view. The chosen preset has the 2 epx ink rule at its left edge, full width, radius 0. Below 640 epx of height a preset's description folds to one line in the list (D8); the form shows it whole.
- **V11** Lines with no words take no room (answers, refusals, empty notes), and an empty list says so once, in its own place (Home versions drops the service's matching summary). Docker's note wraps under its container's name instead of having a column, so no width drops it. Single-column screens sit at the sheet's left gutter and fill up to their cap (a grid column capped by the token), never centred.
- **V12** The selected row of the Runs and Credentials tables has the wash and the 2 epx ink rule at its left edge (R9), like the Desk's inbox and Start a run's presets. Their rows are not view-model objects, so the page shows the rule from the container's selection (`Views/Choices.cs`, `SelectedRule`). In a table scrolled sideways the rule scrolls with its row.
- **V13** Runs shows a run's detail only from a `run.show` reply about that run (its short id or uuid); a reply about another run closes the detail and says so. The fake Bureau's `run.show` answers about the run asked for, or `not_found`. The fixtures' afternoon has Huddle `r_h5n3` waiting at its calibration form (`status` and `run.show` `waiting_at_the_calibration_form`), so the Desk's Needs you, the self-test and the Start a run screenshots draw a form; the screenshot harness opens Start a run on that preset.
- **V14** A visit to Start a run whose reads change nothing keeps the preset rows and what was typed in them; only an answer (Start, Queue, Send answers) resets the fields to their defaults. Rebuilding the list on every visit cost most of the 100 ms switch budget.

**Settings, Updates, 2 Dec 2026, decisions U1–U4** (ADR 0019 §10.3; each can be overruled by id):
- **U1** Updates is a Settings section like the others (a `SelectorBar` item, a 2 epx ink section rule): "Checked 14:05 IST." with Check for updates (standard button), then two blocks under Level 2 headings, Board and The service, each with "Installed: …" and "Latest: …" lines in `type.label` and its H-tier button (Update Board, Update the service: standard, never default, guard-armed, off while anything runs). Below them the step in words ("Downloading news.exe: 12.4 MB of 31.4 MB."), a 6 epx ink-on-rule meter while a download of known size runs, then the answer (ink-2) or the refusal (bold ink), both polite live regions. No crimson: an update is not something that needs Karthik.
- **U2** Board checks once at start, after the first status read, quietly: a failure only fills the "Latest: not known. …" lines. When either is newer, the Desk shows one `type.label` ink line under its date line ("Updates are ready for Board and the service: Settings, Updates."); the 720 × 480 window still keeps three inbox rows (CI checks it).
- **U3** "Newer" for the service means the channel's commit is not the one the service runs, or the service was built without a commit id (`+dev`); a service that is not reachable is never offered an update.
- **U4** During the restart after Update the service, the title bar says "Service restarting" and the banner "The service is restarting with its update" for up to 10 minutes instead of "Service not reachable".

### Screen layouts at 1100, 1440 and 1920 epx

Widths are window widths. The pane takes 168 and the sheet edge 1, so the sheet is 931, 1271 and 1751 epx wide. Sheet gutters are `space.7` (24) at 1100 and `layout.gutter-desktop` (32) from 1440. Single-column screens cap their content at `layout.container` (1120); reading columns and forms at `layout.article` (720).

| Screen | 1100 | 1440 | 1920 |
|---|---|---|---|
| **Desk: band** | Strip and spend side by side, spend column 240; strip ~620, the same 36 hours with 6-hour labels | Spend 280; strip ~900, 3-hour labels | Spend 280; strip ~1400, 3-hour labels |
| **Desk: inbox** | 320 | 360 | 400 (28% of the sheet, clamped 320–400) |
| **Desk: gate detail** | 611 wide: the decision column sits **above** the stage (heading, hash, buttons first, so Approve is in view without scrolling); preview Phone width by default; P hides the inbox and gives the stage the full 931 | Stage and decision column side by side, decision column 300; preview Phone by default | Decision column 320; stage ~1030, preview Desktop (1440 page scaled to fit) by default |
| **Desk: run and errata detail** | Fills 611 | Text capped at 720; the step timeline fills the pane | Same; timeline fills up to 1120 |
| **Runs** | List 464 (dense table: Run, Started, Result; Took and Tokens in the detail, V1) and detail 467 | List 500, detail 771 | List 560, detail 1191 (text at 720) |
| **Start a run** | Presets 320 (rows grow to show the whole description; 11 presets need no virtualizing), form 611 (fields at most 560) | Presets 360, form capped at 560 | Presets 400, form capped at 560 |
| **Sources** | One table, sheet width; Health is the star column and wraps (V3) | Table at 1120 | Table at 1120, left-aligned to the gutter |
| **Usage** | Figures row (3 figures), chart full width, then By preset, By model, By step stacked | Figures, chart (at most 900), the tables two side by side | Same as 1440, at 1120 |
| **Labelling** | One item, column 720 | 720 | 720 |
| **Home versions** | Table, at most 900 | 900 | 900 |
| **Credentials** | Table sheet-wide, Used by and Stored in wrap | Table at 1120 | Table at 1120 |
| **Docker** | Table, at most 980 | 980 | 980 |
| **Settings** | Sections under 2 epx ink rules; forms 720, tables 1120; Save (primary) at the right of the heading when something changed | Same | Same |

**Below 960 epx** the navigation moves to Top and every two-pane screen stacks: the list fills the sheet, and selecting an item drills in to the detail with "Back to the inbox" (or "Back to runs") at its top; Esc and Alt+Left go back. Gate detail stacks the decision column above the stage. Nothing is drawn past the window; a table wider than its pane scrolls sideways inside its own area with the first column fixed.

## Keyboard map

Single keys act only when focus is not in a text field. High-tier actions bound to a key (Approve, Request changes) act on what is on screen and bind to its hash; nothing that cannot be undone has a single key.

| Where | Key | Does |
|---|---|---|
| Anywhere | Ctrl+K | Opens or closes the palette |
| | Ctrl+1 … Ctrl+6 | Desk, Runs, Start a run, Sources, Usage, Labelling |
| | Ctrl+, | Settings |
| | Esc | Closes the palette or dialog; leaves proofing; leaves a text field; goes back in a stacked layout |
| | Alt+Left | Back, in a stacked layout |
| Palette | ↑ ↓, Enter, Esc | Move, open, close. Search covers run ids, presets, page ids and titles, corrections and screens. It opens the control for a high-tier action (Start, Approve, Cancel, settings); it never sends one |
| Desk | J or ↓ | Next inbox item |
| | K or ↑ | Previous inbox item |
| | A | Approve the selected gate and move to the next gate |
| | C | Request changes on the selected gate (asks for the note first if it is empty) |
| | P | Proof: hide or show the inbox beside a Frontpage gate |
| | Enter | Opens the selected item (stacked layout) |
| Labelling | P, F | Pass, Fail (judge items) |
| | S, D | Same story, Different (pairs) |
| | K | Skip |
| | Backspace | Re-open the previous item to change its label |
| Dialog | Enter | The default, safe button |

P and K mean different things on Desk and in Labelling; each screen has its own keys and the hints next to the buttons say which. Shortcuts are listed in the palette ("Keyboard shortcuts") and in `docs/board-guide.md`.

## Token generation (W14, W15)

Values are never copied by hand into XAML or C#. **Built 1 Dec 2026: `tokens.json` has the `board.*` and five `font.line-height` tokens below, and `build.mjs` (code in `winui.mjs`) writes `board/src/NewsBoard.App/Themes/NewsTokens.g.xaml`.**

**Inputs.**
1. `design/tokens/tokens.json`: the values, unchanged as source of truth.
2. `design/tokens/winui.json`: **references and WinUI names only, no values.** Four sections:
   - `fluent`: Fluent resource key → token path, or the keyword `transparent`.
   - `faces`: face id → font file and the family name inside it.
   - `styles`: style key → face, size token, line-height token (and `foreground` for the wordmark).
   - `highContrast`: News colour token → Windows system colour key.
   Changing a value means changing `tokens.json`. Changing what a Fluent key means is a design decision: change `winui.json` and add a decisions-log row.

**Tokens added to `tokens.json`** (so that `winui.json` stays references-only):

| Token | Value | Use |
|---|---|---|
| `board.row-dense` | 32px | Single-line rows |
| `board.row-double` | 56px | Inbox rows |
| `board.titlebar` | 48px | Tall title bar |
| `board.pane-nav` | 168px | Navigation pane |
| `board.window-min-width` | 720px | Smallest window (equals `layout.article`) |
| `board.window-min-height` | 480px | Smallest window |
| `board.stack-below` | 960px | Below this, Top navigation and stacked panes |
| `font.line-height.source` | 1.40 | From `typography.md` |
| `font.line-height.label` | 1.35 | From `typography.md` |
| `font.line-height.reading` | 1.55 | Literata reading text in Board |
| `font.line-height.figure` | 1.15 | From `typography.md` |
| `font.line-height.figure-s` | 1.0 | From `typography.md` |

`tokens.css` gains them harmlessly. No new colour, font or motion token.

**Output.** `bun run tokens` (`design/tokens/build.mjs`) writes, besides `tokens.css`, **`NewsTokens.g.xaml`**, a WinUI `ResourceDictionary`, to the Board app's `Themes/` folder (one path constant in `build.mjs`; the folder the Board ADR names).

| From | To XAML | Where | Example |
|---|---|---|---|
| Each `color.*` and `chart.*` leaf | `<Color x:Key="News{Path}Color">#FFRRGGBB</Color>` and `<SolidColorBrush x:Key="News{Path}Brush" Color="{StaticResource News{Path}Color}"/>` | `ThemeDictionaries`: `Light` takes `$value`, `Dark` takes `news.dark` or else `$value`; `HighContrast` brushes point at `{ThemeResource <system key>}` from `highContrast` (unmapped tokens get `SystemColorWindowTextColor`) | `color.ink-2` → `NewsInk2Brush`; `chart.cat.1` → `NewsChartCat1Color` |
| `{Path}` | PascalCase of the path, `color` group dropped, `-` removed | — | `color.control-border` → `NewsControlBorder` |
| `font.size.*`, `space.*`, `border.*`, `layout.*`, `board.*` dimensions (rem × 16; `ch` skipped) | `<x:Double x:Key="News{Group}{Name}">` | Top level | `space.5` → `NewsSpace5` = 16 |
| `radius.*` | `<CornerRadius x:Key="NewsRadius{Name}">` and `x:Double` `NewsRadius{Name}Value` | Top level | `NewsRadiusControl` = 5 |
| `border.*` also | `<Thickness x:Key="NewsBorder{Name}Thickness">` | Top level | `NewsBorderHairlineThickness` = 1 |
| `motion.*` | `x:Double` `NewsMotion{Name}Ms` and a TimeSpan `x:String` `NewsMotion{Name}` | Top level | `NewsMotionFast` = `0:0:0.120` |
| `winui.json` `faces` | `<FontFamily x:Key="NewsFont{Face}">ms-appx:///Assets/Fonts/{file}#{family}</FontFamily>` | Top level | `NewsFontSans600` |
| `winui.json` `fluent` | Type from the key's suffix: `…Brush` → `SolidColorBrush` (Transparent for `transparent`), `…Color` → `Color`, `…CornerRadius` → `CornerRadius`, `…FontFamily` → `FontFamily` (the value names a `faces` entry, `faces.sans-400`) | Colour keys in `Light` and `Dark` only (Fluent's contrast resources untouched); others top level | `SystemAccentColor` → ink per theme |
| `winui.json` `styles` | `<Style x:Key="{key}" TargetType="TextBlock">` with `FontFamily`, `FontSize`, `LineHeight` = round(size × line height), `LineStackingStrategy="BlockLineHeight"`, and `Foreground` where given | Top level | `BodyTextBlockStyle` → Fira 400, 15, 22 |

Keys in `tokens.json` order, then `winui.json` order; two-space indent, LF; first line `<!-- GENERATED from tokens.json and winui.json by build.mjs. Do not edit by hand. -->`.

**Wiring.** `App.xaml` merges, in order: `XamlControlsResources`, `Compact.xaml`, `NewsTokens.g.xaml`, then a small hand-written `NewsStyles.xaml` (row templates, the banner, the 2 epx rules) that refers to generated keys only.

**Checks.**
- CI runs `bun run tokens` and `git diff --exit-code` on `tokens.css` and `NewsTokens.g.xaml`.
- `build.mjs` fails on a `winui.json` reference to a missing token and on a colour that is not `#RRGGBB`.
- A Board test checks every `fluent` key exists in the pinned Windows App SDK's `generic.xaml`. **To confirm in spike:** the resource type Fluent uses for each key (for example `x:String` or `Duration` for animation durations), checked against `generic.xaml` (spike item 2); the generator follows Fluent's type.
- A Board test resolves each `NewsFont*` family at startup. **To confirm in spike:** the family names after `#` (static Latin subsets may carry "Fira Sans SemiBold" as the legacy family name; spike item 4); `convert.py` prints them.
- The Board lint, outside the generated file: no `#RRGGBB`, `Colors.` or `Color.FromArgb` in XAML or C#; no `FontFamily=`, `FontSize=` or `FontWeight=` literals; none of the "Not used" names. C# that needs a colour (caption buttons, Win2D charts) reads it from resources by key.

## Spike checklist

The five items above marked "to confirm in spike", in one place:

1. Icon-less `NavigationViewItem` in Left mode keeps no empty 48 epx icon column on WinAppSDK 2.7 (Navigation).
2. Fluent's resource types for every `winui.json` key match what the generator emits (Token generation).
3. Literata 700 at 18.5 epx is not clipped at `BlockLineHeight` 23 (Type ramp).
4. The font family names after `#` in the generated `FontFamily` values (Token generation).
5. `SelectionIndicatorVisualEnabled` and the severity brushes exist under these names in 2.7 (Controls).

## Reconciliation, 1 Dec 2026

Conflicts between the rules draft, the prototype, the identity draft and the panel, and how each was settled. The prototype at `board-reimagine-drafts/prototype/index.html` was updated to match.

| Id | Conflict | Decision | Why |
|---|---|---|---|
| R1 | Backdrop: rules Mica (base); prototype Mica Alt | **Mica base**, chrome only | Mica Alt is for tabbed title bars; Board has none. The paper is the identity, not the wallpaper's tint |
| R2 | Title bar: prototype adds an app glyph, hamburger, global Back and a theme icon button | **Wordmark, palette field, status words, caption buttons only** | An icon-only button breaks "every command has words"; Back belongs to drill-ins; theme is a setting; the taskbar already shows the icon |
| R3 | Wordmark: rules crimson "News Board"; prototype ink, 13 epx; identity "Board" alone in the title bar | **Crimson "News Board", Literata 700, 18.5** | The wordmark is a fixed crimson job on the site and was in the egui Board; the full name is what Alt+Tab and the taskbar show |
| R4 | Navigation: rules words only, 168, always open; prototype icons, 232, collapses to an icon rail below 1100, selected item filled and bold | **Words only, 168, always open, no fill; Top below 960; items in Fira Sans 500** | Icons as markers are on the "never" list; a fill is a box; 500 is the site's navigation weight |
| R5 | Current-screen indicator: rules crimson; prototype ink | **Crimson** | Principle 2 item 5 and the egui Board; one meaning for "current screen" across the product |
| R6 | Answers: prototype shows every answer in a floating, shadowed toast; rules keep the InfoBar for service state | **Answer under its control, else in the answer line; the banner only for service state, docked, wash with a 2 epx ink rule** | Layout B's rule; principle 1 (no shadows) |
| R7 | Standard button: rules wash fill; prototype paper with a rule border and darker bottom edge | **The site's secondary button: paper, 1 epx control-border; hover wash, pressed rule** | Principle 10, one way to make a button; the darker bottom edge imitates Fluent's gradient elevation border |
| R8 | Text box: prototype rule border and removes the focus outline | **Control-border all round; 2 epx ink bottom on focus; focus ring kept** | 3:1 control edges; the ring is never removed |
| R9 | Rows and groups: prototype hover is a derived ink tint, selected row has no rule, the Needs you heading has a crimson rule | **Hover wash; selected wash + 2 epx ink rule; every group heading on an ink rule** | Tokens only; crimson's list is fixed and the Needs you rows already carry it |
| R10 | Colour: prototype derives hover, press and Mica from `color-mix` | **No derived colours in Board**; Mica is the system's | Every colour traces to a token (the lint rejects literals) |
| R11 | Type: prototype detail headings at 21, key figures 500, Consolas for logs and JSON, table headers 600 ink | **Headings 18.5, figures 600, Fira Sans everywhere, headers label-size ink-2** | `typography.md`, `charts.md` and "no monospace" |
| R12 | Inbox rows: prototype heights vary, the running row grows a progress bar | **Fixed 56 epx; progress drawn on the hairline's place** | Fixed heights for virtualization and a steady list |
| R13 | ContentDialog and palette: prototype radius 8, shadow, tinted footer band, focus on the destructive action | **Radius 0, no shadow, control-border edge, buttons on paper; the safe button is default and ink** | W3; WinUI styles the default button as accent, so the safe one gets the ink fill and Enter |
| R14 | Usage chart: prototype has no rule and tag and highlights today in neutral-highlight | **`charts.md` in full: rule and tag, the two near-cap days in `chart.highlight`** | One chart style (principle 10); the highlight is the title's subject |
| R15 | Crimson's jobs: rules five (wordmark, nav, Needs you, errors, charts); panel "one job: what needs Karthik" | **One status job (Needs you rows and the strip's gate mark) plus four brand jobs the site already fixes**; never counts, headings, failures | Satisfies the panel (crimson is the only state colour and means "needs you") and principle 2 |
| R16 | Count badge: prototype crimson chip on Desk | **Ink figure after the item, no chip** | Counts are never crimson; a chip is a box |
