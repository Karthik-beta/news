# Sankey — test sign-off

Status: **pass, signed off at full scope in Chromium** (6 December 2026; questions O-1 and O-3 still open); Firefox and WebKit still at 360 and 1440 only, open for the laptop. Earlier: light test scope, 21 November 2026

Cross-browser (7 December 2026, 360 and 1440 only): Firefox 436 passed, 0 failed; WebKit 432 passed, 4 failed, all harness (repeated same-tab navigation), none in the component. The other screens were not run in either engine. See "Cross-browser run".

Tester: Opus 5.5 component tester (not the builder) · Builder: Opus 5.5 component builder (issue #13, Charts II part 1) · Date: 21 November 2026
Branch / commit: `phase-3/charts/charts-2`, components at 6d17e2a; tests, fixes and this sign-off in the tester commit after it

Apple's fiscal 2024 figures were checked against SEC XBRL: all match (see the Waterfall sign-off, "Data check").

## Cross-browser run (7 December 2026, Firefox and WebKit at 360 and 1440)

Tester: Opus 5.5 component tester, not the builder · `main` at `d3698c6`, branch `test/xbrowser-signoff` · Fixture
build served by `wrangler dev`, Windows laptop, Playwright 1.65.1 (Firefox 159, WebKit 27.2), 1 worker, one run at a
time.

**Scope, as run:** `tests/e2e/components/charts-2*.spec.ts -g '^(?!.*Slope).*$'` on `<engine>-light-360`,
`<engine>-dark-360`, `<engine>-light-1440`, `<engine>-dark-1440` only. Not run: the other widths, landscape, print
and motion in both engines (narrowed to save the laptop's CPU). Counts are for DotPlot, Sankey, SegmentedBar,
StackedBar and Waterfall together.

| Engine | Runs | Passed | Skipped | Failed |
|---|---|---|---|---|
| Firefox | 460 | 436 | 24 | 0 |
| WebKit | 460 | 432 | 24 | 4 |

WebKit's 4 failures are in the harness, not the components. "the plots are one tab stop each, and the arrow keys
move the tooltip" (`charts-2.spec.ts`, at 1440; on a re-run at 360 too) and "a tap on a mark opens its tooltip and a
tap outside closes it" (`charts-2.tester.spec.ts`, at 360) visit several galleries in one tab, and WebKit on Windows
stalls on a repeated same-tab navigation: `page.goto` never sees `load`, with the page's own subresources left
unanswered from cache in the trace. A probe of the same stops (Waterfall, StackedBar, SegmentedBar, DotPlot) passed
with a fresh page per stop and stalled on the fourth stop in one page. Every per-gallery test of these components
(one page each) passes in WebKit. Open (WX-3 in `pipeline/fixtures/SIGNOFF.md`); fix in the test: one fresh page per
stop.

Defects found: none. Open: the two looping tests in WebKit (harness), the other screens in both engines.

## Full-scope re-test (6 December 2026)

Tester: Opus 5.5 component tester, not the builder · Branch `work/issue-11` at 07a3967 (no change to this component since its sign-off) · Fixture build (`NEWS_FIXTURES=1`) served by `wrangler dev`, Chromium, 2 workers, one run at a time.

The 21 November sign-off ran each width in one theme only. This re-test runs the builder's and the tester's Charts II specs (`tests/e2e/components/charts-2.spec.ts`, `charts-2.tester.spec.ts`; Slope's own tests left out with `-g '^(?!.*Slope).*$'`) on **every `chromium-*` project**: all ten widths in light and in dark (3× under 600, 2× under 1120, 1× above; touch under 980; mobile emulation under 600), landscape 844 × 390 in both themes, print, motion, and forced colours light and dark. Two new tests were added for every fixture page of the five components and run on every screen:

- "full scope: every painted colour is a token of the theme in use": with the theme from the system setting (no `data-theme`) and then from `data-theme`, every opaque colour painted in the figures (backgrounds, text, SVG fills and strokes, borders) is a colour token of that theme in `tokens.json`; no light value in dark or dark value in light.
- "full scope: marks as charts.md draws them": measured on screen, flows without outlines and none thinner than 2px on screen; the waterfall below the plot width the columns need, at 100% and 200% text; the fallback's bars 22px with square ends; the tooltip opened by keyboard has the popover look (paper, 1px rule border, no shadow, no radius, 12px padding, Fira).

| Area | Result | Where |
|---|---|---|
| Rendering, data, content edge cases, formatting | ☑ pass | Vitest `charts-2.test.ts`, `charts-2.tester.test.ts`, `chart-colours.test.ts`, `data-charts.test.ts`; e2e clipping and label-collision checks on every screen |
| Server rendering | ☑ pass | `tests/component/charts-2-islands.tester.test.tsx` (hydration without warnings), `bun test tests/ssr` |
| Design-system compliance | ☑ pass | token lint; crimson rose/fell tests in both themes; the two new full-scope tests |
| Accessibility | ☑ pass | axe (WCAG 2.2 A/AA) in light and dark at every width, by system setting and by `data-theme`, and in forced colours; one tab stop, arrows, End, Escape; targets ≥ 24px; text ≥ 12px; design fonts only. Screen readers: not by hand (none here) |
| Interaction | ☑ pass | tooltips on screen at every stop on every width; tap opens and tap outside closes on touch screens; hover tests on pointer screens |
| Themes | ☑ pass | light and dark projects (system setting) with the other theme by `data-theme` inside each colour and axe test; forced colours light and dark; print |
| Motion | ☑ pass | nothing animates on load or under reduced motion; transitions within 200 ms with motion allowed (`chromium-motion`) |
| Zoom | ☑ pass | 200% text on every width, 200% browser zoom from 640px (below it the 320 project is the 400% case): no sideways scroll, no overlap |
| Failures | ☑ pass | island scripts blocked: marks, values and the data table still read |
| Performance | ☑ pass | no layout shift once fonts are in, on every screen; `tests/integration/budgets.test.ts` (JS budgets), `html-validity.test.ts` |
| Cross-browser | ◐ Chromium only in this re-test | Firefox and WebKit as in the 21 November round (360 and 1440); the other widths are open for the laptop |

| Screen (Chromium) | Light | Dark |
|---|---|---|
| 320, 360, 390, 430, 600, 768, 980, 1120, 1440, 1920 | ☑ | ☑ |
| Landscape 844 × 390 | ☑ | ☑ |
| Print, motion | ☑ | n/a |
| Forced colours | ☑ | ☑ |
| In context (charts article fixture, `/fixtures/renderer/charts/`) | ☑ | ☑ |

Screenshots looked at by eye (Chromium, `<main>`): StackedBar edge cases at 320 dark, SegmentedBar edge cases at 600 light, DotPlot edge cases at 390 dark, Sankey default at 768 dark, Waterfall edge cases at 1920 light, Sankey edge cases at 1120 with 200% text; nothing clipped or overlapping, one highlight, no crimson on a fall. No pixel baselines were made or changed (`@visual` runs only in the Playwright Docker image).

Runs (the five components together, counts shared):
- `chromium-light-*` (10 widths and landscape): 1,265 runs, 1,201 passed, 64 skipped, 0 failed (9.6 min).
- `chromium-dark-*` (10 widths and landscape): 1,265 runs, 1,201 passed, 64 skipped, 0 failed (10.0 min).
- `chromium-print`, `chromium-motion`, `chromium-forced-colors-light`, `chromium-forced-colors-dark`: 42 runs, 42 passed.
- Skips are by design: 200% browser zoom below 640px, hover-only tests on touch screens, touch-only tests on pointer screens, the Sankey phone/desktop check between those widths.
- Vitest (`--maxWorkers=1`): 6 files, 462 passed. Bun SSR (`tests/ssr`): 187 passed. Integration (`budgets`, `html-validity`): 404 passed.

Defects found: none. Open for the laptop: Firefox and WebKit on every screen (`bunx playwright test --project='firefox-*' --project='webkit-*' tests/e2e/components/charts-2*.spec.ts`), one at a time; screen-reader spot checks by hand.

## Issue #13 done-when items

| Item | Result | Evidence |
|---|---|---|
| At 360 the Sankey renders the waterfall fallback | ☑ | Measured at every width: the 5-column Apple Sankey shows its waterfall up to 600 (40.9em of the 44em it needs) and its flows from 768 (53.3em, the article measure, the same at 768–1920). At 200% text the plot is at most 26.7em, so the waterfall shows at every width. At 360 every Sankey shows its waterfall, in Chromium, Firefox and WebKit |
| Flow and value sums equal the source rows | ☑ | Builder's sums plus tester's: segments = revenue; each total = carried + additions − costs, exactly; "Other" = sum of its lines; zero lines draw nothing but stay in the table |
| No flow thinner than 2px | ☑ | Layout: ≥ 2 units at 1e12 : 1 and with 11 folded segments. Screen: thinnest flow measured 2.0px (Other income, $269m) at 980–1920, both themes |
| JS within the ADR 0001 budget | ☑ | `SankeyPlot` chunk 0.98 KB gzip of its own (budget 8); charts article page with every Charts II island within 80 KB (`budgets.test.ts`) |
| axe and keyboard | ☑ | axe clean in light and dark at every width run, forced colours too; one tab stop, arrows through all 14 nodes column by column, Home, End, Escape |
| Colour roles in both themes | ☑ | Revenue flows context, costs neutral, profit path crimson; validator tests in `chart-colours.test.ts`; a loss never flows (waterfall with the neutral highlight) |

## All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | `charts-2.test.ts`; `charts-2.tester.test.ts` "Sankey edge cases" | Segments, additions beside the total, other expense leaving as a cost |
| Data | ☑ pass | as above | Every reason it cannot flow (missing, loss, zero result, totals or segments that do not add up, negative segment, addition after the result) shows the waterfall; folded "Other" writes no number and its tooltip lists each line |
| Content edge cases | ☑ pass | `charts-2.tester.spec.ts` collision checks | No label overlaps another label or another node at any width or at 200% text; 12 long-named segments grow the plot without overlap |
| Formatting | ☑ pass | builder + tester unit tests | "$201.2bn", "$269m" |
| Server rendering | ☑ pass | `charts-2-islands.tester.test.tsx`; `tests/ssr` | Flows, nodes and every label without JS; hydration with no warnings; the hidden half never hydrates |
| Design-system compliance | ☑ pass | crimson tests (both themes) | Profit path crimson only when the result rose; no boxes, no outlines on flows |
| Accessibility | ☑ pass | `charts-2.spec.ts`, tester spec | Screen readers: not checked by hand |
| Interaction | ☑ pass after C2-2 | tester spec and island tests | Hover on the thinnest (2px) flow shows its node; every flow shows its owner's tooltip; tap on a node; tooltips on screen at every stop |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | tester spec | Forced colours: flows GrayText, profit path Highlight, nodes CanvasText |
| Motion | ☑ pass | tester spec | Opacity 120 ms only when motion is allowed |
| Zoom (200% zoom, 200% text) | ☑ pass | tester spec "@zoom" and "switches … at 200% text" | |
| Failures (images, video, data) | ☑ pass | island scripts blocked | Nodes and values still read, no dead tab stop |
| Performance (JS budget, CLS, render time) | ☑ pass | `budgets.test.ts`, tester spec | JS: 0.98 KB gzip own chunk |
| Cross-browser (Chromium, Firefox, WebKit) | ☑ pass | see Runs | |

## Different screens

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | Waterfall; C2-2 fixed here |
| 360 | ☑ | ☑ | Waterfall (all three engines) |
| 390 | ☑ | ☑ | Waterfall |
| 430 | ☑ | ☑ | Apple: waterfall. 3-column edge case: flows (29.5em of 29em), see O-1 |
| 600 | ☑ | ☑ | Apple: waterfall (40.9em of 44em). 3-column: flows |
| 768 | ☑ | ☑ | Flows; labels readable, none overlapping (checked by test and by eye) |
| 980 | ☑ | ☑ | Flows |
| 1120 | ☑ | ☑ | Flows |
| 1440 | ☑ | ☑ | Flows (all three engines) |
| 1920 | ☑ | ☑ | Flows |
| Landscape phone 844×390 | ☑ | ☑ | Flows |
| Touch (phone, tablet) | ☑ | ☑ | Tap opens, tap outside closes |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | |
| In context (charts article fixture) | ☑ | ☑ | Added as `flows` to `/fixtures/renderer/charts/` |

## Issues found

| # | Area / screen | Problem | Expected, fix and test |
|---|---|---|---|
| C2-2 | Interaction / 320, Chromium | The waterfall fallback's tooltips for floating lines ran past the left edge of the screen | **Fixed** in the shared `ChartTooltip`. Test: "every stop's tooltip is wholly on screen" |
| C2-3 | Data / any width | More than 8 columns (possible within 16 rows: segments, 8 totals, a cost after the result) took the 8-column class, so the flows showed at 66.5em though they need up to 81.5em | **Fixed**: classes and container widths for 9 and 10 columns (the schema's maximum); wider never draws flows. Tests: "the widest statement the schema allows (10 columns) …", "the CSS switch-over widths … for 2 to 10 columns" |

## Accepted exceptions and open questions

| Exception or question | Reason | Approved by |
|---|---|---|
| O-1: design/charts.md says the waterfall shows on "every phone"; that holds for the 5-column statement, but a 3-column Sankey (no segments, net sales to gross margin to operating income) needs only 29em and shows its flows on a 430 phone | The width rule is as specified and the 3-column plot reads; the sentence in charts.md is wider than the rule. Either reword it or add a phone floor | Question for Karthik |
| O-3: a cost after the last total leaves from the result node, while the waterfall floats it below the result | Unusual statement shape; both stay truthful | Noted |
| Light test scope (closed for Chromium on 6 Dec 2026: every screen, both themes, see the full-scope re-test); Firefox and WebKit still at 360 and 1440; screen readers not checked by hand | As in the Waterfall sign-off | Karthik (standing); shared |

## Test files

- `site/tests/unit/charts-2.tester.test.ts`, `site/tests/component/charts-2-islands.tester.test.tsx`, `site/tests/e2e/components/charts-2.tester.spec.ts` (tester)
- `site/tests/unit/charts-2.test.ts`, `site/tests/e2e/components/charts-2.spec.ts` (builder); `tests/integration/budgets.test.ts`, `tests/ssr`
- `site/tests/support/sec/aapl-fy2024-companyfacts.json`: SEC facts recorded by code for the data check

## Runs (all six Charts II components together)

- **Chromium** (`--workers=1`), tester and builder specs: light 320, 360, 430, 768, 1120; dark 390, 600, 980, 1440, 1920;
  landscape light and dark; print; motion; forced colours light and dark. 1,368 runs: 1,284 passed, 70 skipped (by design:
  200% zoom below 640px, hover-only or touch-only tests, special projects), 14 failed: C2-4 (Slope, 6), C2-5 (StackedBar
  forced colours, 2), and 6 tester test issues: the tap test looked for Sankey nodes where the waterfall shows (5), and
  my "every phone gets the waterfall" assertion at 430, which became question O-1 (1). After the fixes the affected tests re-ran
  on 9 projects: 61 passed, 4 skipped. An earlier run at 768 light (82 passed, 1 skipped) and a stopped first matrix found C2-1 and C2-2.
- **Firefox** light 360 and dark 1440, **WebKit** dark 360 and light 1440, both specs (all but the load-motion and
  blocked-script tests), 200% text and zoom included: 392 runs, 364 passed, 24 skipped, 4 failed (C2-4 only, the same as Chromium).
- **Vitest** (unit, component, astro; `--maxWorkers=1 --pool=forks`): 1,409 passed. **Bun SSR**: 143 passed.
  **Integration** (HTML validity, links, budgets, tokens): 379 passed.
- Not run: Firefox and WebKit at the other widths (light scope). No load-only failures.

## Sign-off

☑ Signed (pass, with O-1 and O-3 open as questions): Opus 5.5 component tester, 21 November 2026
☑ Signed again at full scope in Chromium (pass, no defects): Opus 5.5 component tester (not the builder), 6 December 2026. Firefox and WebKit at widths other than 360 and 1440 open for the laptop.

## Screenshot baselines (#71)

Accepted 28 Nov 2026 by an Opus component tester that did not build this component. First baselines for the `Sankey/default` and `Sankey/edge-cases` fixture pages (`<main>` after every visible island has hydrated): `site/tests/e2e/components/charts-visual.spec.ts`, PNGs in `site/tests/e2e/__screenshots__/chromium-<screen>/components/charts-visual.spec.ts/`. Made in `mcr.microsoft.com/playwright:v1.65.1-noble` with `bun run test:visual:update`; Chromium, light and dark at 360 and 1440, light at 768 and 980 (site/TESTING.md, "Screenshots", says why not the whole matrix). Reason for accepting: no baseline existed; the images were reviewed against design/charts.md (one highlight, no crimson on a fall, labels whole, nothing past the column) and a second run in the image matched every one pixel for pixel. CI compares the 360 and 1440 ones on every PR (`Site screenshots (smoke, Playwright image)`), nightly all of them. This replaces the "no screenshot baselines" exception above for these screens; Firefox, WebKit and the other widths stay without pixel baselines.

## WX-3 re-test (7 December 2026, WebKit at 360 and 1440)

The looping tests that stalled in WebKit on Windows now open each stop in a fresh page (`visitEach`, `site/tests/e2e/fixtures.ts`; record in `pipeline/fixtures/SIGNOFF.md`, "WX-3 re-test"). On `webkit-{light,dark}-{360,1440}`, one worker: the whole `charts-2.spec.ts` and `charts-2.tester.spec.ts` pass (the tab-stop and tap tests 4 of 4 and 2 of 2 on the final fix; 46 skips are touch-, print- or forced-colour-only tests). Defects found: none. WX-3 is closed for this component; the other WebKit widths stay open for the laptop.
Signed: Opus 5.5 component tester (not the builder), 7 December 2026
