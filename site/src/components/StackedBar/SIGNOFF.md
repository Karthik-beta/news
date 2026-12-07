# StackedBar — test sign-off

Status: **pass, signed off at full scope in Chromium** (6 December 2026; rule question O-2 still open); Firefox and WebKit still at 360 and 1440 only, open for the laptop. Earlier: light test scope, 21 November 2026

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
- "full scope: marks as charts.md draws them": measured on screen, stacked rows 22px, a 2px paper gap after every segment, square ends, no shadow; a row with no parts hatched; the tooltip opened by keyboard has the popover look (paper, 1px rule border, no shadow, no radius, 12px padding, Fira).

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

## All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | `charts-2.test.ts`; `charts-2.tester.test.ts` "StackedBar and SegmentedBar" | 2–8 parts, 1–12 rows (schema); categorical colours in order, or one highlight and context; legend in part order |
| Data | ☑ pass | as above | A negative part is left out of the bar but kept in the tooltip and table; a gap is "No data"; a row with no parts is hatched; one scale for every row, a published total past the longer of bar and total; another unit left out |
| Content edge cases | ☑ pass | tester spec collision checks | Long row label at 320 and 200% text; no label or total overlaps |
| Formatting | ☑ pass | unit tests | "−5%" in the tooltip, true minus |
| Server rendering | ☑ pass | `charts-2-islands.tester.test.tsx` | Hydration with no warnings |
| Design-system compliance | ☑ pass after C2-5 | crimson tests both themes; `chart-colours.test.ts` | "Europe" (rose) crimson; "Greater China" (fell) the neutral highlight in bar and legend, light and dark |
| Accessibility | ☑ pass | builder axe; tester keyboard | One tab stop, a stop per row. Screen readers: not checked by hand |
| Interaction | ☑ pass | tester spec | Tooltip per row lists every part; on screen at every width; taps |
| Themes (light, dark ×2, forced colours, print) | ☑ pass after C2-5, C2-6 | tester spec | |
| Motion | ☑ pass | tester spec | |
| Zoom (200% zoom, 200% text) | ☑ pass | tester spec | |
| Failures (images, video, data) | ☑ pass | island scripts blocked | |
| Performance (JS budget, CLS, render time) | ☑ pass | `budgets.test.ts` | JS: 0.85 KB gzip own chunk (shared with SegmentedBar) |
| Cross-browser (Chromium, Firefox, WebKit) | ☑ pass | see Runs | |

## Different screens

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | |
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
| Touch (phone, tablet) | ☑ | ☑ | |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | |
| In context (charts article fixture) | ☑ | ☑ | Added as `regionmix` |

Each Chromium width ran in one theme; colour and axe tests switch to the other theme inside the test.

## Issues found

| # | Area / screen | Problem | Expected, fix and test |
|---|---|---|---|
| C2-5 | Data, themes / every screen, Chromium (seen in forced colours) | A row with every part missing showed an empty outlined box, not the hatch: `.stacked-bar__segment { background: … }` loads after ChartFigure.css and the shorthand wiped `.chart-hatch`'s background image | A mark with no data is hatched (design/charts.md, "Missing data"). **Fixed**: `background-color` instead of the shorthand, and a transparent ground under the hatch. Tests: "a mark with no data is hatched, never an empty box (C2-5)", forced-colours "keeps every mark visible" |
| C2-6 | Themes: forced colours / 1440, light and dark | A highlighted part that fell was drawn in CanvasText like every other part (only `highlight` mapped to `Highlight`), so the subject was lost | As the bar chart: either highlight role is `Highlight`. **Fixed** in StackedBar.css. Test: "forced colours: a highlighted part that fell is drawn in Highlight …" |
| C2-2 | Interaction / 320 | (shared tooltip; no StackedBar stop failed, fix applies) | See the Waterfall sign-off |

## Accepted exceptions and open questions

| Exception or question | Reason | Approved by |
|---|---|---|
| O-2: the "fell" rule compares the highlighted part's value in the last row with the first row (the line rule). That only means "fell" when rows are periods in time order. With rows that are categories (countries, segments) a highlighted part is drawn neutral just because the last row's value is smaller than the first's | Rule as written in design/charts.md; every fixture's rows are periods. Options: apply the rule only when every row label is a period, or take an explicit `fell`/comparison from the page writer | Question for Karthik |
| Light test scope (closed for Chromium on 6 Dec 2026: every screen, both themes, see the full-scope re-test); Firefox and WebKit still at 360 and 1440; screen readers not checked by hand | As in the Waterfall sign-off | Karthik (standing); shared |

## Test files

- `site/tests/unit/charts-2.tester.test.ts`, `site/tests/component/charts-2-islands.tester.test.tsx`, `site/tests/e2e/components/charts-2.tester.spec.ts` (tester)
- `site/tests/unit/charts-2.test.ts`, `site/tests/e2e/components/charts-2.spec.ts` (builder); `tests/integration/budgets.test.ts`

## Runs

Shared with the other Charts II components; counts in the Sankey sign-off. StackedBar failures: C2-5 in forced colours
light and dark (2); after the fix the StackedBar tests re-ran on 9 projects and passed.

## Sign-off

☑ Signed (pass, O-2 open as a question): Opus 5.5 component tester, 21 November 2026
☑ Signed again at full scope in Chromium (pass, no defects): Opus 5.5 component tester (not the builder), 6 December 2026. Firefox and WebKit at widths other than 360 and 1440 open for the laptop.

## Screenshot baselines (#71)

Accepted 28 Nov 2026 by an Opus component tester that did not build this component. First baselines for the `StackedBar/default` and `StackedBar/edge-cases` fixture pages (`<main>` after every visible island has hydrated): `site/tests/e2e/components/charts-visual.spec.ts`, PNGs in `site/tests/e2e/__screenshots__/chromium-<screen>/components/charts-visual.spec.ts/`. Made in `mcr.microsoft.com/playwright:v1.65.1-noble` with `bun run test:visual:update`; Chromium, light and dark at 360 and 1440, light at 768 and 980 (site/TESTING.md, "Screenshots", says why not the whole matrix). Reason for accepting: no baseline existed; the images were reviewed against design/charts.md (one highlight, no crimson on a fall, labels whole, nothing past the column) and a second run in the image matched every one pixel for pixel. CI compares the 360 and 1440 ones on every PR (`Site screenshots (smoke, Playwright image)`), nightly all of them. This replaces the "no screenshot baselines" exception above for these screens; Firefox, WebKit and the other widths stay without pixel baselines.

## WX-3 re-test (7 December 2026, WebKit at 360 and 1440)

The looping tests that stalled in WebKit on Windows now open each stop in a fresh page (`visitEach`, `site/tests/e2e/fixtures.ts`; record in `pipeline/fixtures/SIGNOFF.md`, "WX-3 re-test"). On `webkit-{light,dark}-{360,1440}`, one worker: the whole `charts-2.spec.ts` and `charts-2.tester.spec.ts` pass (the tab-stop and tap tests 4 of 4 and 2 of 2 on the final fix; 46 skips are touch-, print- or forced-colour-only tests). Defects found: none. WX-3 is closed for this component; the other WebKit widths stay open for the laptop.
Signed: Opus 5.5 component tester (not the builder), 7 December 2026
