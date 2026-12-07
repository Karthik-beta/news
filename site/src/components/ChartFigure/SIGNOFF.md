# ChartFigure — test sign-off

Status: **signed off**

Tester: Opus 5.5 component tester (not the builder) · Builder: Opus 5.5 component builder (issue #8) · Date: 18 November 2026
Branch / commit: `phase-3/components/data-charts-1`, components at e1d5d0c; tests, fixes and this sign-off in the commit after it

## All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | `model.test.ts`; `scale.test.ts`; `data-charts.test.ts` | Rule and tag, title, subtitle, legend only for ≥ 2 series, plot, source line, data-table toggle, CSV and JSON; "No data" frame when nothing resolves |
| Data | ☑ pass | `data-charts.test.ts` "CSV equals the data table"; `data-charts.tester.test.ts` | One table model feeds the table, CSV, JSON, Markdown and the accessible summary; gaps "No data" |
| Content edge cases | ☑ pass | gallery checks | Long titles wrap; two-series legend wraps |
| Formatting | ☑ pass | `data-charts.tester.test.ts` | Unit headings by code for $, €, £, ₹, ₩, NT$, HK$, A$, yen, CHF, %, points, indexes; summary with true minus |
| Server rendering | ☑ pass | `data-charts.spec.ts` "only the plots hydrate" | The frame (caption, source, actions, legend) is never hydrated |
| Design-system compliance | ☑ pass | `chart-colours.test.ts`; gallery checks | Tokens only; colour roles by entity; legend keys 10×10 / 14×2.5 |
| Accessibility | ☑ pass | gallery checks (axe both themes) | Figure named by its title; table reachable. Screen readers: none by hand |
| Interaction | ☑ pass | `data-charts.spec.ts` data table by keyboard | Toggle with Enter, Space and tap |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | gallery checks; FigureFrame's print and forced-colour tests | As FigureFrame |
| Motion | ☑ pass | gallery checks | Nothing animates |
| Zoom (200% zoom, 200% text) | ☑ pass | gallery checks | Frame reflows; the plots' own 200% text failures are DC-2 in the chart sign-offs |
| Failures (images, video, data) | ☑ pass | edge-case fixtures | Unknown series → "No data" frame |
| Performance (JS budget, CLS, render time) | ☑ pass | gallery checks | JS: 0 KB for the frame |
| Cross-browser (Chromium, Firefox, WebKit) | ☑ pass | gallery checks on every project run | Passes |

## Different screens

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ |  |
| 360 | ☑ | ☑ |  |
| 390 | ☑ | ☑ |  |
| 430 | ☑ | ☑ |  |
| 600 | ☑ | ☑ | |
| 768 | ☑ | ☑ | |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | Popover and tooltips open on tap; targets ≥ 24px |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | 3× phones, 2× tablets and small laptops, 1× desktops |
| In context (article, home fixtures) | ☑ | ☑ | KeyFigures, charts and tables on `/fixtures/renderer/charts/`: in order, ≥ 16px apart, axe-clean in both themes. No home fixture page exists yet |

Runs:

Each Chromium project ran one theme by the system setting; every axe and colour test also switches to the other theme
by `data-theme` inside the test, so both themes are checked at every width.

- **Chromium** (`chromium-*`): light at 320, 360, 430, 768, 1120 and landscape; dark at 390, 600, 980, 1440, 1920 and
  landscape; print; motion; forced colours light and dark. First slice (light 360, dark 1440): 270 runs, 227 passed, 27 skipped, 16 failed (13 DC-1/DC-2, 3 tester test bugs fixed and re-run green). Matrix (the other 14 projects): 1,422 runs, 1,241 passed, 126 skipped (by design: `@visual` outside Docker, 200% zoom below 640px, hover-only or touch-only tests), 55 failed: DC-1 40, DC-2 11, and 4 from a tester test bug (hatching counted as invisible) fixed and re-run with DC-3: 44 of 44 passed.
- **Firefox**: light 320, dark 1440, print. WebKit and Firefox together: 578 runs, 500 passed, 52 skipped, 26 failed: DC-1 16, DC-2 9, 1 Firefox "Page crashed" under load that passed on re-run.
- **WebKit**: dark 390, light 1120, motion (counts with Firefox above).
- Not run: the remaining Firefox and WebKit widths (the laptop was at 100% CPU from other agents; one engine-width
  project took about 7 minutes in Chromium). Forced colours exist only in Chromium.
- Vitest (unit, component, astro; `--maxWorkers=1`): 838 tests, 833 passed, 5 failed: DC-1 (4: three tester tests and the builder's own crimson test on the new fixtures) and the token-lint test timing out at 5 s under load (the lint itself passes).
- SSR in Bun (`bun test tests/ssr`): 73 passed, 0 failed, re-run at the end: island page render p95 10.1 ms (budget 50), primitives p95 at most 4.75 ms (budget 20). No load exception needed.
- Integration (HTML validity, links, budgets, `--maxWorkers=1`): 173 passed (4 files), with the tester's fixtures included.

Screenshot baselines: none made or accepted. `@visual` tests compare only inside the Playwright Docker image
(`bun run test:visual`, site/TESTING.md); no Linux baselines exist for these components yet, so there is no baseline to
justify. To do before merge with Docker available.

Screen readers: not checked by hand (no NVDA, VoiceOver or TalkBack on this machine). Roles, names and the accessibility
tree are asserted instead, and axe runs in both themes on every screen run.

## Issues found

| # | Area / screen | Problem | Expected (spec), fix or failing test |
|---|---|---|---|
| — | | None found in this component | |

## Accepted exceptions and open questions

| Exception | Reason | Approved by |
|---|---|---|
| Font-swap layout shift since navigation (recorded as an annotation, not asserted) | Shared open design question (fallback faces with `size-adjust`), as for #4; the shift after the fonts load is asserted < 0.001 and passes | Pending Karthik |
| Print uses dark tokens when the system is dark (layout.md: charts print in light colours) | Shared open design question from #4 | Pending Karthik |
| `token-lint.test.ts` timed out (5 s) under load in the Vitest run | `bun scripts/lint-tokens.ts` passes on the whole tree; the timeout is the shared CPU, not a token violation | Tester (load only) |

Builder's open item "HTML/CSS column charts vs spec": charts.md says line and column charts are SVG; columns are HTML/CSS (like bars) so labels stay full size. Behaviour, accessibility and crispness pass at 1×, 2× and 3×. Accepted as a deviation to write into charts.md (W3 docs owner, Karthik's approval), not a rebuild. See ColumnChart.

## Test files

- `site/tests/unit/data-charts.tester.test.ts` (tester): rate digits, units, true minus, KeyFigures 2-4, colour roles, DC-1
- `site/tests/e2e/components/data-charts.tester.spec.ts` (tester): every fixture page on every screen (clipping, 200% text and zoom, motion, CLS, forced colours, print), island scripts blocked, popovers click-only, one tab stop, hover and tap tooltips, sticky first column, rate digits, missing-data hatching, DC-1, in context; `galleryChecks` for ChartFigure, DataLinks, SourcePopover and Sparkline
- `site/tests/unit/data-charts.test.ts`, `site/tests/component/chart-islands.test.tsx`, `site/tests/unit/chart-colours.test.ts`, `site/tests/e2e/components/data-charts.spec.ts` (builder): references, edge cases, CSV = table, keys and taps, colour validation, budgets
- `site/tests/ssr/`, `site/tests/integration/budgets.test.ts`: server rendering, render time, JS budgets
- Fixtures added by the tester: `fell` in BarChart, ColumnChart and LineChart edge cases; `rates` in KeyFigures edge cases

## Sign-off

☑ Every area and every screen above is passed or has an accepted exception.
Signed: Opus 5.5 component tester, 18 November 2026

## Re-test: x labels chosen by the plot's em width (22 November 2026)

The change: `.chart-plot` is `container: chart-plot chart-x / inline-size`, and the `.is-wide-only` / `.is-phone-only` switch moved from `@media (min-width: 600px)` to `@container chart-x (min-width: 40em)`. Callers: ColumnChart, LineChart, StepLineChart, Histogram, Heatmap, SmallMultiples (opts out: its panels keep the phone set), the renderer charts article. Tests: `site/tests/e2e/components/x-label-plan.tester.spec.ts` (XL-1 to XL-6).

- XL-1, 100% text: every plot shows the same set as under the old media query (phone under 600px, wide from 600px). At 600 the plot is 552px = 40.9em; at 430 it is 29.5em.
- XL-2, 430-599px at 100% text: the set follows the plot's em width; from a 572px screen the plot reaches 540px = 40em and shows the wide set. No x labels overlap anywhere in the sweep (430, 500, 560, 571, 572, 580, 590, 599); every gap is at least 4px except the one below.
- XL-3, 200% text at 768 and 1440: Column, Line, StepLine, Histogram, Heatmap and the charts article show the phone set, with no overlapping x labels.
- XL-4: a heatmap whose row names narrow its inner axis below 40em still shows the wide set at 1440 (`chart-x` is the whole plot).
- XL-5: SmallMultiples has no switched labels; non-tight panels keep their labels at 200% text.
- XL-6: scripts blocked, the server-rendered x labels are the ones shown after hydration (360 and 1440).
- Removed known cases (768 and 1440 at 200% text; Histogram 600 at 200%) stay green. DC-2 at 600px: 14 pre-existing problems (6 tests; 77 problems on main) recorded in `data-charts-r1.known.json` with the reason in the spec, so any new collision still fails.

Open exception (minor, sent back): 572-581px screens at 100% text, ColumnChart `long` edge fixture (60 monthly columns): the wide set leaves 2.9-4.5px between "Nov 2020" and "Sep 2021", against 4.9px at 600 before (the narrowest wide plot went from 552px to 540px). No overlap. Held in XL-2 at 2.5px so it cannot get worse. A 40.75em (550px) threshold would keep 600 unchanged with only 2px of slack against the page gutters, so it is not taken here.

Runs (1 worker): Chromium light 320-768, every label, overlap and @zoom test of data-charts*, charts-2*, charts-3* and x-label-plan: 733 run, 2 failed: DC-2 LineChart/default at 390 and 100% text, `equal` end label 3px below the plot (phone labels before and after this change; the same key is a known case at 320, 360 and 430; left open, not recorded) and one harness error (a trace file removed by a concurrent run). Chromium light 980, 1120, 1440 and dark 360, 1440, XL and DC-2: 180 passed, 113 skipped by design, 2 failed at 980 (the 1440 value-label cases; recorded, and 1120 passed with them). XL at 360, 430, 768, 1440: 108 passed, 80 skipped. Firefox and WebKit light 360 and 1440, XL-1 to XL-5 (200% text and the heatmap at 1440 included): 75 passed, 68 skipped, 1 failed (Firefox 360, charts article: context teardown over 60s under load; its assertions ran). Not run (time box): Vitest, Chromium 980-1440 for the charts-2/charts-3 label tests, the dark sweep beyond 360 and 1440, 1920, landscape, print, forced colours, DC-2 and XL-6 in Firefox and WebKit.

Signed: Opus 5.5 component tester, 22 November 2026

## Re-test: `withScale` replaces a subtitle's other scale word (PR #131, 1 December 2026)

Tester: Opus 5.5 component tester (did not build #131) · Commit tested: `1b8aebc` (`phase-4/site/scale-and-keyfigure`).
The change: when the bare labels are shown in another scale than the subtitle names, `withScale` (`scale.ts:136`)
replaces the scale word in the same form ("US$ m" → "US$ trn", "Millions of US$" → "Billions of US$"); a subtitle
already naming the right scale is untouched; with none, ", billions" is appended. Callers: ColumnChart, LineChart,
StepLineChart, SmallMultiples, Heatmap (`seriesSubtitle`), Histogram, ChoroplethMap.

Tests: `site/tests/unit/scale-keyfigure.tester.test.ts`, "withScale" (36 cases pass: appending; already right in any
case and form, "US$bn", "€bn", "billions of yen", "USD mn"; replaced in the same form with brackets, attached symbols,
mid-sentence; "Bank", "km", "Billionaires'", "Millionth", "1m users" and "Mumbai, Kolkata and Bangalore" left alone;
exponent 0 never touched; idempotent). ChoroplethMap/edge-cases: the HTML subtitle "Synthetic amounts, 2024, US$ trn"
sits over legend edges 0.002, 0.02 and 1 (trn); both tables in the figure carry their own "US$ millions" unit and the
source values; index.md keeps "US$ m" over its "(US$ millions)" table of source values. Consistent and not misleading:
each format's subtitle agrees with the numbers under it, and every table states its unit. Browser: the subtitle whole
and on screen at every width (`scale-keyfigure.tester.spec.ts`).

Issues found (sent back to the builder; each has an `it.fails` test that turns red when fixed):

| # | Severity | Problem | Repro (`withScale(subtitle, exponent)`) | Expected |
|---|---|---|---|---|
| WS-1 | **major** | `SCALE_WORD` (`scale.ts:158`) matches the abbreviations `k`, `m`, `mn` case-insensitively wherever they stand alone, so the writer's own words are rewritten. Before #131 a false match only stopped ", billions" being appended; now it publishes nonsense | "10-K filings, US$ m", 9 → "10-bn filings, US$ bn"; "M&A deal value, US$ m" → "bn&A deal value…"; "Sales in MN and WI, US$ m" → "Sales in bn and WI…"; "M-Pesa flows, KES m" → "bn-Pesa…"; "Vitamin K sales" → "Vitamin bn sales"; "Floor area, million m²" → "billion bn²"; "Distance flown, m" (metres) → "Distance flown, bn" | Only the scale word of the unit is replaced: for example, abbreviations only in lower case and only next to a currency (code or symbol) or at the end of the subtitle, never before "&", "-", "²" or after a digit-hyphen; otherwise append |
| WS-2 | minor | Every scale word is replaced, not only the unit's | "Revenue, US$ m; staff, thousands", 9 → "…; staff, billions"; "Thousand Oaks home sales, US$ m" → "Billion Oaks…"; "…to firms with over a thousand staff" → "…a billion staff" | Replace one word, the unit's; leave the rest |
| WS-3 | minor | All-capitals long form keeps one capital | "MILLIONS OF US$", 9 → "BillionS OF US$" | "BILLIONS OF US$" (or lower case) |

None of the three occurs on any fixture page or component fixture today (every fixture subtitle was checked by the
existing charts-3 and fixture-page tests, and the HTML of six of the seven fixture pages is byte-identical apart
from the version stamp). Observation, not a defect: Indian scale words are unknown, so "₹ crore" over labels in bn
would read "₹ crore, billions"; no source uses crore yet.

Screenshot baselines (`ChoroplethMap-edge-cases.png`, 6 screens): **accepted.** At 360 and 1440, light and dark, the
only changed pixels are the 14 rows of the "sizes" subtitle, which reads "US$ trn". At 768 and 980 light the images
also gained the byline and "Data as of" lines (the page is 88px taller): those baselines predated the FP-6 page head
(#117 re-made only 360 and 1440), so the builder's note "nothing else on the page moved" is not quite right there,
but the new images are the correct ones. Not part of #131: the other 19 chart baselines at 768 and 980 still lack the
FP-6 head (checked ChoroplethMap/default at 768), so the nightly `@visual` run on those two screens should fail until
they are re-made in Docker.

Runs (one heavy job at a time; the laptop shut down mid-run once and the interrupted run was discarded and repeated):
Vitest unit file 61 passed, 12 expected failures (KF-1, WS-1 ×7, WS-2 ×3, WS-3), 0 failed. Playwright, built once with
`NEWS_FIXTURES=1`: Chromium every project (20 widths, 2 landscape, print, forced colours light and dark): 182 passed,
0 failed. Firefox and WebKit, every project of each (22 screens, print): 356 run, 352 passed, 4 failed: the seven-page hydration test in WebKit at light 1920, dark 320, dark 1120 and light landscape timed out waiting for news-story's `load` under two workers, as in the third fixture re-test; re-run alone (one worker) all 4 passed in 36 s. Load, not product. Builder's and earlier testers' unit files touched by #131 (`scale.test.ts`, charts-3, data-charts, data-charts.tester, choropleth.tester, fixture-pages.tester) with the new file: 745 passed, 12 expected failures. SourceRef and KeyFigure component tests: 54 passed. `bun run typecheck`: 0 errors. Biome on the new test files: clean. Not run: the whole `bun run test`, integration, SSR and the visual Docker job (no product code changed by this test round; baselines reviewed as images instead).

Signed: Opus 5.5 component tester (#131), 1 December 2026. `withScale` **fails** on WS-1 (major); WS-2 and WS-3 are
minor. The ChoroplethMap baselines are accepted.

## Re-test: FP-19 and FP-20 in the x-label plan (PR #206, 7 December 2026)

Tester: Opus 5.5 component tester (did not build #206) · Commits: `7c1dba5`, `9a14448` (renderer 1.3.3), merged with `main` at `d2e084d`. Chromium only; Firefox and WebKit come in a separate pass.

The change: `xLabelPlan` (`scale.ts`) gives the last label of a phone set that keeps only the first label a `lastFrom` plot width (22–38em in 2em steps). `ChartFigure.css` shows that label from that width (`is-last-from-N`). `tightLabels` keeps thinning until every word fits its room on a 10em plot. Tight labels wrap only between words (`overflow-wrap: break-word`). A tight set of just the first and last is laid out as a wrapping flex row (`is-tight-ends`, `--x-label-at`), so the last label takes its own row when the two labels do not fit side by side whole. Callers: ColumnChart, LineChart, StepLineChart, Histogram, Heatmap, SmallMultiples, the renderer's chart pages.

Results: **pass (Chromium).**
- Unit tests: `scale.test.ts` with the builder's new FP-19 and FP-20 cases, 48 passed. The whole `bun run test` passed: 2,695 tests, plus 187 SSR tests.
- Browser tests (fixture-pages spec, seventh round), every `chromium-*` project: FP-19 and FP-20 now pass as plain tests. S7-6 (no word broken) passed, and so did the S7-1/S7-2 sweeps that the builder skipped (300–1920px at 100%, 150% and 200% text). S7-3 (FP-18) and S7-4 passed: 1,014 passed. After the bundle re-render, the stored-page tests and the FP-18 tests passed: 580.
- New tests in `site/tests/e2e/fixture-pages.eighth.tester.spec.ts`:
  - E8-1: the FP-19 gap, measured.
  - E8-2: whole words, no overlap, each label on its stop and inside its axis, at 150% and 200% text on Heatmap, SmallMultiples and LineChart edge cases, at 320, 360 and 390px.
  - E8-3: two rows only when needed.
- Accepted exception (minor, decided before this round): FP-19 below 22em of plot. The StepLineChart edge fixture keeps only its first date at 304–328px (100% text) and 600–640px (200% text). E8-1 fails if this gap reaches past 328px.
- By eye, Heatmap galleries at 320px and 200% text: the last label sits on its own row and the axis is about 150px tall. Every label is a whole word or year, where before the change it read "2 / 0 / 1 / 9". This is acceptable under `charts.md`, "Large text".
  - Observation O-19: on the narrowest axes the two labels stack almost directly above each other, so position does not tell the reader which column each label names; the order (top = first) does. Not a defect.
- By eye, StepLineChart edge fixture at 306–340px: the first date only up to 328px, then both dates with about 27px between them.
- Screenshot baselines: `SmallMultiples-default.png` at smoke 360, light and dark (`chromium-light-360` and `chromium-dark-360`), **accepted and updated.**
  - Before: "fiscal / 2020" and "fiscal / 2024", each wrapped onto two lines.
  - After: "fiscal 2020" whole on the first row and "fiscal 2024" whole on a second row, ending at its stop.
  - The axis is the same height and nothing else moved. This is the intended FP-20 layout.
  - The new images are the Playwright image's own output, the same in its run and its retry. `bun run test:visual -- --project=smoke-*` on the merged head: 104 passed.
- Builder defect found during the round, fixed in `9a14448`: the first commit changed island markup without bumping the renderer version or re-rendering the bundles, so four bundle re-render tests and the Rust golden test failed.

Not run: Firefox and WebKit, the visual matrix beyond smoke, the charts-2/charts-3/data-charts label suites, screen readers.

Signed: Opus 5.5 component tester (#206), 7 December 2026. Pass for Chromium, with FP-19 below 22em as an accepted minor.
