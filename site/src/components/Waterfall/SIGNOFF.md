# Waterfall — test sign-off

Status: **pass, signed off at full scope in Chromium** (6 December 2026); Firefox and WebKit still at 360 and 1440 only, open for the laptop. Earlier: light test scope, 21 November 2026

Cross-browser (7 December 2026, 360 and 1440 only): Firefox 436 passed, 0 failed; WebKit 432 passed, 4 failed, all harness (repeated same-tab navigation), none in the component. The other screens were not run in either engine. See "Cross-browser run".

Tester: Opus 5.5 component tester (not the builder) · Builder: Opus 5.5 component builder (issue #13, Charts II part 1) · Date: 21 November 2026
Branch / commit: `phase-3/charts/charts-2`, components at 6d17e2a; tests, fixes and this sign-off in the tester commit after it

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
- "full scope: marks as charts.md draws them": measured on screen, horizontal bars 22px with square ends and no shadow; the profit crimson and a loss in the neutral highlight in both themes; a line with no value hatched; the tooltip opened by keyboard has the popover look (paper, 1px rule border, no shadow, no radius, 12px padding, Fira).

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

## Data check (Apple fiscal 2024, against SEC XBRL)

Every statement-of-operations figure the builder typed into `bundles/charts/data.json` was compared with SEC's companyfacts
(`data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json`, 10-K accession 0000320193-24-000123, 1 Oct 2023 – 28 Sep 2024):
total net sales 391,035; cost of sales 210,352; gross margin 180,683; R&D 31,370; SG&A 26,097; operating income 123,216;
other income/(expense), net 269; income before taxes 123,485; tax 29,749; net income 93,736 (US$ m). **All match**, and every
locator (accession, us-gaap tag, period) is right. The source's URL and published date match the filing. The dimensioned
lines (products 294,866, services, the four product categories, five regions) are not in companyfacts; they add up exactly
to SEC's total net sales. No fixes were needed. The SEC facts are recorded by code in `tests/support/sec/aapl-fy2024-companyfacts.json`
and checked by `charts-2.tester.test.ts`.

## All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | `charts-2.test.ts`; `charts-2.tester.test.ts` "Waterfall edge cases" | Totals from zero (comparison), changes floating (neutral), result highlighted; labels carry the effect's sign |
| Data | ☑ pass | `charts-2.tester.test.ts` | A missing line hatches every line up to the next total, with its value; a missing first total; a mismatch names every total that does not add up ("… Gross profit or Operating profit …"); exact sums at ≥ 1e12 and 1e-8; another unit or scale left out, never converted; table keeps every line |
| Content edge cases | ☑ pass | `charts-2.tester.spec.ts` "nothing clipped, off screen or overlapping" | 16 rows (schema max), long line names ("Income before provision for income taxes") at 320 |
| Formatting | ☑ pass | `charts-2.test.ts`, `charts-2.tester.test.ts` | "−$210.4bn", "+$269m", true minus, "$1.0bn" |
| Server rendering | ☑ pass | `charts-2-islands.tester.test.tsx`; `tests/ssr` | Hydrates with no warnings; no tab stop before hydration; reuses BarChartPlot (no new JS) |
| Design-system compliance | ☑ pass | `chart-colours.test.ts`; `charts-2.tester.spec.ts` crimson tests | A loss is the neutral highlight in both themes (loss and mismatch fixtures); a profit is crimson; break-even (0) stays crimson |
| Accessibility | ☑ pass | `charts-2.spec.ts` axe light + dark; tester keyboard tests | axe clean everywhere it ran; one tab stop; named by every line and value. Screen readers: not checked by hand (none on this machine) |
| Interaction | ☑ pass after C2-2 | `charts-2.tester.spec.ts` "every stop's tooltip is wholly on screen", taps | Every stop's tooltip on screen at every width |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | tester spec forced colours (light, dark), print | |
| Motion | ☑ pass | tester spec motion | Nothing animates on load; ≤ 200 ms when allowed |
| Zoom (200% zoom, 200% text) | ☑ pass | tester spec "@zoom" | No sideways scroll, no overlap |
| Failures (images, video, data) | ☑ pass | "charts still read when their island scripts fail to load" | Bars, values and table without JS |
| Performance (JS budget, CLS, render time) | ☑ pass | `tests/integration/budgets.test.ts` | No JS of its own (BarChartPlot); page within budget; shift after fonts < 0.001 |
| Cross-browser (Chromium, Firefox, WebKit) | ☑ pass | see Runs | |

## Different screens

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | C2-2 fixed here |
| 360 | ☑ | ☑ | Firefox and WebKit too |
| 390 | ☑ | ☑ | |
| 430 | ☑ | ☑ | |
| 600 | ☑ | ☑ | |
| 768 | ☑ | ☑ | |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | Firefox and WebKit too |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | Tap opens, tap outside closes |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | Per the matrix config |
| In context (charts article fixture) | ☑ | ☑ | Added as `income` to `/fixtures/renderer/charts/` |

Each width ran once in Chromium in one theme (light 320, 360, 430, 768, 1120; dark 390, 600, 980, 1440, 1920); every colour and
axe test also switches to the other theme by `data-theme` inside the test, so both themes are checked at every width.

## Issues found

| # | Area / screen | Problem | Expected, fix and test |
|---|---|---|---|
| C2-2 | Interaction / 320, Chromium | A floating line's tooltip (Selling, general and administrative) ran 30px past the left edge: alignment by the anchor's place on the track cannot keep a 280px tooltip inside a 180px track | Tooltips stay on screen (design/charts.md, "Interaction"). **Fixed** in the shared `ChartTooltip` (nudged sideways after layout to stay 8px inside the viewport). Test: "every stop's tooltip is wholly on screen" |

## Accepted exceptions and open questions

| Exception | Reason | Approved by |
|---|---|---|
| Light test scope: full widths in Chromium only; Firefox and WebKit at 360 and 1440. Chromium now at full scope (6 Dec 2026, every screen in both themes); Firefox and WebKit at the other widths still open | Karthik's standing preference (CPU-limited laptop, another tester in parallel) | Karthik (standing) |
| No screenshot baselines | `@visual` compares only in the Linux Playwright image (site/TESTING.md) | Shared, as for #8 |
| Screen readers not checked by hand | None on this machine; names and the accessibility tree are asserted | Shared, as for #8 |

## Test files

- `site/tests/unit/charts-2.tester.test.ts`, `site/tests/component/charts-2-islands.tester.test.tsx`, `site/tests/e2e/components/charts-2.tester.spec.ts` (tester)
- `site/tests/unit/charts-2.test.ts`, `site/tests/e2e/components/charts-2.spec.ts` (builder); `tests/integration/budgets.test.ts`, `tests/ssr`

## Runs

The six Charts II components ran together; the counts are in the Sankey sign-off's "Runs" section. Chromium: every
width in one theme plus landscape, print, motion and forced colours (1,368 runs). Firefox and WebKit: 360 and 1440 with
200% text and zoom (392 runs; failures there are C2-4, Slope, only). Vitest 1,409, Bun SSR 143, integration 379: all passed.
No Waterfall test failed after C2-2.

## Sign-off

☑ Signed (pass): Opus 5.5 component tester, 21 November 2026
☑ Signed again at full scope in Chromium (pass, no defects): Opus 5.5 component tester (not the builder), 6 December 2026. Firefox and WebKit at widths other than 360 and 1440 open for the laptop.

## Screenshot baselines (#71)

Accepted 28 Nov 2026 by an Opus component tester that did not build this component. First baselines for the `Waterfall/default` and `Waterfall/edge-cases` fixture pages (`<main>` after every visible island has hydrated): `site/tests/e2e/components/charts-visual.spec.ts`, PNGs in `site/tests/e2e/__screenshots__/chromium-<screen>/components/charts-visual.spec.ts/`. Made in `mcr.microsoft.com/playwright:v1.65.1-noble` with `bun run test:visual:update`; Chromium, light and dark at 360 and 1440, light at 768 and 980 (site/TESTING.md, "Screenshots", says why not the whole matrix). Reason for accepting: no baseline existed; the images were reviewed against design/charts.md (one highlight, no crimson on a fall, labels whole, nothing past the column) and a second run in the image matched every one pixel for pixel. CI compares the 360 and 1440 ones on every PR (`Site screenshots (smoke, Playwright image)`), nightly all of them. This replaces the "no screenshot baselines" exception above for these screens; Firefox, WebKit and the other widths stay without pixel baselines.

## WX-3 re-test (7 December 2026, WebKit at 360 and 1440)

The looping tests that stalled in WebKit on Windows now open each stop in a fresh page (`visitEach`, `site/tests/e2e/fixtures.ts`; record in `pipeline/fixtures/SIGNOFF.md`, "WX-3 re-test"). On `webkit-{light,dark}-{360,1440}`, one worker: the whole `charts-2.spec.ts` and `charts-2.tester.spec.ts` pass (the tab-stop and tap tests 4 of 4 and 2 of 2 on the final fix; 46 skips are touch-, print- or forced-colour-only tests). Defects found: none. WX-3 is closed for this component; the other WebKit widths stay open for the laptop.
Signed: Opus 5.5 component tester (not the builder), 7 December 2026
