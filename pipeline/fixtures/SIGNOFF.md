# Fixture pages — test sign-off

Status: **not signed off.** Four pages pass (explainer, macro-release, news-story, science). Three fail on
page defects: earnings (FP-1), major-report (FP-3, FP-4) and policy-decision (FP-5, a blocker, and FP-2). One gap
applies to all seven pages and needs a decision (FP-6). Karthik's side-by-side approval of the seven pages (#17,
the Phase 3 exit) is a separate step.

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

## Tests

| File | What |
|---|---|
| `site/tests/unit/fixture-pages.tester.test.ts` | The bundles' own files, no build. **Data fidelity**: every popover's full value is a data.json value exactly, and its trigger is that value rounded; every `[data-ref]` (cited figures, key figures, change lines with their direction word, table cells, sparkline ends, periods, context lines, quotes) shows its own reference; every chart row in an island's props; every chart CSV value is in data.json; no digit left in the text that is not a reference, a period, a context line or a quote. **Source data**: every data point (151) equals the recorded source file at its locator (SEC companyfacts, BLS, World Bank, Bank of Canada Valet). Also the sources panel (each cited source once, `#source-` links land, publisher, https links, chart downloads present in the bundle), title and description, no digit in the Copy outside a `{ref}`, true minus, dates and fiscal periods, currency symbols, chart scale in the subtitle, the fixed base of the page. The figure reader is written apart from `site/src/format`, so the check does not trust the code it checks; a planted wrong figure (`$210.9bn` for 210,352,000,000) and a typed number ("12 per cent") each fail it |
| `site/tests/e2e/fixture-pages.tester.spec.ts` | Every page on every screen: reads (no sideways scroll, nothing off screen or clipped, no text under 12px, targets ≥ 24px, the two typefaces); axe WCAG 2.2 AA in the project's theme and the other by `data-theme`, theme tokens checked, heading outline; 200% text (no content lost outside the chart plots) and 200% zoom; JavaScript only on pages with chart islands, no layout shift once fonts are in; web fonts blocked; motion (reduced and allowed); forced colours; print; every source popover by keyboard in reading order (Tab, Enter or Space, placed on screen, Escape back to its trigger) and by click or tap; every chart named, sourced, its data table opening, one tab stop, Home/arrow/End moving a tooltip of its own values on screen, Escape closing it; the science photograph blocked; a social card for every chart; every island hydrating without a mismatch (FP-5); a `@smoke` pass over all seven |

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
