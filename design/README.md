# News — Design system

Nov 14, 2026 · Agreed with Karthik · Build plan step 3 ("Design direction") complete

The design is **Direction E, "Economist school"**: near-white paper, black ink, a single crimson for brand and emphasis, Literata for journalism and Fira Sans for data, and a house chart style with a crimson rule and tag across the top of every chart.

It was chosen over five other directions after two rounds of side-by-side specimens. The full mock-up (a curated home page and an Apple fiscal 2024 earnings page, light and dark) is in [mockups/](mockups/).

## The design in one screen

| | |
|---|---|
| Personality | A meticulous analyst: precise, dry, confident; the numbers speak |
| References | The Economist and the FT: conventions borrowed, brand assets not |
| Paper | `#F4F4F1` near-white (dark: `#17181A`) |
| Ink | `#181818` (dark: `#EDEDEA`) |
| Brand | Crimson `#C8213A` (dark: `#F4687C`); brand and emphasis only, never "down" |
| Data | Blue `#065DA0` for comparison, pale blue-grey for context, an 8-colour validated categorical palette |
| Type | Literata (headlines, reading text); Fira Sans (charts, figures, labels, interface) |
| Signature | The crimson rule and tag on every chart; the crimson fly title above every headline |
| Density | Balanced: dashboard sections with room to breathe |
| Motion | None, except brief responses to the reader |
| Theme | Light by default; dark follows the device |
| Accessibility | WCAG 2.2 AA; colour-blind-validated chart colours |

## Documents

| Document | What it decides |
|---|---|
| [principles.md](principles.md) | The rules that settle every other question, and what we never do |
| [color.md](color.md) | Interface colours, contrast, chart colour roles, categorical, sequential and diverging palettes |
| [typography.md](typography.md) | Fonts, loading, type scale, numerals, line length |
| [layout.md](layout.md) | Breakpoints, grid, spacing, rules, page templates (article, home, hubs, search, static) |
| [board.md](board.md) | The WinUI 3 News Board: how the tokens and rules map onto Fluent, the Desk, every screen's layout, keyboard map, XAML token generation |
| [charts.md](charts.md) | The house chart style: anatomy, choosing a form, marks, axes, labels, interaction |
| [components.md](components.md) | Visual spec for every component family the library needs |
| [content-style.md](content-style.md) | Headlines, fly titles, chart titles, numbers, units, dates, interface text |
| [accessibility.md](accessibility.md) | WCAG 2.2 AA rules as they apply to this site, and testing |
| [../skills/news-brand/SKILL.md](../skills/news-brand/SKILL.md) | The short rule set for the page-writing agents (cached prompt prefix) |
| [tokens/tokens.json](tokens/tokens.json) | **Source of truth** for every token (W3C design tokens format; dark values in `$extensions["news.dark"]`) |
| [tokens/tokens.css](tokens/tokens.css) | CSS custom properties generated from `tokens.json`, light and dark |
| [tokens/winui.json](tokens/winui.json) | Board (WinUI) mapping: Fluent keys, faces, text styles and high-contrast keys as references to `tokens.json`, no values (read by the XAML generator once it lands) |
| [tokens/build.mjs](tokens/build.mjs) | Regenerates `tokens.css`: `bun design/tokens/build.mjs` or `node design/tokens/build.mjs` |
| [brand-board.html](brand-board.html) | One-page visual summary: colours, type, signatures and rules, light and dark |
| [mockups/mockup-direction-e.html](mockups/mockup-direction-e.html) | Reference mock-up: home page and article page (the home mock-up predates the "Latest" list) |
| [mockups/design-directions.html](mockups/design-directions.html) | The six directions that were compared (record of the decision) |

When documents disagree, `tokens.json` wins for values and `principles.md` wins for rules. The mock-ups illustrate; they are not the spec.

## How the pieces fit the build plan

1. **Component library (Opus 5.5).** Import `tokens.css`; implement each family in [components.md](components.md) and the chart types in [charts.md](charts.md). Every component reads tokens only.
2. **Brand skill.** [skills/news-brand](../skills/news-brand/SKILL.md) is the skill the Sonnet page writers load. Keep it under about 1,000 words; it lives in the cached prefix.
3. **Quality checks.** Add to `news check`: axe-core with no serious or critical violations in both themes; every chart has a title, subtitle, source line and data table; no literal colours in rendered pages; crimson not used for decreases.
4. **Astro shell.** Self-host Literata and Fira Sans (see [typography.md](typography.md#loading-the-fonts)); build the masthead, footer, home, hub, entity, search and static templates from [layout.md](layout.md).

## Decisions log

| Date | Decision |
|---|---|
| 14 Nov 2026 | Interview: FT/Economist taste, meticulous-analyst personality, balanced density, light default + dark mode, takeaway chart titles, quiet citations, placeholder wordmark, "the look" as the memorable thing |
| 14 Nov 2026 | Round 1 directions (Ledger, Bulletin, Claret) judged too far from FT/Economist |
| 14 Nov 2026 | Round 2: Direction E (Economist school) chosen |
| 14 Nov 2026 | Near-white paper kept (overrides the earlier "tinted paper" preference); crimson as brand only, never "down" |
| 29 Nov 2026 | The renderer adds the article's fixed base (byline, "Data as of", categories, Markdown and JSON links) from bundle data, never the Copy (layout.md, "Page templates"; FP-6). A chart whose bare labels drop a scale names it in the subtitle ("…, billions") unless the subtitle already names it (all charts with scaled bare labels) |
| 30 Nov 2026 | "Data as of" dates the sources the page cites (the ones its sources list shows), not every source in the bundle; a page that cites none has no "Data as of" line (FP-10) |
| 14 Nov 2026 | Crimson lightened from `#B8152F` to `#C8213A` |
| 14 Nov 2026 | Chart palettes generated and validated by script for colour-vision deficiency and contrast, both themes |
| 14 Nov 2026 | Home page becomes dynamic and agent-curated every 2–3 days (server-side data, no rebuild); an automatic "Latest" list added under the lead block (not yet in the mock-up) |
| 16 Nov 2026 | Figures show the source's own digits: rates, points and basis points are never rounded (6.50% stays 6.50%) |
| 16 Nov 2026 | Citation and glossary popovers open on click, tap, Enter or Space only, not on hover or focus |
| 16 Nov 2026 | Crimson never marks a subject that fell (chart highlight rules follow with the chart components, issue #8) |
| 20 Nov 2026 | New token `chart.neutral-highlight` (`#3D3D3A` light, `#B0B0AB` dark) for a highlighted subject that fell; what "fell" means per chart is in [charts.md](charts.md#when-the-subject-fell) (issue #8) |
| 21 Nov 2026 | Charts II (issue #13): waterfall rows say what they do (total, deduct, add) with values as published; the Sankey is built from the waterfall's rows and shows that waterfall on narrow plots and when the rows cannot flow; small Sankey flows fold into an "Other" that writes no number; "fell" rules for waterfalls, Sankeys, dot plots, slopes, stacked and segmented bars ([charts.md](charts.md#when-the-subject-fell)); dot plots and slopes have no axis, every end carries its value |
| 22 Nov 2026 | Charts III part 1 (issue #13): small multiples reuse the line and column plots with one shared x and value axis; histograms bin on round numbers and write no count on the plot (a count is ours); heatmaps shade on five sequential blue steps, 300–700 in light mode and 600, 400, 300, 200, 100 in dark (dark 500 has no text colour that reads on it), with values in ink or the paper colour at 4.5:1 or more ([charts.md](charts.md#heatmaps)) |
| 22 Nov 2026 | Controls and states (issue #11): new size tokens `font.size.control` (16px, form fields) and `font.size.search` (18px); form labels use `type.ui` (15px) and hints `type.label`; required and optional say so in the label; the tooltip stays part of `Popover`; empty and error states share one look (`StateMessage`); loading shows no spinner at all ([components.md](components.md#controls)) |
| 28 Nov 2026 | Extension set (issue #11, approved by the orchestrator for Karthik): `SourceCard`, `Steps` and numbered notes on `LineChart` ([components.md](components.md#steps-steps), [charts.md](charts.md#line-charts-and-step-lines)); no `@openuidev/react-ui` base component is given to the page writer (reasons in `site/src/components/EXTENSIONS.md`) |
| 28 Nov 2026 | Social images (issue #71): a chart too tall for the 1200×675 card (every Sankey, long waterfalls, bars, dot plots and slopes) gets a 1200×1200 square by the same rules instead of being refused; one too tall for the square is still an error ([charts.md](charts.md#social-images)) |
| 18 Nov 2026 | Board (the egui desktop app) shares only the tokens with the site: `cli/crates/news-board/build.rs` generates Rust tables (both palettes, type sizes, spacing, radii, borders) from `tokens.json`, and a test fails on literal colours in Board code. It follows the Windows light or dark setting with a manual override. Board uses egui's bundled face until Literata and Fira Sans files are added to it; the sizes are the tokens'. Section rules (2px ink) and the crimson current-nav underline carry over; radius 0 on content, 5px on controls |
| 28 Nov 2026 | Board labelling (issues #19, #71): a label is an answer, not a verdict, so its buttons carry no colour (Pass and Fail, Same story and Different are neutral controls; crimson is never good or bad, up or down). One item on screen at a time, a button or a key per label (P or F, S or D, K to skip), and nothing on screen that would anchor it: no judge verdict, seeded-fault kind or cosine. Huddle's form is rules and spacing under the run it belongs to, with a hash shown the way a gate's is |
| 30 Nov 2026 | A key figure whose value is itself a change (a dv_ `pct_change`, `pp_change` or `diff`) shows it as a signed figure ("+0.1%", "−3.4%"), its sign from the value by code, in ink; the change line under a figure stays in words. A chart subtitle that names a different scale from the one its bare labels are shown in has that word replaced by code ("US$ m" becomes "US$ trn") so the two always agree (fixture sign-off O-1 and the `withScale` minor) |
| 1 Dec 2026 | Board's Runs screen becomes two panes (layout B, approved by Karthik; [layout.md](layout.md#board-the-desktop-app)): an inbox in attention order (Needs you, Running, Lineup, Recent) beside the selected item. The top bar carries the wordmark (crimson), the screens, the theme picker and a compact service and Docker status. The offline banner says one state and offers Start only for a stopped service. Answers show next to the control that sent them. A gate shows its preview as rows and tables (every value; raw JSON one toggle away) and the hash its answer is bound to, recomputed from what is shown. Crimson in Board is the wordmark, the current screen, the 2px Needs you rule and form errors only. Preset descriptions live in Board (`logic::preset_about`) until `run.presets` carries one. No icon beside form errors yet: the words say it, and Board has no icon face until its fonts land |
| 1 Dec 2026 | Board now has the News fonts, replacing egui's bundled face (the 18 Nov row): Fira Sans 400 is the interface default and Literata 700 the `serif` family for the wordmark and headings (`theme::serif(size)`), with Literata 400 and Fira Sans 500 and 600 as their own families (egui has no weights). The TTFs in `cli/crates/news-board/assets/fonts/` are Latin subsets made by `convert.py` from the site's WOFF2 files: Literata as two static instances (400 at opsz 16, 700 at opsz 18; the wordmark uses 700, not 800, to keep one heading weight), and Fira Sans with tabular figures frozen into the cmap, because egui shapes text without OpenType feature selection. egui's bundled faces stay as fallbacks; they have no warning sign (U+26A0), so form errors keep words, not an icon |
| 1 Dec 2026 | ADR 0019 (Board re-imagined): Board becomes a WinUI 3 app in `board/` (.NET 11, Windows App SDK 2.7.0, CommunityToolkit.Mvvm 8.4.2, CommunityToolkit.WinUI 8.2.251219), packaged as MSIX, Windows 11 26100 and later. The egui Board stays as a fallback until the definition of done is ticked and is removed 14 days after switch-over |
| 1 Dec 2026 | Board on Fluent (ADR 0019 §3): News wins on content, Fluent on window chrome. Mica on the title bar and navigation only, content on opaque paper; no cards or content shadows; the accent resources are ink; crimson's jobs are the Board design spec's fixed list (`board.md`, R15: Needs you, plus the wordmark, current screen, form errors and charts); no green or red for good or bad; Fira Sans and Literata from the frozen-`tnum` subsets; page transitions off; charts drawn from data in XAML, no chart library; `NewsTokens.g.xaml` generated from `tokens.json`. The values (radii per surface, Mica kind, overlays, row heights, type ramp) are the Board design spec's |
| 1 Dec 2026 | Board identity (ADR 0019 §4): display name "News Board", short name "Board", publisher display name "News", certificate subject `CN=News Board Signing` (stable forever, so not "Dev"), version `1.0.<release run>.0`. Single instance; every activation (link, toast, jump list, tray, palette) only navigates; toasts offer "Open run" and "Review gate", never Approve; per-category notification settings and a history in the app; Board starts minimised to the tray at sign-in once switched over |
| 1 Dec 2026 | Board approval controls (ADR 0019 §6.4): high-tier buttons are never the default and never take initial focus, and stay disabled for at least 1 second after any window activation, navigation or change of the gate they act on, approve-and-next included. A gate's preview uses the data Board already has; how the rendered page sits beside an approval is decided in phase 1 (no WebView2 until then) |
| 1 Dec 2026 | Board credentials (ADR 0019 §9): a value is typed once and never shown, not even its length; no reveal, no copy-out; deletion names what stops working. Board stores no credential itself. The three credentials with no reader (Cloudflare analytics, AWS pair, GitHub token) are removed. The SEC contact e-mail is a setting, shown in full, not a secret |
| 1 Dec 2026 | Board (WinUI), [board.md](board.md), Karthik can overrule each by its id: backdrop Mica (base) behind the title bar and navigation pane only, every content surface opaque `color.paper` with a 1px `color.rule` edge, no radius, no shadow; Mica Alt rejected (W1, R1) |
| 1 Dec 2026 | Board (WinUI) shape and overlays: radius 0 on content and overlays (Fluent's 8 dropped), 5px on controls, 3px chips; flyouts, dialogs and the palette are paper with a 1px `color.control-border` edge, no shadow or acrylic, smoke layer kept; the dialog's safe button is the default and takes the ink fill (W2, W3, R13). Karthik can overrule |
| 1 Dec 2026 | Board (WinUI) density and type: Fluent compact density; two row heights (32 dense, 56 inbox), each with a hairline, progress drawn on the hairline's place; Fira Sans and Literata replace Segoe UI Variable on News sizes, key figures 600, navigation 500, no monospace for logs, ids or JSON; tables as `charts.md` (W4, W5, R11, R12). Karthik can overrule |
| 1 Dec 2026 | Board (WinUI) colour: the Windows accent and Fluent severities map to ink (Critical to `color.error` for form errors only); no derived colours (hover wash, pressed rule). Crimson has one status job, Needs you (the row rule and the time strip's gate mark), plus four brand jobs: wordmark, current-screen indicator, form errors with the error glyph, and charts under `charts.md`; never counts, headings or failures (W6, R9, R10, R15, R16). Karthik can overrule |
| 1 Dec 2026 | Board (WinUI) chrome and controls: title bar holds the crimson "News Board" wordmark, the palette field, status words and Windows' caption buttons, nothing else; words-only navigation pane, 168px, always open, crimson indicator, Top below 960px; standard button is the site's secondary button; answers sit under their control or in the answer line, the one banner is for service state only (W9, W10, W11, R2–R8). Karthik can overrule |
| 1 Dec 2026 | Board (WinUI) Desk and screens: Today band (36-hour time strip and spend against the cap) over the inbox and detail; layouts fixed at 1100, 1440 and 1920 window widths; keyboard map (Ctrl+K, Ctrl+1–6, J/K, A approve and next, C request changes, P proof, labelling keys); numbers in one invariant culture with U+2212 and comma thousands (never lakh grouping), times in IST named once per screen, cost never converted (W13). Karthik can overrule |
| 1 Dec 2026 | Board (WinUI) tokens: `design/tokens/winui.json` (references only) added; the generator PR adds the `board.*` and five `font.line-height` tokens to `tokens.json` and makes `bun run tokens` also write `NewsTokens.g.xaml`. Five items wait for the Phase 3 spike (listed in board.md) (W14, W15). Karthik can overrule |
| 1 Dec 2026 | Board (WinUI) generator: `tokens.json` gains the `board.*` sizes and the five `font.line-height` tokens (`source`, `label`, `reading`, `figure`, `figure-s`), all with the values `board.md` lists; `bun run tokens` also writes `board/src/NewsBoard.App/Themes/NewsTokens.g.xaml` (code in `design/tokens/winui.mjs`, test `scripts/tests/winui-tokens.test.ts`, drift check in CI). Spike results applied: `SystemFillColorAttentionBrush` and `SystemFillColorAttentionBackgroundBrush` dropped from `winui.json` (Attention does not exist in Windows App SDK 2.7.0; the InfoBar keys already cover the informational severity), and the build fails if `winui.json` names one; font families in `winui.json` are now the shared names ("Fira Sans", "Literata"), and `convert.py` writes them into every TTF with the right weight and bold flags (egui reads no names, glyph data unchanged). Key types (`TextSelectionHighlightColor` as a Color) follow the suffix rule until Board's generic.xaml test checks them |
| 2 Dec 2026 | The egui Board is removed (ADR 0019 §12, Karthik's decision: switch over and remove at once). `layout.md` no longer carries its rules and `board.md` is the only Board spec. The Rust token tables (`cli/crates/news-board/build.rs`) are gone, so `tokens.json` feeds only `tokens.css` and the WinUI dictionary. The Board fonts moved to `board/assets/fonts/` with `convert.py` (same files). The rows above that describe the egui app are history |
| 2 Dec 2026 | Board live states are green (Karthik's request, 2 Dec 2026): new token `color.live` (`#1B7340` light, `#4FBF7D` dark; 5.3:1 and 4.8:1 on paper and wash in light, 7.7:1 and 6.7:1 in dark) for the words of a running or healthy state only (Docker running and healthy, Sources healthy, a run running in the Runs table and, as "Running.", in the Desk inbox, "Live" on Home versions, "Service up" in the title bar), always the word itself so colour is never the only signal. A status colour, not a data colour: rises and falls stay in words and ink, and failed or stopped states do not turn red ([board.md](board.md), "Colour"). Also: the title-bar palette field fills the space between wordmark and status up to the new `board.palette-max-width` (560 epx, was a fixed 440 cap that left it at its placeholder's width) |
| 6 Dec 2026 | Image fallback shows only when the image fails (IMG-1b; [components.md](components.md), "Image with credit"; open for Karthik to overrule): the text layer behind the image is removed, because it showed through transparent images; Chromium and Firefox show the alt text and credit centred over a failed image, and in Safari a failed image shows the plain frame with the browser's broken-image mark, and the caption carries the credit. No JavaScript added; the alternative was a script on every image page |

## Open items

- **Name and wordmark.** "News" in Literata 800 is a placeholder. A real name brings a real wordmark and favicon.
- **Favicon and social card.** Until the wordmark exists: a crimson square with a paper "N" in Literata 800, and the chart social image spec in [charts.md](charts.md#social-images).
- **Component-level validation.** Each component is checked at 360px, in both themes, with a keyboard and a screen reader as it's built.
- **Real-content test.** Before launch, render one page of each type (earnings, macro, report, policy, news, science, explainer) with real data and review them together.
- **Map details (proposal, awaiting Karthik's approval).** Built with the map component (issue #13), to be confirmed:
  - *Projections:* Equal Earth for the world (central meridian 0, Antarctica left out), the only map today. A national map (US states in Albers equal-area with Alaska and Hawaii inset; other countries in their own equal-area or conformal projection) is added with the first page that needs one, its geometry from Natural Earth admin-1 projected by the same build script (`site/scripts/gen-map-geometry.ts`).
  - *Country names:* the page writer gives each country's short common name ("United States", "South Korea", "Czechia", "Democratic Republic of the Congo"), not the formal name or Natural Earth's abbreviations ("Dem. Rep. Congo"); the geometry carries only ISO 3166-1 alpha-3 codes (Natural Earth's own code where there is none: Kosovo `KOS`).
  - *Classes:* up to five, not the "5–7 steps" [charts.md](charts.md#maps) first said: only five steps of the sequential blue ramp pass the validator on paper in light mode (300–700; 100 and 200 are below the 2:1 floor), so the map uses the heatmap's validated steps. Breaks are round numbers (one significant figure) near the quintiles, so each shade holds about as many countries; equal ranges put most countries of a skewed measure in one shade.
| 2 Dec 2026 | Board app icon: rule and tag over a Literata "N" in ink on paper (direction B of four, Karthik's choice); drawn by `board/tools/icons.py` at every Windows size, including unplated taskbar sizes; replaces the plain blue placeholders (`board.md`, App icon) |
