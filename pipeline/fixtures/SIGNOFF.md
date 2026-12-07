# Fixture pages — test sign-off

Status after the cross-browser round (7 December 2026, `main` at `d3698c6`, narrowed scope): **Firefox: 0 failed in a
partial run** (3,066 passed, 848 skipped, stopped at 3,914 of 8,310 runs); **WebKit at 360 and 1440, light and dark:
1,166 passed, 334 skipped, 4 failed** after two test fixes, the 4 a harness stall (WX-3, open). No defect in the pages.
The Clerk seed's `sort_order` passes on Postgres 17. The rest of both engines' matrices and the Docker baselines
were not run. See "Cross-browser round" below.

Status after the eighth round (7 December 2026, PR #206 at `d2e084d` plus this round's commits): **signed for
Chromium.** FP-19 and FP-20 are closed, except the accepted FP-19 gap below 22em of plot (minor, recorded). See
"Eighth round" below.

Earlier status, after the seventh round (6 December 2026, commit `11c69f1`): **signed for Chromium.** FP-18 is closed: no two
x labels of any chart on the seven pages meet at any width from 300 to 1920px or at up to 200% text, and policy-decision's
phone axis reads 2023 and 2026. Every touched chart spec and all three fixture specs pass on every Chromium screen. Two new
minors in component galleries, on none of the seven pages, go back to the chart builder: FP-19 (StepLineChart drops the
last of two dates on a phone; a regression from 11c69f1) and FP-20 (Heatmap labels break inside words at 200% text on
phones; there before). Open for the laptop before Karthik's approval: Firefox, WebKit, `bun run test:visual` baselines and
the Clerk seed's `sort_order` on Postgres. See "Seventh round" below.

Earlier status (sixth round, 5 December 2026, commit `6edd5bf`): **not signed.** FP-15, FP-16 and FP-17 are
closed (FP-17: the stored pages shift at most 0.0096 at 600, was 0.30), and the decision's change now follows the
decision's own date. One new major: FP-18, the policy-decision step chart's x-axis labels "2023" and "2024" overlap
at 320 and 360 (and at 600 with 200% text). Firefox, WebKit and the Docker baselines did not run. See "Sixth round"
below; the fifth round's record follows it unchanged.

Earlier status (fifth round, 5 December 2026, commit `0c45375`): **not signed.** FP-11, FP-13 and FP-14 are closed;
FP-12 is closed except at 600, where the new masthead brings back a 0.30 font-swap shift on all seven pages (FP-17,
major). Two new minors: FP-15 (`/tech` and `/business` answer 404 on the production taxonomy; must close before the
first publish) and FP-16 (under forced colours the current section no longer shows). No regression in the SSR shell.
Firefox and WebKit could not run. See "Fifth round" below; the fourth round's record follows it unchanged.

Earlier status (fourth round, 5 December 2026): **not signed.** The fixture route still passes everything the
earlier rounds checked, on every Chromium screen. Three new majors and one minor are open: FP-11 (the stored article
page has no skip link, masthead or footer), FP-12 (the stored head preloads no font, so the page moves by up to 0.596
while its fonts load), FP-13 (the explainer's and macro-release's data tables push their figures out of view) and FP-14
(minor: policy-decision's decision never states its change). Firefox and WebKit could not run in this round. See
"Fourth round" below. The third re-test's record follows it unchanged. Karthik's side-by-side approval of the seven
pages (#17, the Phase 3 exit) is a separate step.

Earlier status (third re-test, 30 November 2026): **signed off.** All seven pages pass. FP-7, FP-8 and FP-10 are
closed (commit `f713dd2`, tested below); FP-1 to FP-6 stay closed and FP-9 is the orchestrator's baseline regeneration.
Open, minor, not blocking: O-2, O-5, O-6 (accepted; O-1 and the deferred `withScale` case closed in #131, see the last section) and
two new observations (O-7, O-8). O-4 (relative links on a bare article URL) still needs a decision before the first
page is published; it does not affect the fixture pages. See "Third re-test" below; the earlier records follow it unchanged. Karthik's
side-by-side approval of the seven pages (#17, the Phase 3 exit) is a separate step.

Scope: the seven fixture pages of #17 (Development Plan 3.5) as Plate rendered them into `pipeline/fixtures/pages/`
(`earnings`, `explainer`, `macro-release`, `major-report`, `news-story`, `policy-decision`, `science`), served by the
built site at `/fixtures/pages/<page>/` (`site/src/pages/_fixtures/pages/`). This is the component library in
context: KeyFigures and KeyFigure (with sparkline and change line), Prose, Waterfall, BarChart, ColumnChart,
LineChart, StepLineChart, DataTable, PolicyDecision, Timeline, Quote, Finding, ImageFigure, Note, the SourceRef
popovers, the sources panel and the disclaimer.

Tester: Opus 5.5 component tester (did not build the pages, the renderer or the components) · Builders: Opus feature
builder and component builder (#17) · Date: 29 November 2026
Branch / commit: `phase-4/site/fixture-signoff` from `main` at 5170161 (after #107 merged); tests and this sign-off in
the commits after it.

## Cross-browser round (7 December 2026, Firefox and WebKit, narrowed scope)

Tester: Opus 5.5 component tester, not the builder of the pages, the renderer, the components or any fix, and the
writer of none of the earlier rounds' tests · Date: 7 December 2026 · Commit tested: `d3698c6` on `main` (#197 and
#198 merged), branch `test/xbrowser-signoff` · Fixture build (`NEWS_FIXTURES=1`) served by `wrangler dev`, Windows
laptop, Playwright 1.65.1 (Firefox 159, WebKit 27.2).

**Scope, as run.** The full Firefox matrix was started and stopped part way because it held the laptop's CPU too
long; the rest was narrowed to the smoke viewports with one worker. Nothing below 360 or between 360 and 1440, no
landscape, print or motion project, ran in WebKit; in Firefox the run covered part of the projects only.

| Engine | Projects | Specs | Runs | Passed | Skipped | Failed |
|---|---|---|---|---|---|---|
| Firefox | every `firefox-*` project (24), 2 workers, **stopped at 3,914 of 8,310 runs** | `fixture-pages*.spec.ts` (all four tester specs, sixth and seventh included) and `renderer/fixture-pages.spec.ts` | 3,914 | 3,066 | 848 | 0 |
| WebKit | `webkit-light-360`, `webkit-dark-360`, `webkit-light-1440`, `webkit-dark-1440`, 1 worker | the same five specs | 1,504 | 1,134 (1,166 after the test fixes below) | 306 (334) | 64 (4) |

Not run: the remaining 4,396 Firefox runs (which projects were left is not recorded: the dot reporter was stopped
before its summary); WebKit at 320, 390, 430, 600, 768, 980, 1120 and 1920, landscape, print and motion;
`bun run test:visual` (baselines, Docker image); screen readers.

**WebKit failures, all in the tests, none in the pages.** No defect in a page, the renderer or a component was found
in either engine.

| # | Tests (WebKit, all four projects) | Cause | Done |
|---|---|---|---|
| WX-1 | Reader spec "skip link, landmarks, masthead and footer …" (28), "every chrome link takes focus in order …" (28) | Playwright's WebKit never tabs to links, as Safari by default ("Press Tab to highlight each item" off); Tab and Alt+Tab both skip them (probed). The repo's other specs already allow for it | Fixed in the tests, as the other specs do: the skip link is focused directly in WebKit and the "next Tab lands in main" step runs in the other engines only; the focus-order test skips WebKit. The 28 skip-link runs then passed 28 of 28 |
| WX-2 | Renderer "a citation popover opens from the cited figure … Escape closes it" (4) | WebKit takes focus off a button on click (Safari's behaviour), so Escape has no focus to return. Opened from the keyboard, focus returns (probed) | Fixed in the test: WebKit opens it from the keyboard. 4 of 4 passed |
| WX-3 | Renderer "primitive gallery pages › all galleries pass axe" (4) | **Open, harness.** Navigating one page through several galleries stalls in WebKit on Windows: `page.goto` to the Rule gallery never sees `load` (4 min timeout), while the page itself loads complete when opened on its own (probed: `readyState` complete, no request pending). Same cause as the WebKit failures in the image and Charts II specs | **Closed 7 Dec 2026** (`phase-3/components/issue-11-tests`): `visitEach` in `site/tests/e2e/fixtures.ts` opens each stop after the first in a fresh page of the same context and closes it after the stop; the console guard listens on the context and ignores what a closed stop page cancels. Applied to the renderer gallery axe test, the Charts II tab-stop and tap tests and the image four-states and fallback-read-once tests. WebKit 360 and 1440, light and dark: all pass (see "WX-3 re-test" below) |

Firefox: nothing failed in the part that ran.

**Clerk seed `sort_order` on Postgres.** The `news` Compose stack was already up and healthy (Postgres 17 with
pgvector 0.8.1, in use by the local stack), so `bun run infra:up` and `infra:down` were not run, to leave it as it
was. `bun run test:integration` with the main checkout's `.env`: workspaces all passed (site 684, worker-api 75,
worker-search 21, worker-mcp 9); the CLI's Postgres tests 205 passed, 3 failed, all from this laptop's environment
and none touching Clerk: `hotline_contract::every_contracted_command_has_a_handler…` and
`home::home_rollback_is_accepted_only_from_board` refuse or reach the local API because `.env` sets
`NEWS_API_ORIGIN`; `chief::the_hotline_gates_h_commands…` expects `news run status` to say the service is down, and
the Bureau service is running here. Re-run with `NEWS_API_ORIGIN` unset: 207 passed, 1 failed (the same `chief`
test). None of the known Postgres 16 / pgvector 0.6 embedding failures appeared (this Postgres is 17). A new check in
`wire::sources_snapshots_and_the_ledger_end_to_end` (`cli/crates/news/tests/postgres/wire.rs`) now measures the
change itself: top-level nodes given a stale order and changed names, re-seeded, come back in the masthead's order
(Tech, Business, Finance, Economy, Science) with their names kept. It passed.

**Hand checks** (attached screenshots, review only, not committed): see ImageFigure's SIGNOFF.md.

### Cross-browser sign-off

◐ Firefox: no failure in the 3,914 runs made (about 47% of its matrix); the rest not run. ◐ WebKit at 360 and 1440,
light and dark: pass apart from WX-3, a harness stall in one renderer gallery test, open with its fix written above.
No defect in the seven pages. Still open before Karthik's side-by-side approval: the rest of the Firefox and WebKit
matrix, WX-3, `bun run test:visual` baselines in the Playwright image.
Opus 5.5 component tester (cross-browser round), 7 December 2026

## WX-3 re-test (7 December 2026, WebKit at 360 and 1440)

Tester: Opus 5.5 component tester, not the builder of the pages or components · Branch `phase-3/components/issue-11-tests` from `main` at `97f3bb5` · fixture build served by `wrangler dev`, one worker, `webkit-{light,dark}-{360,1440}`.

The fix, as the cross-browser round wrote it: one fresh page per stop (`visitEach`, `site/tests/e2e/fixtures.ts`). A first pass that left the stop pages open no longer stalled (every stop loaded), but the open pages slowed WebKit until the 5-stop tab test and the 7-gallery axe test hit the 60 s timeout. So each stop page is now closed after its stop, the console guard ignores what that close cancels, and the gallery axe test is `test.slow()` in WebKit (axe takes about 15 s a page there).

| Run | Runs | Passed | Skipped | Failed |
|---|---|---|---|---|
| `renderer/fixture-pages.spec.ts`, `charts-2.spec.ts`, `charts-2.tester.spec.ts`, whole specs | 660 | 607 | 46 | 7, all three looping tests on the first version of the fix (open pages) |
| The three looping tests again, on the final fix | 12 | 10 | 2 (tap test, no touch at 1440) | 0 |
| `chrome-text-media.tester.spec.ts`, the image IMG-1b tests (four states included) | 32 | 24 | 8 (forced colours, or no `::after` in WebKit) | 0 |

**WX-3: closed.** Nothing in the components or pages changed. Still open from the cross-browser round: the other WebKit widths, landscape, print and motion; the rest of the Firefox matrix; `bun run test:visual` baselines in the Playwright image.
Opus 5.5 component tester, 7 December 2026

## Eighth round (FP-19 and FP-20, PR #206)

Tester: an Opus 5.5 component tester that built none of the fixes · Date: 7 December 2026 · Commits tested: `7c1dba5`
(the fix), `9a14448` (renderer 1.3.3, bundles re-rendered), merged with `main` at `d2e084d`. Chromium only
(`chromium-*`); Firefox and WebKit are a separate pass.

**Verdict: pass (Chromium).** FP-19 and FP-20 are closed apart from one accepted minor gap.

- **FP-19, closed, with an accepted gap.** The last of the StepLineChart edge fixture's two dates shows on every
  plot of 22em or more (from a 330px screen at 100% text). Below 22em it does not, though both would fit: 304 to 328px
  at 100% text and 600 to 640px at 200% (E8-1, every 2px). The chart's event label still names the date there. This
  was decided before the round: **accepted as a known minor, not fixed.** The first and last dates never meet at any
  width.
- **FP-20, closed.** Tight labels wrap only between words. When just the first and last are left and they do not fit
  side by side whole, the last takes a row of its own below. On the Heatmap galleries at 320px and 200% text this
  makes an axis about 150px tall, with each label whole and on its own stop. Nothing overlaps, nothing leaves the
  axis, and the source line below stays clear (E8-2). By eye this is acceptable under `design/charts.md`, "Large
  text": text is never rotated, labels are never smaller than 12px, and the axis grows to fit its labels. Labels
  that fit side by side keep one row: policy-decision's "2023" and "2026" at 200% text (E8-3).
- **Not a defect: a weak position cue (O-19).** On the narrowest axes (the Heatmap galleries at 320px and 200% text)
  the two stacked labels sit almost directly above each other. So the reader cannot tell from position alone which
  column each one names. Earliest-on-top still reads, and the data table is one click away.
- **Found during the round and fixed by the builder.** The first commit changed the x-label markup without
  re-rendering the bundles, so four bundle re-render tests failed (`tests/unit/fixture-pages.tester.test.ts`), as did
  Rust's `plate_renders_each_page_to_its_committed_bundle`. `9a14448` moved the renderer to 1.3.3 and re-rendered the
  bundles. All three are green now.

Runs (one heavy job at a time):

| Suite | Result |
|---|---|
| Vitest, `bun run test` | 2,695 passed, plus 187 SSR tests passed |
| Seventh-round spec on `chromium-*`, every test (S7-1/S7-2 sweeps 300 to 1920px at 100/150/200% text, S7-3 to S7-6, FP-19, FP-20 as plain tests), before the re-render | 1,014 passed, 768 skipped by design |
| After the re-render and the merge of `main`: the stored-page tests of the seventh spec, the sixth-round FP-18 tests, FP-19, FP-20 and the new spec | 580 passed, 300 skipped by design |
| `bun run test:visual -- --project=smoke-*` (Docker on Kiri) | See the ChartFigure sign-off |

Tests added: `site/tests/e2e/fixture-pages.eighth.tester.spec.ts` (E8-1 to E8-3). The FP-19 gap is a recorded
annotation and cannot grow past 328px without failing.

Eighth-round sign-off: ☑ signed for Chromium. Opus 5.5 component tester (eighth round), 7 December 2026.

## Seventh round (re-test after the fix commit 11c69f1)

Tester: an Opus 5.5 component tester that built none of the pages, the renderer, the components or the fixes, and
wrote none of the first six rounds' tests · Date: 6 December 2026 · Commit tested: `11c69f1` on `work/issue-17`
(renderer 1.3.2, the seven bundles re-rendered). An earlier seventh-round run was stopped by a restart; its
uncommitted files were reviewed and kept: the seventh-round spec (it measures the labels as drawn and passes as
intended; its FP-19 was re-found here by hand), three pre-existing keys added to `data-charts-r1.known.json` (390,
the 844px landscape and 1920 had never run that audit; the keys are the end label and value labels already listed at
the neighbouring widths and in the ChartFigure sign-off, nothing from the x-label plan), and the two-frame wait in
`watchLayoutShift` (see "Font-swap CLS at 600" below). Stale `wrangler dev` servers of that run were stopped first.

Scope: FP-18 as fixed: the shared x-label plan (`xLabelPlan`, `site/src/components/ChartFigure/scale.ts`) now picks
each label set for the narrowest plot that shows it and checks labels where they sit; it serves ColumnChart,
LineChart, StepLineChart, Histogram and Heatmap, so their chart specs were re-run, with the FP-18 tests, all three
fixture specs (every page, not only policy-decision: every bundle was re-rendered) and the renderer's fixture pages.
Chromium only, every `chromium-*` project.

### Verdict

**Signed for Chromium.** FP-18 is closed: policy-decision's step chart shows "2023" and "2026" on a phone, "2023" to
"2026" on a wide screen, and no two x labels of any chart on the seven pages meet at any width from 300 to 1920px or
at 100%, 150% or 200% text. Every test of the touched charts and of the seven pages passes on every Chromium
screen; nothing known fails on the seven pages. Two new minors, both in component galleries and on none of the seven
pages, go back to the chart builder and do not hold #17: FP-19 (a regression from 11c69f1 in StepLineChart) and
FP-20 (there before it, in Heatmap). Firefox, WebKit, the Docker baselines and the Clerk seed on Postgres stay open
for the laptop (see "Seventh-round sign-off").

### Per page

| Page | Verdict | Open findings |
|---|---|---|
| earnings | pass (Chromium) | O-6 |
| explainer | pass (Chromium) | O-2, O-5, O-11 |
| macro-release | pass (Chromium) | O-11 |
| major-report | pass (Chromium) | O-5 |
| news-story | pass (Chromium) | |
| policy-decision | pass (Chromium) | |
| science | pass (Chromium) | |

### Earlier findings re-tested

| # | Result | Evidence |
|---|---|---|
| FP-18 | **Closed** | The sixth round's FP-18 tests (plain tests since 11c69f1) pass on every Chromium project, stored and fixture route, 100% and 200% text (308). The seventh-round spec measures every x axis as drawn on the five chart galleries the plan serves (default and edge cases), the renderer's chart page and the seven pages, fixture route and stored: every width from 300 to 598px in 6px steps and 600 to 1920px in 20px steps, at 100%, 150% and 200% text, both themes: no overlap, no label off the screen, every label over its own stop, first and last kept (but FP-19), the thinning even. Policy-decision at 100% to 200% text in 25% steps: first year 2023, last 2026, at least 2px between labels. By eye: policy-decision, explainer and macro-release at 320, 390 and 1440, light and dark, 100% and 200% text: no overlap, endpoints kept; the explainer's and macro-release's middle label ("May 2025") shows only where it fits |
| FP-15, FP-16, FP-17, decision change | **Still closed** | The three fixture specs re-run in full on `chromium-*` (5,201 passed), CLS under 0.1 on every screen as stored (sixth-round spec) |

### New findings

| # | Area / screen | Problem | Expected (spec) · where · failing test |
|---|---|---|---|
| FP-19 | Content edge cases, different screens / StepLineChart edge fixture "A path with a missing decision", 306 to 571px at 100% text (Chromium, both themes); every screen from 600px at 200% text | **Minor, regression from 11c69f1.** A two-date step axis ("26 January 2022", "15 June 2022", both pinned) shows only its first label on a phone, though both fit with room to spare (at 390: 263px of axis for 99px + 80px of labels). The plan sizes the phone set for the narrowest plot that could show it (a 20em plot at 200% text with the wide end column), and with two labels that do not fit there it keeps just the first. Before 11c69f1 a set always kept at least two labels. On this fixture the event label still names the date; on a plain two-date line it would not | charts.md, "Axes and scales": thin labels on phones, the first and last kept. Expected: the last label shows wherever first and last fit side by side, or the phone set is chosen for the plot as drawn. Where: `fittingStops` / `xLabelPlan`, `site/src/components/ChartFigure/scale.ts`. Test: `site/tests/e2e/fixture-pages.seventh.tester.spec.ts` "FP-19 the last x label is shown wherever the first and last fit side by side" (`test.fail` at 360, 390 and 430) |
| FP-20 | Zoom (200% text), different screens / Heatmap galleries (default and edge cases) at 320 to 390px, both themes (Chromium); also the 1e17 and 1e-8 edge fixtures of ColumnChart and LineChart at 320 | **Minor, there before 11c69f1** (the tight-label code and CSS are unchanged by it). In a tight axis the x labels wrap with `overflow-wrap: anywhere`, and where the heatmap's row names leave the cells a few dozen px they break inside words and years: "Ja / n / 20 / 24", "fisca / l / 2020", "2 / 0 / 1 / 9", digits stacked like vertical text. Nothing overlaps and the data table reads, so the overlap tests never saw it; found by eye in this round's 200% text shots | charts.md: tight labels wrap half the way to their neighbours; never rotate text. Expected: labels wrap only between words, and a tight axis thins further (or shows only first and last) when a word does not fit. Where: `ChartFigure.css` and `Heatmap.css` (`overflow-wrap: anywhere`), `tightLabels` in `scale.ts`. Test: seventh-round spec "FP-20 … x labels keep whole words at 200% text" (`test.fail` at 320 and 360); "S7-6" guards the seven pages and the plan's default galleries, which never break a word |

### Font-swap CLS at 600

The fixer saw the ChartFigure gallery's "does not move once the fonts are in" check fail once at 600 (0.019). Not
real: a harness race. The gallery ships no script, so nothing but the fonts can move it. A probe of 60 cold loads at
600 that starts counting right after `document.fonts.ready` caught a 0.0192 shift in 28 of them, always the same
nodes (the source line and the legend items, re-laid in the loaded faces); with the web fonts blocked, 0 of 30; with
two animation frames' wait after `fonts.ready`, 0 of 60. `fonts.ready` resolves before the frame that lays text out
in the new faces, so the swap itself (recorded, never asserted, TESTING.md) could land in the post-font count. The
kept change waits those two frames in `watchLayoutShift` (`site/tests/e2e/fixtures.ts`); the CLS since navigation is
still recorded on every run. The check then passed 50 of 50 at 600 (light and dark), and in every project of the
data-charts run.

### Observations (not blocking)

- **O-17.** A centred last label of a short column axis (eight columns or fewer, not pinned) runs a few px past the
  plot into the page margin at phone widths ("fiscal 2024" at 320-430); recorded per run, already a known key in
  `data-charts-r1.known.json`. It never leaves the screen.
- **O-18.** With the web fonts blocked (the Arial-metric fallback) some neighbouring x labels touch by up to 0.5em:
  the plan measures Fira Sans. Only while the fonts are missing; recorded per run. No label leaves the screen and no
  endpoint is lost.
- **Thinning reads true.** The phone sets are evenly spaced (policy-decision 2023 then 2026, years at a constant
  step, only the last gap shorter); nothing suggests a gap in the data.
- O-2, O-5, O-6, O-9, O-10, O-11, O-12, O-14, O-15 and O-16 unchanged.

### All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | three fixture specs, renderer fixture pages (re-run) | Renderer 1.3.2 in every bundle |
| Data | ☑ pass | reader spec (re-run) | Every number still traces to data.json |
| Content edge cases | ☑ pass | S7-1 to S7-4, S7-6, FP-18; chart specs | FP-19, FP-20 in galleries only, open |
| Formatting | ☑ pass | unit (re-run) | |
| Server rendering | ☑ pass | XL-6 (server labels match hydrated), SSR in Bun (re-run) | |
| Design-system compliance | ☑ pass | chart and fixture specs (re-run); screenshots | |
| Accessibility | ☑ pass | axe on every screen (re-run) | Screen readers: none by hand |
| Interaction | ☑ pass | tooltips, table toggle (re-run) | |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | every `chromium-*` project | |
| Motion | ☑ pass | `chromium-motion`, reduced motion (re-run) | |
| Zoom (200% zoom, 200% text) | ☑ pass | S7-1 at 150% and 200% text, FP-18, XL-3, chart reflow tests | FP-20 in Heatmap galleries |
| Failures (images, video, data) | ☑ pass | earlier specs (re-run); S7-5 fonts blocked | O-18 |
| Performance (JS budget, CLS, render time) | ☑ pass | CLS on every screen (re-run); 50 repeats at 600 | Font-swap race explained above |
| Cross-browser (Chromium, Firefox, WebKit) | ☐ pass ☐ fail ☑ not run | Chromium only | Firefox and WebKit not installed here. Open, for the laptop |

### Different screens

Every `chromium-*` project: 20 width projects, 2 landscape, print, motion, 2 forced colours; the S7-1 sweep adds
every 6px from 300 to 598 and every 20px from 600 to 1920, at three text sizes.

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | FP-18 closed. FP-20 (Heatmap gallery, 200% text) |
| 360 | ☑ | ☑ | FP-18 closed. FP-19, FP-20 (galleries) |
| 390 | ☑ | ☑ | FP-19, FP-20 (galleries) |
| 430 | ☑ | ☑ | FP-19 (gallery) |
| 600 | ☑ | ☑ | FP-18 at 200% text closed |
| 768 | ☑ | ☑ | |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | Project matrix |
| In context (article, home fixtures) | ☑ | ☑ | Stored pages and fixture route; galleries alone |

Screenshots looked at by eye (review shots, not committed): the charts of policy-decision, explainer and
macro-release at 320, 390 and 1440, light and dark, 100% and 200% text; the Heatmap galleries and the ColumnChart,
Histogram, LineChart and StepLineChart default galleries at 320 and 1440 in both themes and text sizes; the
StepLineChart edge fixture at 320 to 600 (FP-19). No baselines written (no Docker daemon here; this Chromium,
build 1243, is not the lockfile's).

### Seventh round runs

Built once with `NEWS_FIXTURES=1 NEWS_PREVIEW=1 CLOUDFLARE_ENV=local`, served by `wrangler dev` on 4691 (fixture-set
servers 4692 to 4694), Playwright with the pre-installed Chromium through a local config (not committed), three
workers, one heavy run at a time.

- **FP-18 tests**, sixth-round spec: 308 passed.
- **Seventh-round spec**: S7-1/S7-2 sweep 650 passed, 450 skipped (the sweep runs from the 320 and 1440 projects);
  S7-3, S7-4, S7-5 and FP-19 114 passed (FP-19's 6 failing as written), 282 skipped; S7-6 and FP-20 250 passed
  (FP-20's 8 failing as written), 36 skipped.
- **x-label-plan.tester**: 420 passed, 614 skipped.
- **data-charts.spec, data-charts.tester, data-charts-r1.tester**: 3,160 passed, 324 skipped, 0 failed (20.6 min).
- **charts-3.spec and charts-3.tester**: 1,408 passed, 68 skipped, 0 failed (13.5 min).
- **extension-set.spec, extension-set.tester, renderer/fixture-pages**: 1,963 passed, 270 skipped, 0 failed (11.5 min).
- **fixture-pages.tester, fixture-pages.reader.tester, fixture-pages.sixth.tester**: 5,201 passed, 776 skipped,
  0 failed (29.0 min).
- **ChartFigure gallery CLS** at 600, 25 repeats per theme: 50 of 50 with the two-frame wait, 50 of 50 without (the
  race is rare under Playwright; the probe above shows it).
- **Vitest** `bun run test`: site 66 files, 2,687 passed; workers 363 + 19 + 45 + 173 passed. `bun run typecheck`:
  0 errors. Biome on the changed test files: clean.
- In all: 13,574 Playwright runs passed, 2,820 skipped by design, 0 unexpected; 14 known-defect runs failing as
  written (FP-19, FP-20).
- **Not run**: Firefox, WebKit (not installed here), `bun run test:visual` (no Docker daemon), the Clerk seed against
  Postgres (no database), screen readers.

### Tests added in this round

- `site/tests/e2e/fixture-pages.seventh.tester.spec.ts`: S7-1 to S7-6 (every x axis as drawn, every width 300 to
  1920px at three text sizes, endpoints, even thinning, the policy-decision axis, heatmaps with 14ch names, the
  fallback face, whole words) and the known defects FP-19 and FP-20 as `test.fail`.
- `site/tests/e2e/components/data-charts-r1.known.json`: the 390, landscape and 1920 keys (pre-existing, see above).
- `site/tests/e2e/fixtures.ts`: `watchLayoutShift` starts counting two frames after the fonts are in.

### Seventh-round sign-off

☑ Signed for Chromium: the seven fixture pages pass every area on every Chromium screen, with no known failure on
them. FP-19 and FP-20 (minor, component galleries only) go back to the chart builder; each has a `test.fail` that
turns red when fixed. Open, to pass on the laptop before Karthik's side-by-side approval of the seven pages (#17,
the Phase 3 exit): the three fixture specs and the seventh-round spec on `firefox-*` and `webkit-*`;
`bun run test:visual` for the baselines in the Playwright image; the Clerk seed's `sort_order` update against
Postgres (`bun run test:integration`).
Opus 5.5 component tester (seventh round), 6 December 2026

## Sixth round (re-test after the fix commit 6edd5bf)

Tester: an Opus 5.5 component tester that built none of the pages, the renderer, the components or the fixes, and
wrote none of the first five rounds' tests · Date: 5 December 2026 · Commit tested: `6edd5bf` on `work/issue-17`
(renderer 1.3.1, the seven bundles re-rendered). An earlier sixth-round run was cut short by a restart; its
unfinished test files were reviewed, kept (they test the right things and pass as intended) and finished here.

Scope: FP-15, FP-16 and FP-17 as fixed; the Fixer's new rule for a decision's change (`Replaced` only for single-day
observations of the decision's own rate series, dated the decision day or the next); the change's reference written
once in PolicyDecision; the shared preload list (`SHELL_ASSETS.preloadFonts`, now read by the renderer, Shell.astro,
StaticPage.astro and the fixture layout), which touches every server-rendered page, so the SSR shell, static pages
and Masthead tests were re-run as well. Chromium full matrix, light and dark, print, forced colours, motion, zoom.

### Verdict

**Not signed.** Every fix of 6edd5bf holds on every Chromium screen, with no regression in the SSR shell, the static
pages or the chrome components. One new finding, **FP-18 (major)**, found by eye in this round's screenshots: on
policy-decision the step chart's first two x-axis labels overlap at 320 and 360 ("2022024"). It was in the earlier
rounds' pages too (the chart is unchanged apart from the version stamp); their checks compared SVG text and the
viewport, never the HTML axis labels with each other. Firefox, WebKit and the Docker baselines did not run here.

Chromium-only sign-off, decided: the skill makes cross-browser an area like any other, and a sign-off may leave an
area open only when the gap is written down and nothing known is failing. Firefox, WebKit and the baselines are such
a gap: no engine-specific code changed in 6edd5bf (one shared list of `<link rel="preload">`, a forced-colours rule
that only Chromium emulates, server-side Rust and a `data-ref` attribute), so they would not block a Chromium
sign-off; they stay open items that must pass on the laptop before Karthik's side-by-side approval (#17, the Phase 3
exit). But FP-18 is a known failure on Chromium, so this round signs nothing. When FP-18 is fixed, a re-run of the
FP-18 tests and the policy-decision rows of both fixture specs on `chromium-*` is enough for a Chromium sign-off, with
Firefox, WebKit and the baselines listed as open.

### Per page

| Page | Verdict | Open findings |
|---|---|---|
| earnings | pass (Chromium) | O-6 |
| explainer | pass (Chromium) | O-2, O-5, O-11 |
| macro-release | pass (Chromium) | O-11 |
| major-report | pass (Chromium) | O-5 |
| news-story | pass (Chromium) | |
| policy-decision | **FAIL** | **FP-18** |
| science | pass (Chromium) | |

"Pass (Chromium)" is not a sign-off of that page on its own: the seven pages are signed together, after FP-18 and
with the open engine runs written down (see "Sixth-round sign-off").

### Earlier findings re-tested

| # | Result | Evidence |
|---|---|---|
| FP-17 | **Closed** | Every stored head preloads exactly `SHELL_ASSETS.preloadFonts` (Literata, Fira Sans 600, Fira Sans 500), `as="font"`, `type="font/woff2"`, `crossorigin`, before the stylesheet; renderer 1.3.1 in HTML, Markdown and meta.json. In the browser each preloaded file is fetched once and used by a loaded face (no second download, no unused preload) on the stored pages, the fixture route and the SSR pages. CLS as stored, every screen: at most 0.0113 (768); at 600 0.0096 (was 0.297 to 0.304). Fixture route at most 0.0224 (news-story, 600), as in the earlier rounds. The masthead is one row of 67.9px at 600 and 620 once the fonts are in. SSR home, hub, Latest, Search and two static pages: under 0.1 on every screen. Shell.astro, StaticPage.astro and the fixture layout read the list and name no font file of their own (unit test), so a fourth face reaches every page or none |
| FP-15 | **Closed** | The Clerk seed's top level is tech, business, finance, economy, science, in that order, with the masthead's names (site unit test reads `rules.rs`; Rust `the_top_level_is_the_five_launch_sections_in_masthead_order`). Every stored masthead links the five, one marked current. The seed now updates `sort_order` of nodes already there; that path runs against Postgres only and was not run here (no database) |
| FP-16 | **Closed** | Under forced colours (light and dark) only the current section is underlined, and Search never, on all seven stored pages and on SSR home, hub, Latest, Search and both static pages (home: no section is current, none underlined). Seen by eye in both forced-colour schemes. See O-16 for hover |
| Decision change | **Holds** | Stored policy-decision reads "Raised by 0.25 points"; the reference sits once, on the cited size, not on the `dd`; the component's edge-case fixtures: a rise cites its size once, "Unchanged" carries the reference on the line, no change no line. Rust (tester): the BoC key in both forms (`boc`, `cb-boc`); a rate effective on the decision day itself; another bank's key, another page type and malformed keys derive no `Replaced`; a hold a week later derives nothing and no move line; Fed (daily range) cut reads −0.25 and a hold reads 0.00, never the last move; Bank of England rise effective on the day reads 0.25, a hold six weeks later reads nothing. Builder's own tests also pass (window edges, monthly series keeps `Sequential`) |

### New findings

| # | Area / screen | Problem | Expected (spec) · where · failing test |
|---|---|---|---|
| FP-18 | Different screens, content / policy-decision, 320 and 360 wide, light and dark (Chromium), stored and fixture route; also 600 wide at 200% text | **Major.** The step chart ("The target is above the rate it replaced") pins its first label, "2023" (8 June 2023, a part year), to the plot's start and centres "2024" on its tick 16.7% along. On a phone the two overlap by 10.7px at 320 and 4.0px at 360, so the axis reads "2022024"; at 200% text the overlap is 22px at 600. The other six pages have no overlapping axis label at any width or at 200% text | Skill, "Different screens": no label collisions at any size; charts.md asks for fewer labels, never colliding ones. Cause, by reading: the server's label plan (`xLabelPlan` / `tightLabels`, `site/src/components/ChartFigure/scale.ts`) keeps every year label when the plot is wider than its 20em "tight" threshold and does not drop a label that runs into the pinned first one. Fix in the shared plan (drop or shorten the neighbour of a pinned end label that does not fit), then re-render (renderer version). Tests: `site/tests/e2e/fixture-pages.sixth.tester.spec.ts` "FP-18 no two x-axis labels of a chart overlap" (`test.fail` at 320 and 360 on policy-decision, 4) and "FP-18 at 200% text …" (`test.fail` at 600, 2) |

### Observations (not blocking)

- **O-14, a preload the static pages never use.** About and Methodology set no text in Fira Sans 600, so its preload is
  a download (one file, fetched once) they do not use. StaticPage preloaded it before 6edd5bf too; with one shared
  list it is the price of keeping every page the same. Recorded per run, not failed.
- **O-15, a decision whose rate arrives late shows no change.** The Fixer reads `Replaced` only when the story's rate
  point is dated the decision day or the next. A Fed story whose point of the daily range is dated two days after the
  decision derives nothing (tested), so the block states the rate without a change rather than a wrong one, the
  safe side. The ECB has no `RATE_SERIES` line, so the golden ECB brief lost its change line in 6edd5bf; the ECB's
  new rates take effect days after the meeting, so a day-or-next window would not fit it anyway. Worth a line in the
  Taster/Fixer docs when an ECB decision page is wanted. *Since #202:* the ECB reads its deposit facility rate on
  the first Wednesday after the decision (ADR 0018, "the bank's effective days"), and the golden ECB brief has its
  change line again.
- **O-16.** Under forced colours a hovered section link draws the same LinkText underline as the current one (the
  hover rule outranks the Canvas rule). Only while the pointer is on it; the current section stays marked.
- O-10 (`ssr-rest` "report an error" never scrolls on landscape) is still there, unchanged, as are O-2, O-5, O-6,
  O-9, O-11 and O-12.

### All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | stored heads (preload list, order, attributes, stamp); masthead sections; decision block | |
| Data | ☑ pass | Rust decision tests (11, tester) and briefs (builder); stored decision down to the derived point (reader spec) | Every number still traces to data.json |
| Content edge cases | ☐ pass ☑ fail | FP-18 tests on every screen and at 200% text | FP-18 |
| Formatting | ☑ pass | unit (re-run); Fed and BoE changes as signed point figures (−0.25, 0.00, 0.25) | |
| Server rendering | ☑ pass | SSR in Bun 187; islands hydrate on the stored pages (re-run) | |
| Design-system compliance | ☑ pass | chrome colours and fonts (re-run); screenshots | |
| Accessibility | ☑ pass | axe on every screen (re-run); FP-16 on stored, SSR and static pages | Screen readers: none by hand (none here) |
| Interaction | ☑ pass | tooltips, table toggle, skip link (re-run) | |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | `chromium-forced-colors-*`, print, system and `data-theme` (re-run) | O-16 |
| Motion | ☑ pass | `chromium-motion` and reduced motion (re-run) | |
| Zoom (200% zoom, 200% text) | ☐ pass ☑ fail | earlier reflow tests (re-run, pass); FP-18 at 200% text | FP-18 at 600 with 200% text |
| Failures (images, video, data) | ☑ pass | earlier spec (re-run) | |
| Performance (JS budget, CLS, render time) | ☑ pass | CLS on every screen, stored, fixture route and SSR; JS gzip (re-run) | FP-17 closed; O-14 |
| Cross-browser (Chromium, Firefox, WebKit) | ☐ pass ☐ fail ☑ not run | Chromium full matrix only | Firefox and WebKit are not installed here and installing them was out of bounds. Open |

### Different screens

Fixture specs, the sixth-round spec, SSR and static specs, Masthead tests: Chromium, 20 width projects, 2 landscape,
print, motion, 2 forced colours.

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☐ | ☐ | FP-18 on policy-decision; the other six pass |
| 360 | ☐ | ☐ | FP-18 on policy-decision; the other six pass |
| 390 | ☑ | ☑ | |
| 430 | ☑ | ☑ | |
| 600 | ☑ | ☑ | FP-17 closed (0.0096). FP-18 at 200% text only |
| 768 | ☑ | ☑ | |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | Project matrix; FP-18 the same at 1× and 3× |
| In context (article, home fixtures) | ☑ | ☑ | Stored page with chrome, fixture route, and the SSR and static pages that share the preload list. Home cards: the fixture data set still holds none of the seven |

Screenshots looked at by eye: the masthead and article head of earnings and science at all ten widths in both
themes (contact sheets), the decision block and step chart at 320, 768 and 1440 in both themes (where FP-18 was
seen), the masthead under forced colours on a stored page, the hub, home and About in both schemes (and with a
non-current link hovered), the stored policy-decision printed, and SSR home, hub and About at 320, 600 and 1440 in both
themes. Review shots only, not committed. No baselines written: they are made only in the Playwright Linux image and
the Docker daemon is not reachable here; this machine's Chromium (build 1243) is not the lockfile's either.

### Sixth round runs

Built once with `CLOUDFLARE_ENV=local NEWS_FIXTURES=1 NEWS_PREVIEW=1`, served by `wrangler dev` on 4661 (the three
fixture-set servers on 4662 to 4664), Playwright 1.65.1, three workers, the pre-installed Chromium (build 1243 via a
local config, not committed), one heavy run at a time. Stale `wrangler dev` servers of the interrupted run were
stopped first.

- **Chromium full matrix**, `fixture-pages.tester.spec.ts` + `fixture-pages.reader.tester.spec.ts` +
  `fixture-pages.sixth.tester.spec.ts`: 5,669 runs, 4,893 as expected, 776 skipped (once-only, project-specific,
  200% zoom below 640px), 0 unexpected, 26.8 min. No known-defect test was left in the earlier specs.
- **FP-18 tests** (added after that run), `chromium-*`: 308 runs, all as expected, 6 of them the known defect
  failing as written.
- **SSR shell and static pages, no regression**: `shell.spec.ts`, `static-pages.spec.ts`,
  `ssr-templates.tester.spec.ts`, `ssr-rest.spec.ts` on `chromium-*`: 2,062 runs, 1,738 passed, 320 skipped,
  4 failed (O-10, landscape only), the same as the fifth round.
- **Masthead, Footer and skip link**: the chrome tests of `chrome-text-media*.spec.ts`, `chromium-*`: 691 runs,
  575 passed, 116 skipped.
- **Vitest** `bun run test`: site 66 files, 2,684 passed (no expected fail left); workers 667 passed; SSR in Bun 187
  passed; pipeline 1. `vitest --project integration`: 684 passed. `bun run typecheck`: 0 errors. `bun run lint`:
  no errors.
- **Rust** `cargo test -p news-fixer -p news-clerk -p news-ledger -p news-taster`: all passed, including the
  tester's 11 decision tests; `cargo clippy -p news-fixer --tests -D warnings` clean. The Clerk seed against Postgres
  (`bun run test:integration`'s CLI part) not run: no database here.
- **Firefox, WebKit**: not run (not installed here). **Docker baselines** (`bun run test:visual`): not run (no
  daemon). **Screen readers**: none.

### Tests added in this round

- `site/tests/e2e/fixture-pages.sixth.tester.spec.ts`: per stored page, fixture route and SSR or static page on
  every screen, the head preloads the shared list and each preloaded face is fetched once and used, CLS under 0.1;
  FP-16 under forced colours on the SSR and static pages and for Search; FP-18 (axis labels, at 100% and 200% text).
- `site/tests/unit/fixture-pages.sixth.tester.test.ts`: the preload list against fonts.css and every stored head;
  the three page frames read the list; the seed's top level against the masthead, slug, name and order; the
  decision's reference once, in the stored page and the component fixtures.
- `cli/crates/news-fixer/tests/decision_tester.rs`: which decisions read `Replaced` (BoC key forms, same-day
  effect, other banks, other page types, malformed keys, holds; Fed daily cut, hold and late point; BoE rise and
  hold).

Known defects are `test.fail` with the finding id in the name; fixing one turns its test red, and the fixer makes it
a plain test.

### Sixth-round sign-off

☐ Not signed. FP-18 (major) is open. To finish: fix the shared x-label plan so a label never runs into a pinned end
label, re-render, and re-run the FP-18 tests and both fixture specs' policy-decision rows on `chromium-*`; then a
Chromium sign-off can be given with these open, to pass on the laptop before #17's approval: both fixture specs and
the sixth-round spec on `firefox-*` and `webkit-*`, `bun run test:visual` for the baselines, and the Clerk seed's
`sort_order` update against Postgres.
Opus 5.5 component tester (sixth round), 5 December 2026

## Fifth round (re-test after the fix commit 0c45375)

Tester: an Opus 5.5 component tester that built none of the pages, the renderer, the components or the fixes, and
wrote none of the earlier rounds' tests · Date: 5 December 2026 · Commit tested: `0c45375` on `work/issue-17`
(renderer 1.3.0, the seven bundles re-rendered).

Scope: FP-11 to FP-14 as fixed; the new site chrome in the stored page (skip link, masthead, footer, favicon, font
preloads) against design/components.md ("Masthead", "Skip link", "Footer"), layout.md ("Article page", "Print") and
accessibility.md, on every screen, light and dark, print, forced colours and motion; the stored chrome against the SSR
shell's (views/Shell.astro); no regression in the SSR shell or in DataTable after its CSS change.

### Verdict

**Not signed.** FP-11, FP-13 and FP-14 are closed. FP-12 is closed at nine of the ten widths and at landscape, but the
new chrome brings back a font-swap shift of 0.297 to 0.304 at 600 on all seven pages (**FP-17, major**). Two new minors:
FP-15 (two masthead sections answer 404 on the production taxonomy) and FP-16 (under forced colours every section link
is underlined, so the current one no longer shows). Firefox and WebKit still have not run.

### Per page

| Page | Verdict | Open findings |
|---|---|---|
| earnings | **FAIL** | FP-17; FP-15, FP-16 (minor); O-6 |
| explainer | **FAIL** | FP-17; FP-15, FP-16; O-2, O-5 |
| macro-release | **FAIL** | FP-17; FP-15, FP-16 |
| major-report | **FAIL** | FP-17; FP-15, FP-16; O-5 |
| news-story | **FAIL** | FP-17; FP-15, FP-16 |
| policy-decision | **FAIL** | FP-17; FP-15, FP-16 |
| science | **FAIL** | FP-17; FP-15, FP-16 |

All three new findings are shared by all seven pages (renderer head and Masthead), so one fix each clears every page.

### Earlier findings re-tested

| # | Result | Evidence |
|---|---|---|
| FP-11 | **Closed** | The stored page now reads: skip link, `header.masthead` with the "Sections" nav, `main#main`, `footer.site-footer`, favicon. New tests on every screen and both themes: one banner, main and contentinfo landmark, both navs named, one `h1`; the skip link is off screen until focused, first in tab order, top left in paper on ink with the focus ring, and following it moves the next Tab into the article; the five sections, the page's own one marked `aria-current` with the 2px crimson underline (Finance for earnings, Economy for five pages, Science for science) and the others without; wordmark crimson, Search secondary ink, hairline under the masthead, 16/14px padding; one row from 600, links on their own row under the wordmark below 600, no link overlapping another; footer on wash with a hairline, six links, three notes; 72px before the footer; masthead and footer inside the viewport, unclipped, no text under 12px, design fonts, 24px targets. Focus order (skip link, News, five sections, Search; footer links last) with a 2px focus ring in `color.focus`. Print keeps the wordmark and drops navigation, search, skip link and footer links (layout.md "Print"). Nothing animates on load; transitions ≤ 200 ms, none under reduced motion. 200% text and 200% zoom keep the chrome's words with no sideways scroll. Every chrome link answers 200 on the local site. The stored chrome sits exactly where the SSR shell's does (each box to half a pixel) on all 22 screens. |
| FP-12 | **Closed except 600** | The head carries the two preloads (`/fonts/literata-latin-opsz-normal.woff2`, `/fonts/fira-sans-latin-600-normal.woff2`, `crossorigin`) before the stylesheet; the explainer at 768 measures 0.001 (was 0.596). CLS since navigation, as stored, now asserted on every screen: at most 0.0115 (macro-release, 768) away from 600. At 600 see FP-17. |
| FP-13 | **Closed** | Only figure cells stay on one line. Every figure of the tables of up to three columns is in view with nothing to scroll on all 22 screens (was 44 failing); new test: every column head shows in full, as stored, on every screen. Looked at by eye at 320, 390 and 1440: heads wrap, figures whole ("337.511"). |
| FP-14 | **Closed** | The decision reads "Raised by 0.25 points". New test on the stored page: exact words; the size cites `dv_qldflzkozmyxpnfv`, a derived point with formula `pp_change`, unit "Percentage points", value 0.25 = 2.50 − 2.25, both inputs from the same Valet series and both shown in the block (the decided rate and "Previous rate"). Rust: the Ledger's `replaced_compares_a_decision_with_the_rate_before_it` and the Fixer's re-render tests pass (out-of-order dates, a month-long period and another series are refused). The unit follows components.md ("in the unit the data states it in", never converted) and content-style.md ("points"). |

### New findings

| # | Area / screen | Problem | Expected (spec) · where · failing test |
|---|---|---|---|
| FP-17 | Performance / all seven, 600 wide, light and dark (Chromium) | **Major.** CLS since navigation 0.297 to 0.304 as stored. The masthead's links are Fira Sans 500, which nothing preloads; the wordmark's Literata is preloaded and arrives first, so for a moment the wordmark is in its web font and the links in the fallback, the row is too wide at 600, the links wrap to a second row (masthead 95px), and when Fira Sans 500 arrives the row closes up (68px) and the whole article moves up 27px. 620 and wider: 0.001. The SSR shell's pages measure 0 here | Skill and site/TESTING.md: CLS 0 (FP-12's contract, now asserted on every screen). Measured: adding a third preload, `/fonts/fira-sans-latin-500-normal.woff2`, brings 600 to 0.001 (three runs). Fix in `SHELL_ASSETS.preloadFonts` (and the shell's head, for parity) or give the masthead's one-row layout room at 600; then re-render (renderer version). Test: `fixture-pages.reader.tester.spec.ts` "FP-12 shifts less than 0.1 while its fonts load, at this screen size" (`test.fail` at 600, 14) |
| FP-15 | Content, navigation / every stored page, every screen; production only | **Minor; must close before the first page is published.** The renderer fixes the masthead to the five PRD sections (ADR 0010, "Article chrome"), but production's taxonomy is the Clerk seed (`cli/crates/news-clerk/src/rules.rs`, `TAXONOMY`, synced by Press), whose top level is economy, finance and science only. On the live site `/tech` and `/business` answer 404 from every stored article, and the stored masthead (five sections) differs from every SSR page's (three, read from the taxonomy). Locally the fixture taxonomy has all five, so nothing fails in the browser | PRD: "Tech, Business, Finance, Economy and Science at launch"; layout.md draws the five. Severity: no page is published yet, the five are the agreed launch set and the fix is data (seed `tech` and `business`) or a shared list; it does not affect what the seven pages show, so it does not block this sign-off, but a published article with two dead primary links would. Test: `site/tests/unit/article-chrome.tester.test.ts` "FP-15 every section the stored masthead links is a top-level node of the taxonomy seed" (`it.fails`) |
| FP-16 | Accessibility, themes / all seven and the SSR shell, forced colours (light and dark) | **Minor.** Under forced colours every section link and Search carries the same 2px LinkText underline: the others' transparent underline is forced too, so the current section no longer shows (`aria-current` is still announced). Seen by eye in both forced-colour screenshots | components.md "Masthead": the current section is the underlined one; Masthead.css already maps the current underline to LinkText under forced colours, so the intent is clear. Fix in `Masthead.css` (for example `border-bottom-color: Canvas` on the other links under `forced-colors: active`). Present on the SSR pages before this commit; this commit puts it on every stored article. Test: "FP-16 forced colours: only the current section is underlined" (`test.fail`, 14) |

### Observations (not blocking)

- **O-9, font swap on slow networks.** With the network throttled (150 ms latency, 1.6 Mbit/s) the stored pages
  shift 0.27 to 0.63 when the web fonts swap in, at every width, and a third preload does not help; the fixture route
  shifts too (0.28 at 600, 0.15 at 768). Preloads only help when the fonts arrive before first paint; this is the open
  font-metrics decision (size-adjusted fallback faces) the fourth round recorded, now with numbers.
- **O-10, a test that never scrolls.** `ssr-rest.spec.ts` "report an error" (two tests) times out on
  `chromium-*-landscape`: the form sits 620px down a 390px-tall screen and islands hydrate within 200px of the
  viewport, so the test waits for a hydration that needs a scroll. Scrolled into view, the form hydrates (checked).
  The page, the island and the spec are untouched by 0c45375; a test fix for the SSR owner, not a product defect.
- **O-11.** On phones, month labels in the first column of the explainer's and macro-release's tables break across two
  lines ("August / 2024") now that the figures fit beside them. Reads fine; keeping a label on one line would be tidier.
- **O-12.** The masthead's section links are 24px tall on phones: the WCAG minimum, below accessibility.md's 44px aim
  for navigation on phone. The SSR shell is the same.
- axe-core reports a 1.1:1 contrast on the focused skip link under emulated forced colours. It reads the authored
  paper-on-ink pair; the browser paints LinkText on Canvas with a CanvasText border (computed and seen). The test checks
  the painted colours instead (≥ 4.5:1, passes) and runs axe before the focus, as the other forced-colour tests do.
- Earlier: the policy-decision "Context" fact still sets a 12-word sentence in the figure style (fourth round). O-2, O-5
  and O-6 stand as accepted.

### All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | reader spec: head, chrome structure and order, current section per page; renderer unit tests (chrome order, sections, preloads, favicon, chrome kept out of the article and Markdown) | FP-11, FP-14 closed |
| Data | ☑ pass | FP-14 stored-page test (derived point from the two shown rates); unit 2,653; Rust Ledger and Fixer tests | Every number still traces to data.json |
| Content edge cases | ☑ pass | FP-13 figures-in-view and heads-in-full on every screen | O-11 |
| Formatting | ☑ pass | unit (re-run) | "0.25 points" as content-style.md has it |
| Server rendering | ☑ pass | islands hydrate through `/shell/islands.js` on every screen with no console error; news-story and science load no script; SSR in Bun 187 passed | |
| Design-system compliance | ☑ pass | chrome colours from tokens in both themes (wordmark and current underline crimson, links ink, Search ink-2, hairlines rule, footer wash); two typefaces; 12px floor; 24px targets; screenshots | Crimson only on the wordmark, fly titles, chart rule and current section |
| Accessibility | ☐ pass ☑ fail | axe (WCAG 2.2 AA, both themes) on the stored page on every screen; landmarks; skip link; focus order and ring; forced-colour axe | FP-16 (minor). Screen readers: none by hand (none here) |
| Interaction | ☑ pass | tooltips by hover and tap, data-table toggle by pointer (re-run); skip link by keyboard | |
| Themes (light, dark ×2, forced colours, print) | ☐ pass ☑ fail | system theme and `data-theme`; `chromium-forced-colors-*`; print | FP-16 |
| Motion | ☑ pass | stored page under reduced motion and `chromium-motion` | |
| Zoom (200% zoom, 200% text) | ☑ pass | stored page with its chrome at 200% text and 200% zoom, every screen | |
| Failures (images, video, data) | ☑ pass | earlier spec re-run (photograph blocked, fonts blocked) | |
| Performance (JS budget, CLS, render time) | ☐ pass ☑ fail | JS gzip per page; CLS asserted on every screen | JS at most 72.6 KB gzip (budget 80), none on news-story and science. FP-17 at 600; O-9 |
| Cross-browser (Chromium, Firefox, WebKit) | ☐ pass ☐ fail ☑ not run | Chromium full matrix only | Firefox and WebKit are not installed here and the brief forbade installing them. Open: the full `firefox-*` and `webkit-*` matrix of both specs, on the laptop |

### Different screens

Both specs, Chromium, every project: 20 width projects, 2 landscape, print, motion, 2 forced colours.

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | Links on a row under the wordmark, wrapping to two lines |
| 360 | ☑ | ☑ | |
| 390 | ☑ | ☑ | |
| 430 | ☑ | ☑ | |
| 600 | ☐ | ☐ | FP-17: CLS 0.30 as the fonts arrive; at rest the masthead is one row and correct |
| 768 | ☑ | ☑ | |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | Project matrix |
| In context (article, home fixtures) | ☑ | ☑ | Article: the stored page with its chrome, and against the SSR shell. Home: the fixture data set still holds none of the seven pages, so their home cards are not tested |

Screenshots: 154 review screenshots of the stored pages (seven pages, ten widths and landscape, light and dark,
Chromium, full page) plus print and forced colours, looked at by eye as contact sheets of the masthead and footer at
every width and crops of the tables and the decision block; they confirmed FP-13 and FP-14 fixed and found FP-16 and
O-11. (Full-page screenshots drop Chromium's forced-colour painting, so the forced-colour ones were retaken one screen
at a time.) No baselines written: they are made only in the Playwright Linux image, the Docker daemon is not reachable
here, and this machine's Chromium (build 1243) is not the lockfile's (1255).

### Fifth round runs

Built once with `CLOUDFLARE_ENV=local NEWS_FIXTURES=1 NEWS_PREVIEW=1`, served by `wrangler dev` on 4591 (the three
fixture-set servers on 4592 to 4594), Playwright 1.65.1, three workers, the pre-installed Chromium (build 1243 via
`launchOptions.executablePath`, a local config not committed), one heavy run at a time.

- **Chromium full matrix**, `fixture-pages.reader.tester.spec.ts` + `fixture-pages.tester.spec.ts`: 5,203 runs, 4,426
  as expected (28 of them the known-defect tests failing as written: FP-16 14, FP-17 14), 776 skipped (once-only,
  project-specific, 200% zoom below 640px), 1 unexpected, 26.6 min. The one was the new SSR comparison test leaving the
  stored page before its favicon request finished; it now reads the SSR page in a second tab, and its 154 runs pass.
- **SSR shell, no regression**: `shell.spec.ts`, `ssr-templates.tester.spec.ts`, `ssr-rest.spec.ts`,
  `static-pages.spec.ts` on `chromium-*`: 2,062 runs, 1,738 passed, 320 skipped, 4 failed (O-10, landscape only,
  untouched by 0c45375).
- **DataTable and chrome components**: the table tests of `data-charts*.spec.ts` (610: 570 passed, 40 skipped) and the
  Masthead, Footer and SkipLink tests of `chrome-text-media*.spec.ts` (625: 509 passed, 116 skipped), `chromium-*`.
- **Vitest** `bun run test`: site 65 files, 2,653 passed and 1 expected fail (FP-15); workers 667 passed; SSR in Bun
  187 passed. `vitest --project integration`: 684 passed. `bun run typecheck`: 0 errors.
- **Rust** `cargo test -p news-ledger -p news-fixer`: all passed, including the `replaced` guard and the fixture
  re-render tests.
- **Firefox, WebKit**: not run (not installed here). **Screen readers**: none.

### Tests added in this round

- `site/tests/e2e/fixture-pages.reader.tester.spec.ts`, "fifth round": per page on every screen, the chrome as the
  spec draws it; focus order and ring; the stored chrome against the SSR shell; reflow at 200% text and zoom; CLS
  under 0.1 (FP-12/FP-17); column heads in full (FP-13); motion under reduced motion and `@motion`; forced colours
  (chrome visible, painted skip-link contrast, axe) and FP-16; print. Once: every chrome link answers on the site;
  FP-14 on the stored page down to the derived point.
- `site/tests/unit/article-chrome.tester.test.ts`: the stored masthead's sections against the Clerk taxonomy seed
  (FP-15, `it.fails`).

Known defects are `test.fail` / `it.fails` with the finding id in the name; fixing one turns its test red, and the fixer
makes it a plain test.

### Fifth-round sign-off

☐ Not signed. FP-17 (major) is open, with FP-15 and FP-16 (minor), and Firefox and WebKit have not run. To finish:
preload Fira Sans 500 (or give the masthead room at 600) and re-render (FP-17); fix the forced-colour underline in
Masthead.css (FP-16); seed `tech` and `business` or share one section list before the first publish (FP-15). Then
re-run `fixture-pages.reader.tester.spec.ts` on `chromium-*`, both specs on `firefox-*` and `webkit-*`, and
`bun run test:visual` for the baselines.
Opus 5.5 component tester (fifth round), 5 December 2026

## Fourth round (all areas, every screen, the page as readers get it)

Tester: an Opus 5.5 component tester that built none of the pages, the renderer, the components or the earlier fixes,
and wrote none of the earlier rounds' tests · Date: 5 December 2026 · Commit tested: `c5309ce` (`main`; renderer
1.2.3, bundles unchanged since #131) on `work/issue-17`.

What this round adds. The earlier rounds tested each article inside the fixture layout (`/fixtures/pages/<page>/`).
Readers get something else: the bundle's own `index.html`, stored in R2 and served at `/<yyyy>/<mm>/<slug>/` with
nothing added (ADR 0010), linking `/shell/site.css` and `/shell/islands.js`. The new spec serves each committed
`index.html` byte for byte at an article URL of the local site, with its bundle files beside it, and runs the reading,
axe, budget, print and link checks on that document. It also covers the pointer paths the earlier rounds left to the
keyboard (chart tooltips on hover and on tap, a tap outside closing them, the data-table toggle by click or tap) and
measures every data table's figures against the box that shows them, which the shared "inside the viewport" check skips.

### Per page

| Page | Verdict | Open findings |
|---|---|---|
| earnings | **FAIL** | FP-11, FP-12 (CLS 0.277 as stored); O-6 |
| explainer | **FAIL** | FP-11, FP-12 (0.596), **FP-13**; O-2, O-5 |
| macro-release | **FAIL** | FP-11, FP-12 (0.179), **FP-13** |
| major-report | **FAIL** | FP-11, FP-12 (0.114); O-5 |
| news-story | **FAIL** | FP-11, FP-12 (0.274) |
| policy-decision | **FAIL** | FP-11, FP-12 (0.065), FP-14 (minor) |
| science | **FAIL** | FP-11, FP-12 (0.050) |

FP-11 and FP-12 are one fault each in the renderer's document head and shell, shared by all seven; fixing them once
clears every page. CLS figures are the worst Chromium screen, as stored.

### New findings

| # | Area / screen | Problem | Expected (spec) · where · failing test |
|---|---|---|---|
| FP-11 | Rendering, accessibility, in context / all seven, every screen and engine (structure) | **Major.** The stored article page (the bundle's `index.html`, what R2 serves) is the article alone: no skip link, no masthead with section links and search, no footer, no favicon. A reader who lands on an article has no way to the home page, a section or search except the topic link | design/layout.md "Article page" draws the masthead above and the footer below the article; components.md "Skip link" makes "Skip to content" the first focusable element; accessibility.md lists `header`, `nav`, `main`, `footer` landmarks. Cause: `site/src/renderer/render.tsx` writes `<body><main>` with the article only, and nothing on the serving path adds the shell (ADR 0010: R2 serves the file as is). Needs a decision on who adds it (the renderer from the site's Masthead and Footer, or the Worker on the way out); the fixture layout hides the gap the same way. Test: `fixture-pages.reader.tester.spec.ts` "FP-11 the stored article page carries the site chrome" (`test.fail`, 7) |
| FP-12 | Performance / all seven, 600 to 1920 wide (phones measured 0 in Chromium emulation) | **Major.** The stored head preloads no font. The fixture layout preloads Literata and Fira Sans 600 (`FixtureLayout.astro`), which is why the earlier rounds measured at most 0.022. As stored, CLS since navigation reaches 0.596 (explainer, 768), 0.429 (explainer, 980), 0.328 (explainer, 1120), 0.277 (earnings, 600), 0.274 (news-story, 600), 0.200 (earnings, 768), 0.179 (macro-release, 600). Putting the fixture layout's two preload links into the stored head brings every one of those to 0.001 to 0.022 (measured three times each, same machine) | Skill and site/TESTING.md: CLS 0 (no shift once the fonts are in; the swap itself was left as an open font-metrics decision, but the preload, already used by every site page, removes it here). Fix: the renderer writes the same `<link rel="preload" as="font" crossorigin>` pair (fixed `/fonts/` names, like the shell assets) into every bundle head, and re-renders the bundles (version bump, so islands still hydrate). Tests: "FP-12 the stored head preloads the web fonts the fixture layout preloads" (`test.fail`, 7) and "FP-12 the stored page shifts less than 0.1 while its fonts load (explainer, 768)" (`test.fail`) |
| FP-13 | Content edge cases, data / explainer and macro-release, every screen | **Major.** A figure column's head carries `white-space: nowrap` with the series name and period ("All items in U.S. city average, all urban consumers, not seasonally adjusted, January 2024 to October 2026"), so a two-column table is 743px wide and a three-column one 1,234px, wider than the 720px column on every screen. On phones (320 to 430) none of the figures is in view (explainer 0 of 33, macro-release 0 of 68: a column of month names beside empty space); at 768 and wider the explainer's figures sit under the scroller's edge, so "337.511" reads "337.5" and the head reads "…to October 20"; macro-release shows 34 of 68. The first column is sticky, so the table does scroll, but nothing says the figures are off to the right. The chart's own "Show the data table" on both pages has the same head. Earlier rounds missed it because the shared check skips anything inside a scrolling box | charts.md "Tables as charts": wide tables scroll inside their container; a two- or three-column table is not wide. Cause: `site/src/components/DataTable/DataTable.css:40-43` (`.data-table .is-number { white-space: nowrap }`, which the head cells carry too). Expected: the heads wrap (only the figures stay on one line), so a table of up to three columns fits its column. Test: "&lt;page&gt;: every figure of a data table of up to three columns is in view without scrolling the table" (`test.fail` on explainer and macro-release, 44 screens; passes on the other five, 110) |
| FP-14 | Rendering, content / policy-decision, every screen | **Minor.** The decision block shows "2.50%" and "Previous rate 2.25%" but no change in words; the headline says "raised". `page.oui` passes `change: null`, and data.json has no derived change (`derived` is empty) for the brief to offer | components.md "Decision": the rate as a figure "with … the change in words: 'Unchanged', 'Cut by 25 basis points'", in the unit the data states it in ("Raised by 0.25 points"). Fix in the brief (`news-fixer`: offer the decision's `pp_change`) and the Copy, then re-render. Test: "FP-14 policy-decision: the decision states its change in words" (`test.fail`) |

Observations: the policy-decision "Context" fact sets a 12-word sentence ("Target for the overnight rate: first rise since 13
July 2023") in the figure style, four lines tall beside one-line figures at 1440 (minor, reads heavy). Earlier
observations: O-7 and O-8 are closed (`render.tsx:455` now uses a function replacer; components.md "Byline and meta"
matches layout.md and content-style.md). O-4 has a decision (ADR 0010: the Worker answers a bare article path with a
301; R2's side is #21). O-2, O-5 and O-6 stand as accepted.

### All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☐ pass ☑ fail | reader spec: head (language, title = headline, description = standfirst, renderer stamp, viewport, shell assets only), the fixture route shows the stored article unchanged (same text, measure and position) | FP-11; FP-14 |
| Data | ☑ pass | unit `fixture-pages.tester.test.ts` and `scale-keyfigure.tester.test.ts` (395, re-run); Rust `fixture_pages` and `briefs` (11, Plate re-rendering byte for byte); tooltip values are the chart's own props | Every number still traces to data.json and the recorded source |
| Content edge cases | ☐ pass ☑ fail | FP-13 test on every screen | FP-13: long series names in table heads |
| Formatting | ☑ pass | unit (re-run) | FP-13 makes figures *look* rounded ("337.5"); the markup holds the full figure |
| Server rendering | ☑ pass | stored document: islands hydrate through `/shell/islands.js` with no console error on 22 screens; news-story and science load no script | |
| Design-system compliance | ☑ pass | two typefaces, 12px floor, 24px targets on the stored document; review screenshots | One highlight per chart, crimson never a fall |
| Accessibility | ☐ pass ☑ fail | axe (WCAG 2.2 AA, both themes) on the stored document on every screen: zero violations | FP-11 (skip link, landmarks). Screen readers: none by hand (none here) |
| Interaction | ☑ pass | chart tooltips by mouse hover (980 and wider) and tap (touch screens), different marks at different places, on screen, closed by leaving or a tap outside; data-table toggle by click or tap, 24px target | 6 charts × 22 screens |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | system theme and `data-theme` on the stored document; `chromium-forced-colors-*`; stored document printed | |
| Motion | ☑ pass | earlier spec re-run (`chromium-motion` and reduced motion on every screen) | |
| Zoom (200% zoom, 200% text) | ☑ pass | earlier spec re-run on every Chromium screen | The stored article renders the same as the fixture route (tested), so the zoom results carry over |
| Failures (images, video, data) | ☑ pass | earlier spec re-run (photograph blocked, fonts blocked) | The stored science page names its photograph at nasa.gov until Press rehosts it (recorded per run) |
| Performance (JS budget, CLS, render time) | ☐ pass ☑ fail | stored document: JS gzip measured per page; CLS since navigation recorded on every screen | JS: 71.5 to 72.6 KB gzip on chart pages (budget 80), none on news-story and science. FP-12 |
| Cross-browser (Chromium, Firefox, WebKit) | ☐ pass ☐ fail ☑ not run | Chromium full matrix only | Firefox and WebKit are not installed in this environment and the brief forbade installing them. Open: the full `firefox-*` and `webkit-*` matrix of both specs, on the laptop |

### Different screens

Both specs (and the macro-release cases of `scale-keyfigure.tester.spec.ts`), Chromium, every project: 20 width
projects, 2 landscape, print, motion, 2 forced colours.

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | FP-13: no table figure in view |
| 360 | ☑ | ☑ | FP-13 |
| 390 | ☑ | ☑ | FP-13 |
| 430 | ☑ | ☑ | FP-13 |
| 600 | ☑ | ☑ | FP-12 worst for earnings and news-story |
| 768 | ☑ | ☑ | FP-12 worst (explainer 0.596) |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | FP-13: explainer figures cut to "337.5" |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | Tooltips on tap, closed by a tap outside |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | Project matrix; review screenshots at each scale showed crisp rules and lines |
| In context (article, home fixtures) | ☐ | ☐ | Article: the stored document is now tested (FP-11, FP-12). Home: the fixture data set (`site/fixtures/data/*`) holds none of the seven pages, so their home cards are not tested |

Screenshots: 154 review screenshots (seven pages, ten widths and landscape, light and dark, Chromium, full page),
looked at by eye; they found FP-13 and FP-14. No baselines written: baselines are made only in the Playwright Linux
image (site/TESTING.md), the Docker daemon is not reachable here, and this machine's Chromium (build 1243) is not the
lockfile's (1255), so pixels from here would not match CI.

### Fourth round runs

Built once with `CLOUDFLARE_ENV=local NEWS_FIXTURES=1 NEWS_PREVIEW=1`, served by `wrangler dev` on port 4391 (and the
three fixture-set servers after it), Playwright 1.65.1 with three workers driving the pre-installed Chromium (build
1243 via `launchOptions.executablePath`, a local config not committed), nothing else heavy alongside.

- **Chromium full matrix**, `fixture-pages.tester.spec.ts` + `fixture-pages.reader.tester.spec.ts` +
  `scale-keyfigure.tester.spec.ts`: 3,737 runs, 3,394 passed, 343 skipped, 0 unexpected, 24.5 min. The earlier spec:
  2,010 passed, 196 skipped (by design: social cards once, 200% zoom below 640px).
- **Reader spec again** after FP-13 and FP-14 were added, `chromium-*`: 1,833 runs, 1,365 as expected (60 of them the
  known-defect tests failing as written: FP-11 7, FP-12 8, FP-13 44, FP-14 1), 468 skipped (once-only and
  project-specific tests), 0 unexpected, 8.6 min.
- **Vitest** `bun run test`: 64 files, 2,648 passed; SSR in Bun 187 passed. `vitest --project integration` (HTML
  validity, links, tokens, budgets): 684 passed.
- **Rust** `cargo test -p news-fixer --test fixture_pages --test briefs`: 11 passed.
- **Firefox, WebKit**: not run (not installed here). **Screen readers**: none.

### Tests added in this round

- `site/tests/e2e/fixture-pages.reader.tester.spec.ts`: the stored document per page (head, reads at this size, axe in
  both themes, the fixture route unchanged, JS budget and layout shift, relative links under the article URL, print),
  FP-11, FP-12 (two), FP-13 per page, chart tooltips by hover or tap and the data-table toggle by pointer per chart,
  FP-14. Known defects are `test.fail` with the finding id in the name; fixing one turns its test red, and the fixer
  makes it a plain test.

### Fourth-round sign-off

☐ Not signed. FP-11, FP-12 and FP-13 (major) and FP-14 (minor) are open, and Firefox and WebKit have not run. To
finish: decide and fix FP-11; add the font preloads (FP-12) and re-render; let figure column heads wrap (FP-13); offer
and write the decision's change (FP-14). Then re-run `fixture-pages.reader.tester.spec.ts` on `chromium-*`, the whole of
both specs on `firefox-*` and `webkit-*`, and `bun run test:visual` for the baselines.
Opus 5.5 component tester (fourth round), 5 December 2026

## Third re-test (fix round 3 and the merge with main)

Tester: an Opus 5.5 component tester that built none of the pages, the renderer, the components or the fixes, and
wrote neither earlier round's tests · Date: 30 November 2026 · Commit tested: `f713dd2` (FP-7, FP-8, FP-10 fixed;
`main` at 43a54be merged). Scope as briefed: the seven pages, major-report and science on every Chromium screen, the
other five where the fix round touched them (their HTML changed only in the renderer stamp, 1.2.0 to 1.2.1), all seven
in Firefox and WebKit at 390 light and 1440 dark; PageMeta separately (its own SIGNOFF.md).

### Per page

| Page | Verdict | Open findings |
|---|---|---|
| earnings | PASS | O-6 (minor, accepted) |
| explainer | PASS | O-2, O-5 (minor, accepted) |
| macro-release | PASS | O-1 (minor, accepted) |
| major-report | **PASS** | O-5 (minor, accepted) |
| news-story | PASS | |
| policy-decision | PASS | |
| science | **PASS** | |

### Findings re-tested

| # | Re-tested | Result |
|---|---|---|
| FP-8 | Rust: `derived_ratios_carry_no_currency_or_scale` and the committed-file checks (`cargo test -p news-fixer --test fixture_pages --test briefs`, 11 of 11, Plate re-rendering each bundle byte for byte with Bun). Unit: every Percent / Percentage-points derived value on the seven pages has `currency: null, scale: null` (5 values); major-report has no "$5.0" anywhere in index.html, its meta description and standfirst read "rose by 5.0% from 2024", index.md "up 5.0% on 2024"; the earlier "percentage never shown as money" tests (7) pass as plain tests | **Closed.** `derived_money` (`cli/crates/news-fixer/src/page.rs:22`) keeps the inputs' currency and scale only for a difference |
| FP-7 | Unit: science's page.json is `["science"]`, its one topic is "Science" linking `/science`, in the taxonomy seed; index.md carries "Science" under "Data as of"; the round-2 seed test is a plain test. E2E: science's fixed-base links resolve and take focus on every Chromium screen and both other engines | **Closed.** Both Rust fixtures (`fixture_pages.rs`, `briefs.rs`) changed; the renderer still accepts any slug (the "refuse a category outside the taxonomy" suggestion was not taken; not needed for sign-off) |
| FP-10 | Unit: on each of the seven pages, adding a later source to sources.json that the page does not cite leaves "Data as of" (HTML and index.md) unchanged and the source unlisted (7); a page that cites nothing has no data line in HTML or Markdown, no empty line and no stray hard break; the round-2 test over all 62 component fixture pages passes as a plain test | **Closed.** `render.tsx:454` dates the article by the sources its list shows, after the body has rendered. design/layout.md, content-style.md and ADR 0013 now agree ("the sources the page cites") |
| Merge | Unit, every page: a revised render (`head.updatedOn`) puts "Updated on 3 December 2026" as the fourth line after byline, "Data as of" and topics, as plain text with `<time datetime>`, leaves the date and the four-link actions row as they were, and index.md gains `Updated on …` as its last meta line; the committed (version 1) pages have no "Updated on". The builder's renderer and Plate tests (`render.test.ts`, `tests/ssr/plate.test.ts`: a bad `updatedOn` is a 400) pass | **Kept.** Both the FP-6 head and the corrections work's "Updated on" render together |

### New observations (minor, not blocking)

| # | Where | Observation |
|---|---|---|
| O-7 | `site/src/renderer/render.tsx:455` | The PageMeta markup is put into the head with `String.replace(slot, markup)`, which expands `$&`, `` $` `` and `$'` in the replacement. Nothing that reaches PageMeta today can hold a `$` (slug topics, dates), but the fiscal note layout.md plans to add could ("US$…"). A function replacer (`() => markup`) or splitting on the slot removes the trap |
| O-8 | `design/components.md:48-53` | "Byline and meta" still lists "Data as of" as an always-present line 2 and says "Updated on" links the change note; layout.md and content-style.md now say the data line is left out when nothing is cited and "Updated on" is plain text until the change note exists. One line in components.md would match them |

### Third re-test runs

Built once with `CLOUDFLARE_ENV=local NEWS_FIXTURES=1 NEWS_PREVIEW=1`, served by `wrangler dev` (port 4329), Playwright
with two workers (one for WebKit), output on D:, nothing else heavy of mine alongside.

- **Rust** `cargo test -p news-fixer --test fixture_pages --test briefs`: 11 passed (Bun present, so Plate's
  byte-for-byte re-render ran).
- **Vitest**: `tests/unit/fixture-pages.tester.test.ts` 322 passed, 0 failing (no `it.fails` left; 18 new). Whole
  `unit`, `component` and `astro` projects: 63 files, 2,571 passed. SSR in Bun: 186 passed. `bun run typecheck`: 0
  errors. Biome on the changed test files: clean (three warnings that predate this round).
- **Chromium, every screen** (26 projects: 20 widths, 2 landscape, print, motion, 2 forced colours), every test of
  `fixture-pages.tester.spec.ts` for major-report and science, the FP-5 hydration test over all seven, the all-pages
  smoke: 624 runs, 583 passed, 41 skipped, **0 failed**. Skips by design (social cards once at light 1440; 200% zoom
  below 640px).
- **Firefox** `firefox-light-390`, `firefox-dark-1440`, the whole spec (all seven pages): 198 runs, 179 passed, 19
  skipped, 0 failed.
- **WebKit** `webkit-light-390`, `webkit-dark-1440`, the whole spec: 198 runs, 178 passed, 19 skipped, 1 failed: the
  FP-5 test (seven page loads in one test) at dark 1440 timed out at 60 s waiting for news-story's `load` while the
  laptop ran another Docker job; re-run alone with a 180 s limit, both screens passed in 3–4 s each. Load, not product.
- **Screenshots**: none taken or updated here (the orchestrator is regenerating baselines in Docker).

### Tests added in this round

- `site/tests/unit/fixture-pages.tester.test.ts`, describe "re-test 3": uncited later source (7), page citing nothing,
  "Updated on" with the fixed base (7), FP-8 across data.json, HTML, meta description and Markdown, FP-8 on every page,
  FP-7 topic and Markdown.

## Re-test after fix rounds 1 and 2

Tester: a second Opus 5.5 component tester (built none of the pages, the renderer, the components or the fixes; did
not write the first round's tests) · Date: 29 November 2026 · Commit tested: `80f1eac` (fix round 2 merged with
`main`). The full procedure on all seven pages: Chromium full matrix; Firefox and WebKit at 390 light and 1440 dark.

### Per page

| Page | Verdict | Open findings |
|---|---|---|
| earnings | PASS | O-6 (minor) |
| explainer | PASS | O-2 (minor, still open), O-5 |
| macro-release | PASS | O-1 (minor, still open) |
| major-report | **FAIL** | **FP-8 (blocker)**; O-5 (minor) |
| news-story | PASS | |
| policy-decision | PASS | |
| science | **FAIL** | FP-7 (major) |

All seven: FP-10 is correct here (each page's sources.json holds exactly the sources it lists, tested) but wrong on the
component fixture pages; O-4 (relative links on a bare article URL) needs a decision before publishing.

### The first round's findings

| # | Re-tested | Result |
|---|---|---|
| FP-1 | Unit: no ISO interval anywhere in earnings' text, "fiscal 2024" present; period labels in data.json | **Closed.** Standfirst, prose, chart subtitles, table head and popovers say "fiscal 2024" |
| FP-2 | Unit: no ISO date in policy-decision's text; every `pd_` shows its label or its short form | **Closed.** "since 30 October 2025", "In effect from 29 October 2026", Timeline and subtitle "8 June 2023 to 29 October 2026"; chart events "29 Oct 2026" |
| FP-3 | Unit: headline `$30.8trn`; popovers `$29,298,013,000,000`; sparkline "$23.7trn to $30.8trn" | **Closed**, but it exposed FP-8 (the derived change inherited the currency) |
| FP-4 | Unit: the major-report test, extended to every chart island's rows and series on all seven pages; every subtitle names at most one scale | **Closed.** "GDP, current US$, 2021 to 2025, trillions". The known edge ("US$ bn, trillions": a subtitle naming one scale and `withScale` adding another) **does not appear on any fixture page**; the test guards it. Wording: O-5 |
| FP-5 | E2E: every island hydrates with no console error on every screen and engine (the allowances are gone); unit: every bundle byte-equal to a fresh render of its inputs, stamped `news-renderer 1.2.0`; e2e: an island in an article stamped `1.1.0` stays as its server HTML, chart and table visible, no error | **Closed.** CI: the Rust job now runs `.github/actions/setup` (Bun and `bun install` at the root) and `plate()` asserts when `CI` is set, so a missing Bun fails the job instead of skipping |
| FP-6 | Unit and e2e, below | **Closed**, with FP-7, FP-10 and O-4 found in the new parts |

### The new head and actions row (FP-6)

- **Byline**: exactly "Built with Claude (AI) · Automated checks · Run by Karthik" (components.md), linking `/methodology/`
  and the author's https site, directly under the standfirst.
- **"Data as of"**: on each page the latest `retrieved_at` of the sources the page lists, which is also the latest
  "Retrieved …" date its popovers show; written "Data as of 21 November 2026." (content-style.md, full date and full
  stop) with `<time datetime>` equal to it. Earnings 21 Nov, explainer and macro-release 16 Nov, major-report and
  science 18 Nov, news-story and policy-decision 28 Nov 2026: each matches sources.json.
- **Topics**: `ul[aria-label=Topics]`, one link per page.json category to `/<slug>`, named as the taxonomy seed
  (`cli/crates/news-clerk/src/rules.rs` `TAXONOMY`) names it. Six of seven are in the seed; science's is not (FP-7).
- **Actions row**: "Report an error" `/report/`, "Read as Markdown" `index.md`, "Page data (JSON)" `data.json`, "How
  these pages are made" `/methodology/`, in the spec's order and words, after the source list. Hidden in print.
- **index.md** carries the same three meta lines under its standfirst.
- **Links resolve** (e2e, every screen): `/report/`, `/methodology/`, `index.md` (text/markdown, holds the headline)
  and `data.json` (application/json, equal to the bundle's) answer 200 from the page; the hubs the local data set has
  (`/finance/earnings`, `/economy/inflation`) answer 200. The others are not in the local fixture data set
  (`site/fixtures/data/*/items.json`), so they are checked against the production seed in the unit file instead.
- **Keyboard and axe**: every byline, topic and action link is reached by Tab in reading order (Option+Tab in WebKit)
  with a visible 2px focus ring; axe (WCAG 2.2 AA, both themes) has no violations on any page, screen or engine, new
  links included. Meta lines are Fira Sans 13.5px in `--color-ink-2`, 3px apart; topic and action links are 24px
  targets; byline links are inline in a sentence (2.5.8 exception).

### The builders' edits to the first round's tests

| Edit | Verdict |
|---|---|
| "no digit is left …" also removes `.page-meta` | **Confirmed.** The meta lines are code's, and are now pinned word for word (byline exactly, "Data as of <latest retrieval>.", topics from the seed), so nothing typed can hide there |
| "every link off the page is https" accepts `index.md`, `data.json`, `/report/`, `/methodology/` and `/<category>` | **Confirmed, with a gap closed.** It did not check that the targets exist: added e2e resolution and the seed check, which found FP-7 |
| `shortDate` also shortens "29 October 2026" | **Confirmed.** Day periods are now labelled as full dates in data.json (policy-decision); only month names are accepted |
| Builder's own FP-6 test checked only `time[datetime]` | **Corrected**: the visible text is now checked too, against the listed sources and the popovers' "Retrieved" dates |

### Chart and table subtitles

| Page | Subtitle | Reads well? |
|---|---|---|
| earnings | Statement of operations, fiscal 2024, US$ | Yes (labels carry `$…bn`) |
| earnings | Operating expenses, fiscal 2024, US$ | Yes |
| explainer | Consumer price index, all urban consumers, all items, not seasonally adjusted, monthly | No period or index base (O-2) |
| explainer (table) | Consumer price index, all urban consumers, all items, not seasonally adjusted | No period (O-5) |
| macro-release | Unemployment rate, seasonally adjusted, %, monthly from January 2024 | Yes |
| macro-release (table) | Seasonally adjusted, monthly from January 2024 | Acceptable: the column heads name the two measures |
| major-report | GDP, current US$, 2021 to 2025, trillions | Correct, but the scale trails the period (O-5) |
| major-report (table) | GDP, current US$, 2021 to 2025 | Yes |
| policy-decision | Target for the overnight rate, %, 8 June 2023 to 29 October 2026 | Yes |

### New findings

| # | Area / screen | Problem | Expected (spec) · where · failing test |
|---|---|---|---|
| FP-7 | Rendering, links / science, every screen and engine | **Major.** The topic link "Space" points at `/science/space`, but the taxonomy seed has only `science` (no `space` child), so the hub does not exist and the link would 404 | A page's categories are taxonomy nodes, each linking a real hub (layout.md "Page templates": "named as the taxonomy seed names them"). Input: `cli/crates/news-fixer/tests/fixture_pages.rs:565` (`["science", "space"]`, also `tests/briefs.rs:283`); seed: `cli/crates/news-clerk/src/rules.rs:97-106`. Fix either side (add `science/space` "Space" to the seed and the local data set, or use `science`), and consider making the renderer refuse a category outside the taxonomy. Test: unit "FP-7 science: its category is in the taxonomy seed" (`it.fails`) |
| FP-8 | Data, formatting / major-report, every screen and engine | **Blocker.** The standfirst, the meta description and index.md read "GDP in current US dollars rose by **$5.0** from 2024": a 5.0% change shown as money (before fix round 1 it read "5.0%"). data.json's `dv_kzlk4w44czg7dxrt` has `unit: "Percent"` with `currency: "USD"` | content-style.md: a change is "5.0%"; a currency symbol only on a money figure. Cause: `cli/crates/news-fixer/src/page.rs:109` copies the first input's `currency` (and `scale`) onto every derived value, whatever unit the formula gives; FP-3's fix gave the World Bank point `USD`, so `pct_change` inherited it (`share` and `pp_change` would too). Expected: `currency: null, scale: null` when the derived unit is Percent or Percentage points; the formatter could also refuse a currency on a percentage. The first round's data-ref check read "$5.0" as 5.0 and passed it. Test: unit "FP-8 major-report shows its GDP change as 5.0%, not $5.0" (`it.fails`) and "%s shows every percentage as a percentage" on the other six |
| FP-9 | CI / PR #117 | "Site screenshots (smoke, Playwright image)" fails: 104 = 26 component fixture baselines × 4 smoke screens, each taller than its baseline (e.g. Waterfall-default 360 light: 1414 → 1548px), because the renderer now adds the fixed base to every rendered page | Baselines regenerated in the Playwright image with the reason recorded (site/TESTING.md, "Screenshots"). **Fixed** by b085ed1 (104 regenerated baselines, merged here); CI to confirm |
| FP-10 | Rendering, data / all 62 component fixture pages (the seven pages are right) | **Major.** "Data as of" is the latest `retrieved_at` of *every* source in sources.json, not of the page's sources. Component fixture pages render with the merged sources of every fixture bundle, so every one reads "Data as of 28 November 2026" (Waterfall/default cites one source, retrieved 1 November 2024; pages with no source, such as ImageFigure and Page, still show a date). A production bundle whose sources.json holds an uncited source would be wrong the same way | content-style.md:81 "the latest retrieval date of the page's sources"; PageMeta's own prop (`site/src/components/PageMeta/PageMeta.tsx:31`) "of the sources the page cites"; "Data date not available." when there are none. Cause: `site/src/renderer/render.tsx:409` passes `Object.values(sources.sources)`, and the meta is built at `:423`, before the body has rendered and the cited sources are known (the sources list solves this with `LateSources`). The docs disagree: `design/layout.md:67` and ADR 0013 say "the latest `retrieved_at` in sources.json"; content-style.md and the component say the page's sources; settle one wording. Test: unit "FP-10 every component fixture page dates its data by the sources it lists" (`it.fails`, lists all 62) |

Observations (minor, not blocking):

| # | Where | Observation |
|---|---|---|
| O-1 | macro-release | Still open from round one: key figure "0.1%" with no direction word or sign |
| O-2 | explainer line chart | Still open: the subtitle names neither the period nor the index base |
| O-4 | Fixed base and chart downloads, all pages in production | The actions row links `index.md` and `data.json` relative to the page (as chart downloads already were). That holds only when the page is read at its trailing-slash URL. The Technical Design writes article URLs bare (`/2026/11/apple-fy26-q4-results`), and `pageFileUrls` (`workers/shared/src/urls.ts:79`) says the bare alias serves index.html; read there, `index.md` resolves to `/2026/11/index.md`. The fixture route redirects bare to slash (307), so the fixture pages are fine. Needs a decision: redirect bare article URLs to the slash form, or write the links from the page path |
| O-5 | major-report and explainer subtitles | "GDP, current US$, 2021 to 2025, trillions" follows the recorded decision ("…, billions") but reads as if the period were in trillions; content-style's own example puts the scale with the unit ("US$ millions"): "GDP, current US$ trillions, 2021 to 2025". The explainer table's subtitle has no period |
| O-6 | earnings popovers | The description line is the raw XBRL concept ("RevenueFromContractWithCustomerExcludingAssessedTax, fiscal 2024") and the document line is "Apple Inc. annual report on Form 10-K"; components.md's example is "Apple Inc. Form 10-K, fiscal 2024". Present since round one |

### Re-test runs

Built once with `CLOUDFLARE_ENV=local NEWS_FIXTURES=1 NEWS_PREVIEW=1`, served by `wrangler dev` (port 4329),
Playwright with one worker, output on D:. The same spec file as round one plus 22 re-test tests per screen.

- **Vitest** `tests/unit/fixture-pages.tester.test.ts`: 304 tests, 301 passed, 3 failing as expected (FP-7, FP-8,
  FP-10). New: bundles byte-equal to a fresh render (7), renderer stamp (7), byline, "Data as of", topics, actions row
  and index.md (35 + 1), percentages (7), subtitles (one scale each, scaled values named), component-page "Data as of".
- **Chromium full matrix** (`chromium-*`: 20 width projects, 2 landscape, print, motion, 2 forced colours): 2,206 runs,
  2,010 passed, 196 skipped, **0 failed**, in 59 minutes. Skips are by design (social cards once at light 1440; 200%
  zoom below 640px). FP-5's hydration test passes on all 22 screens with no allowance left.
- **Firefox** `firefox-light-390`, `firefox-dark-1440`, the whole spec: 198 runs, 179 passed, 19 skipped, 0 failed.
- **WebKit** `webkit-light-390`, `webkit-dark-1440`, the whole spec: 198 runs, 165 passed, 19 skipped, 14 failed on
  one fault in my new keyboard test (Playwright's WebKit tabs to links with neither Tab nor Option+Tab, as the repo's
  other specs note); fixed to focus each link directly there, then 14 of 14 passed. 0 product failures.
- This round ran every test of the spec in Firefox and WebKit at both screens, wider than round one's subset.
- `bun run typecheck` (site): 0 errors. Biome on both test files: clean.
- **Screenshots**: none taken by this pass (no Linux image here); CI's baselines are FP-9.

## Tests

| File | What |
|---|---|
| `site/tests/unit/fixture-pages.tester.test.ts` | The bundles' own files, no build. **Data fidelity**: every popover's full value is a data.json value exactly, and its trigger is that value rounded; every `[data-ref]` (cited figures, key figures, change lines with their direction word, table cells, sparkline ends, periods, context lines, quotes) shows its own reference; every chart row in an island's props; every chart CSV value is in data.json; no digit left in the text that is not a reference, a period, a context line or a quote. **Source data**: every data point (151) equals the recorded source file at its locator (SEC companyfacts, BLS, World Bank, Bank of Canada Valet). Also the sources panel (each cited source once, `#source-` links land, publisher, https links, chart downloads present in the bundle), title and description, no digit in the Copy outside a `{ref}`, true minus, dates and fiscal periods, currency symbols, chart scale in the subtitle, the fixed base of the page. The figure reader is written apart from `site/src/format`, so the check does not trust the code it checks; a planted wrong figure (`$210.9bn` for 210,352,000,000) and a typed number ("12 per cent") each fail it |
| `site/tests/e2e/fixture-pages.tester.spec.ts` | Every page on every screen: reads (no sideways scroll, nothing off screen or clipped, no text under 12px, targets ≥ 24px, the two typefaces); axe WCAG 2.2 AA in the project's theme and the other by `data-theme`, theme tokens checked, heading outline; 200% text (no content lost outside the chart plots) and 200% zoom; JavaScript only on pages with chart islands, no layout shift once fonts are in; web fonts blocked; motion (reduced and allowed); forced colours; print; every source popover by keyboard in reading order (Tab, Enter or Space, placed on screen, Escape back to its trigger) and by click or tap; every chart named, sourced, its data table opening, one tab stop, Home/arrow/End moving a tooltip of its own values on screen, Escape closing it; the science photograph blocked; a social card for every chart; every island hydrating without a mismatch (FP-5); a `@smoke` pass over all seven |
| `site/tests/e2e/fixture-pages.reader.tester.spec.ts` | Fourth round: each committed `index.html` served byte for byte at an article URL as R2 would (head, reading checks, axe in both themes, unchanged from the fixture route, JS budget and layout shift, relative links, print); chart tooltips by hover and tap; data-table toggle by pointer; table figures in view; FP-11 to FP-14 as `test.fail` |

Known defects are written as tests that fail while the defect stands (`it.fails` in Vitest, `test.fail` in
Playwright), with the finding id in the test name. Fixing a defect turns its test red; the fixer then makes it a plain
test. In the browser spec, policy-decision's tests allow the FP-5 hydration error so every other area is still tested
on that page (after the error React redraws the chart on the client, and that redrawn page passes).

## Per page

| Page | Verdict | Findings |
|---|---|---|
| earnings | **FAIL** | FP-1 (fiscal year shown as an ISO interval); FP-6 |
| explainer | PASS | FP-6; O-2 |
| macro-release | PASS | FP-6; O-1 |
| major-report | **FAIL** | FP-3 (GDP without its currency), FP-4 (chart scale missing); FP-6 |
| news-story | PASS | FP-6 |
| policy-decision | **FAIL** | FP-5 (blocker: step chart fails to hydrate), FP-2 (ISO dates); FP-6 |
| science | PASS | FP-6 |

Everything else passed on every page: every figure traces to data.json and to the recorded source, every source is
listed and linked, axe is clean in both themes on every screen, keyboard paths work, nothing overflows at any width or
at 200% text or zoom.

## All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☐ pass ☑ fail | unit: one article, headline, standfirst, sources panel; title and description match; e2e: every page reads | FP-6: no byline, "Data as of", categories or Markdown/JSON/report links on any page |
| Data | ☑ pass | unit: popovers, `[data-ref]`, chart rows, CSVs, leftover digits, 151 data points against the recorded sources | Every number on the seven pages traces to data.json by code and from there to the recorded source file; none typed. A planted wrong figure and a typed number both fail |
| Content edge cases | ☑ pass | e2e "reads at this screen size" on 22 screens; unit "no digit outside a reference" | Long chart and table labels (Waterfall rows, BLS series names), a 33-month table, a quote with digits, a photograph, a page with no figures (news-story) |
| Formatting | ☐ pass ☑ fail | unit: true minus, dates and periods, currency, chart scale | FP-1, FP-2, FP-3, FP-4. Rounding, thousands separators, `bn`/`trn`, `%`, "points", true minus are right |
| Server rendering | ☐ pass ☑ fail | e2e: no JavaScript on news-story and science; FP-5 test | Pages are complete static HTML; policy-decision's SSR markup no longer matches its island (FP-5) |
| Design-system compliance | ☑ pass | e2e: two typefaces, 12px floor, 24px targets, theme tokens in both themes; forced colours | One highlight per chart; crimson not used for a fall (macro-release's fall is in words) |
| Accessibility | ☑ pass | e2e axe (both themes, every screen, three engines), heading outline, keyboard popovers and charts, chart names | Zero axe violations of any impact. Screen readers: none by hand (no NVDA, VoiceOver or TalkBack here) |
| Interaction | ☑ pass | e2e popovers (keyboard, click, tap), chart keyboard and tooltips, data table toggle | Every popover on screen at every width |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | e2e: system theme and `data-theme` on every screen; `chromium-forced-colors-*`; `chromium-print` | Print: white page, headline, figures, charts, sources kept, no popover open |
| Motion | ☑ pass | e2e reduced motion on every screen; `chromium-motion` | Nothing animates on load; transitions ≤ 200 ms |
| Zoom (200% zoom, 200% text) | ☑ pass | e2e on every screen | No content lost, no sideways scroll; 200% zoom skipped below 640px (the 320 project is the 400% case) |
| Failures (images, video, data) | ☑ pass | e2e: science photograph blocked; fonts blocked on every page | Frame keeps its size, alt text and credit stay. No video on these pages; missing data is covered by the renderer's own edge-case fixtures |
| Performance (JS budget, CLS, render time) | ☑ pass | e2e: no JavaScript on static pages, layout shift after fonts < 0.001 on every screen (Chromium) | JS on chart pages: 70.3 KB gzip (React and the hydrator) plus about 1.2–1.6 KB per chart chunk and 1.3 KB shared interaction, within the 80 KB island-page budget. CLS since navigation, font swap included: at most 0.011 over 224 runs. Render time is Plate's (the Rust golden test) |
| Cross-browser (Chromium, Firefox, WebKit) | ☑ pass (subset) | Chromium full matrix; Firefox and WebKit subset at 390 light and 1440 dark | See Runs |

## Different screens

All seven pages, every screen; Chromium unless marked.

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | Popovers and tooltips inside the gutters; tables scroll inside their own box |
| 360 | ☑ | ☑ | |
| 390 | ☑ | ☑ | Also Firefox and WebKit (light; the axe test checks dark by `data-theme`) |
| 430 | ☑ | ☑ | |
| 600 | ☑ | ☑ | |
| 768 | ☑ | ☑ | |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | Also Firefox and WebKit (dark; light by `data-theme`); social cards |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | Popovers open and close on tap; targets ≥ 24px |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | 3× under 600, 2× under 1120, 1× above (the project matrix) |
| In context (article, home fixtures) | ☑ | ☑ | These pages are the components in context (article). The fixture layout has no masthead, rail or footer, so the shell around an article is not part of this pass (see FP-6) |

## Runs

Built once with `NEWS_FIXTURES=1 NEWS_PREVIEW=1 CLOUDFLARE_ENV=local`, served by `wrangler dev` on port 4341,
Playwright with one worker (a cargo build ran alongside), Vitest with `--maxWorkers=1`.

- **Vitest** `tests/unit/fixture-pages.tester.test.ts`: 222 tests, 211 passed, 11 failing as expected (FP-1, FP-2,
  FP-3, FP-4 and FP-6 on seven pages).
- **Chromium full matrix** (`chromium-*`: 20 width projects, 2 landscape, print, motion, 2 forced colours): 1,722
  runs, 1,520 passed, 202 skipped, 0 failed. The passes include the FP-5 test failing as expected on the 22 screen
  projects. Skips are by design: the social cards run once (light 1440); 200% zoom below 640px. The run went in three
  parts: the D: drive filled up (ENOSPC, from other jobs) at the 980 project, so the run was stopped and resumed from
  `chromium-light-980` with test output on C:; 17 print and forced-colours runs then failed on two faults in my tests
  (print media not emulated; an ambiguous locator), which were fixed and re-run (21 of 21 passed).
- **WebKit and Firefox subset** (reads, axe in both themes, 200% text and zoom, keyboard popovers, chart keyboard and
  tooltips, the photograph failure, FP-5) at `-light-390` and `-dark-1440`: 72 runs per engine, 65 passed and 7
  skipped (200% zoom below 640px) in each, 0 failed. Each engine took under 3 minutes for both screens.
- Not run in Firefox and WebKit: the other widths and landscape, print, motion, fonts blocked, the JavaScript and
  layout-shift test (CLS is Chromium-only anyway), click and tap popovers, the chart data-table test, the social cards
  (Chromium only by design). Forced colours exist only in Chromium.
- **Screenshots**: no baselines (accepted exception below).
- `bun run typecheck`: 0 errors. Biome on the two test files: clean.

## Issues found

Sent back to the builders with the area, the screen, what is wrong, what the spec expects and the failing test. None
is fixed here (the tester does not fix component or pipeline code).

| # | Area / screen | Problem | Expected (spec) · where · failing test |
|---|---|---|---|
| FP-1 | Formatting / earnings, every screen and engine | The fiscal year reads "2023-10-01/2024-09-28": standfirst, prose, both chart subtitles, the bar chart's accessible name, the data table head, the popovers | `design/content-style.md` "Dates and periods": "Fiscal periods as the company labels them. Apple: 'fiscal 2024'". The SEC connector labels a duration `{start}/{end}` (`cli/crates/news-connectors/src/sec.rs:357`) even when it has the filing's `fiscal_year`/`fiscal_period` for the fact (lines 361–366); `formatPeriodLabel` passes labels through (`site/src/format/dates.ts:103`). Test: unit "FP-1 earnings shows its fiscal year as Apple labels it" |
| FP-2 | Formatting / policy-decision, every screen and engine | ISO dates in reading text: "which had applied since 2025-10-30", "In effect from 2026-10-29", "first rise since 2023-07-13", the Timeline dates, the chart subtitle "2023-06-08 to 2026-10-29" (the chart's own event labels already say "29 Oct 2026") | content-style.md: "Full dates: day month year, no comma: 1 November 2024"; short dates in tables, lists and axes. Valet periods are labelled with the raw date (`cli/crates/news-connectors/src/boc_valet.rs:134`, `:154`) and the context lines quote that label (`cli/crates/news-fixer/src/context.rs`). Test: unit "FP-2 policy-decision shows its dates as day month year" |
| FP-3 | Formatting, data / major-report, every screen and engine | America's GDP is "30.8trn" and "29.3trn" with no currency (headline, standfirst, key figures, popovers "29,298,013,000,000 current US$", sparkline name "23.7trn to 30.8trn") | content-style.md "Currencies": US dollar `$`: "$30.8trn". The World Bank connector keeps the unit "current US$" and sets `currency: None` (`cli/crates/news-connectors/src/worldbank.rs:160`), so the formatter has no currency. Test: unit "FP-3 major-report shows America's GDP as a dollar figure" |
| FP-4 | Charts, content / major-report, every screen and engine | The column chart labels its columns "23.7" … "30.8" and its axis "10 20 30 40" (trillions), but the subtitle is "GDP, current US$, 2021 to 2025": read as written, GDP was 23.7 dollars | content-style.md: "Subtitle: what is plotted, the period and the unit … axis ticks then carry bare numbers". The scale the chart divides by must be in the subtitle (or the labels must carry it). The subtitle is the Copy's (`pipeline/fixtures/copies/major-report.json`); ColumnChart scales without saying so. Test: unit "FP-4 major-report: a column label scaled away from the data names its scale" |
| FP-5 | Server rendering / policy-decision, every screen, Chromium, Firefox and WebKit | **Blocker.** The step chart island fails to hydrate: "island hydration error LineChartPlot … Minified React error #418" on load, and React redraws the chart on the client. The bundle was rendered before #107 changed the line chart island's props (`EventMarker.tight`, `site/src/components/LineChart/LineChartPlot.client.tsx:58-59` and `:132`): the bundle's static events row no longer matches what the island draws | Static HTML and hydration match with no warnings (news-component-testing, "Server rendering"). Fix: re-render the fixture bundles (`NEWS_UPDATE_GOLDEN=1 cargo test -p news-fixer --test fixture_pages` with Bun). Two process gaps behind it: the byte-for-byte re-render check skips when Bun is missing (`cli/crates/news-fixer/tests/fixture_pages.rs:888-894`), so CI's Rust job did not catch the stale bundle; and an island prop change breaks every bundle already rendered with the old props, which published pages will meet on every island change (keep island props backward compatible, or tie the island script to the bundle's renderer version: a renderer decision). Test: e2e "FP-5 every chart island hydrates without a mismatch on every fixture page" |
| FP-6 | Rendering / all seven pages | No byline, no "Data as of", no categories and no "Report an error · Markdown · JSON · Method" links in the rendered pages | `design/layout.md` "Page templates": the fixed base appears on every article page; ADR 0013 "Code adds what the writer must not": "The byline, 'Data as of', the sources list and the disclaimer are code's". The renderer's head has fly title, headline and standfirst only (`site/src/renderer/render.tsx:293-302`). If Press (#20) is meant to add them at publish, the ADR and layout.md should say so and this becomes a #20 test. Test: unit "FP-6 <page> shows the byline and 'Data as of'" (seven) |

**Fix round (builder's claim, to be re-verified by the tester).** The fix commit claims to close FP-1, FP-2, FP-3, FP-4
and FP-5; their `it.fails` / `test.fail` markers are now plain tests, and the FP-5 hydration allowances are removed
from the browser spec. FP-6 and O-1 to O-3 are not touched. One test helper changed: `shortDate` in the unit file also
shortens a written-out date ("29 October 2026" to "29 Oct 2026"), because day periods are now labelled as full dates
in data.json and the step chart's event label stays short.

**Fix round 2 (builder's claim, to be re-verified by the tester).** Claimed closed:

- **FP-6.** The renderer adds the fixed base from bundle data, never the Copy: `PageMeta` under the standfirst (byline,
  "Data as of" = the latest `retrieved_at` in sources.json, the page.json categories as hub links) and the sources
  panel's actions row (Report an error, `index.md`, `data.json`, method) at the end of the sources list. `news render`
  sends page.json's `categories` to Plate. Decision recorded in `design/layout.md` "Page templates" and ADR 0013.
  The seven FP-6 tests are plain tests. Test changes: the "no digit left" test also removes `.page-meta` (code-made,
  like the sources panel), and seven new FP-6 tests check that its date is the latest retrieval, that it holds no
  other digit, and that the Markdown, JSON and report links are there. The "every link off the page is https" test also accepts the
  fixed base's own links: `index.md` and `data.json` (read from the bundle, like chart downloads), `/report/`,
  `/methodology/` and the page.json category hubs; any other site link still fails.
- **FP-4, extended.** Every chart that writes bare scaled labels names the scale in its subtitle (LineChart,
  StepLineChart, SmallMultiples, Heatmap, Histogram, ChoroplethMap, as ColumnChart already did), and none repeats a
  scale the subtitle already names ("US$ bn" stays as written).
- **FP-5 process gap.** An island hydrates only inside an article of the client's renderer version; another version's
  island stays as its server HTML. Any island prop or markup change must bump `RENDERER_VERSION` (now 1.2.0).
  Bundles re-rendered.

Not touched: O-1 to O-3.

Observations (minor, not blocking):

| # | Where | Observation |
|---|---|---|
| O-1 | macro-release key figure "Nonfarm payrolls, change on the month" | Shows "0.1%" with no direction word or sign; the prose says "rose by 0.1%". content-style.md "Change words" would give "Up 0.1%" or "+0.1%" |
| O-2 | explainer line chart subtitle | Does not name the index base; "Index 1982-1984=100" is only in the popovers |
| O-3 | in context | The fixture layout hosts the article alone (no masthead, rail or footer), so spacing against the shell is not tested here |

## Accepted exceptions and open items

| Exception | Reason | Approved by |
|---|---|---|
| No screenshot baselines for the fixture pages | Baselines are made only in the Linux Playwright image (`bun run test:visual`, site/TESTING.md), not on this laptop in this pass. Every screen is still checked by the untagged tests without pixels | Open: next visual run |
| Firefox and WebKit on a subset at two screens | Briefed scope (laptop load, a cargo build alongside). The subset covers reading, axe, zoom and keyboard; the rest is listed under Runs | Orchestrator's brief |
| No screen reader by hand | No NVDA, VoiceOver or TalkBack here; roles, names, heading outline, chart names and keyboard paths asserted instead | Standing practice in this repo's sign-offs |

## Sign-off

☐ Every area and every screen above is passed or has an accepted exception. Not signed: FP-1 to FP-5 are open, and
FP-6 needs a decision. Re-test after the fixes: the unit file (the `it.fails` tests turn red), then the affected pages
on the full Chromium matrix and the Firefox and WebKit subset.
Opus 5.5 component tester, 29 November 2026

**Re-test sign-off (29 November 2026).** ☐ Not signed. FP-1 to FP-6 are closed. Five pages pass (earnings, explainer,
macro-release, news-story, policy-decision); major-report fails on FP-8 (blocker) and science on FP-7 (major). FP-10
(major) is right on the seven pages but wrong on every component fixture page, and its docs disagree; FP-9 (CI
baselines) is fixed in b085ed1, pending CI. To finish: fix FP-7, FP-8 and FP-10 (their `it.fails` tests then turn red; make them plain
tests), re-render the bundles, then re-run the unit file, major-report and science on the Chromium matrix, and the
Firefox and WebKit pair. O-4 needs a decision before the first page is published.
Opus 5.5 component tester (re-test), 29 November 2026

**Third re-test sign-off (30 November 2026).** ☑ Every area and every screen above is passed or has an accepted
exception. FP-7, FP-8 and FP-10 are closed; all seven pages pass. O-7 and O-8 are minor and can follow in any later PR.
Opus 5.5 component tester (third re-test), 30 November 2026

## Re-test for #131 (renderer 1.2.3: signed key figures, `withScale`)

Tester: Opus 5.5 component tester (did not build #131) · Date: 1 December 2026 · Commit tested: `1b8aebc`.

- **Content.** Compared with `main`, index.html and index.md of earnings, explainer, major-report, news-story,
  policy-decision and science are byte-identical once the version stamp is ignored; their chart files changed only in
  the stamp. macro-release differs only in its two payroll key figures: "+0.1%" and "+0.6%" in the trigger, the
  popover's name and index.md. **O-1 is closed** (`site/tests/unit/scale-keyfigure.tester.test.ts`, "fixture pages at
  renderer 1.2.3"). On all seven pages every key figure reads the same in HTML and Markdown, a "+" appears only on a
  positive change and every `dv_` change is signed; stamps are 1.2.3 in HTML, Markdown and meta.json.
- **Hydration.** All seven pages, every visible island hydrates with no console error, the island version guard sees
  `news-renderer 1.2.3`: every Chromium screen, Firefox and WebKit (see `ChartFigure/SIGNOFF.md` for the run counts).
- macro-release in context: the signed figures are ink, whole (the sign stays with its digits at 320 and at 200%
  text), axe-clean, and their popovers open and close as before.
- Not touched: O-2, O-5, O-6 (accepted), O-4, O-7, O-8. The `withScale` case deferred in round two is now handled;
  its new findings (WS-1 to WS-3) do not occur on any of the seven pages.

**Sign-off (1 December 2026).** ☑ All seven pages pass at 1.2.3.
Opus 5.5 component tester (#131), 1 December 2026
