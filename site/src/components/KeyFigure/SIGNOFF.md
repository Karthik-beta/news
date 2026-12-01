# KeyFigure — test sign-off

Status: **signed off**

Tester: Opus 5.5 component tester (not the builder) · Builder: Opus 5.5 component builder (issue #8) · Date: 18 November 2026
Branch / commit: `phase-3/components/data-charts-1`, components at e1d5d0c; tests, fixes and this sign-off in the commit after it

## All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | `data-charts.test.ts`; `data-charts.tester.test.ts` | Label, value, change in words, trend sparkline, alone (own source line) and inside KeyFigures |
| Data | ☑ pass | `data-charts.test.ts` "every rendered figure carries its source ID", "edge cases render as specified" | Value and change cite their data refs; unknown and null values say "No data" and have no popover; zero, negative, ≥ 1e12 and very small values |
| Content edge cases | ☑ pass | `data-charts.tester.spec.ts` "nothing clipped or off screen" on every screen; `data-charts.spec.ts` "reads at this screen size" | Long labels wrap; a long unbroken figure wraps (`overflow-wrap: anywhere`) |
| Formatting | ☑ pass | `data-charts.tester.test.ts` formatting describes; `data-charts.test.ts` | Rates keep the source's digits (5.50%, 4.50%); change in words ("Up 2.0% on fiscal 2023"); true minus; compact money |
| Server rendering | ☑ pass | `tests/ssr/`; `data-charts.spec.ts` "pages of key figures and tables ship no JavaScript" | Complete HTML without JavaScript; no script on the page; no hydration markers |
| Design-system compliance | ☑ pass | `chart-colours.test.ts`; token lint; `data-charts.spec.ts` "no fall is shown in crimson" (key-figure change in ink-2) | Tokens only; change words never coloured; no boxes, radius or shadow on content |
| Accessibility | ☑ pass | `data-charts.spec.ts` "no WCAG 2.2 AA violations" (both themes); `data-charts.tester.spec.ts` forced colours | axe: zero violations of any impact in light and dark, every screen run. Screen readers checked: none by hand (see Runs) |
| Interaction | ☑ pass | `data-charts.tester.spec.ts` "citation popovers open on click, tap, Enter or Space only" | Value opens its citation popover on click, tap, Enter and Space only; hover and focus leave it closed; Escape and outside close |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | `data-charts.spec.ts`; `data-charts.tester.spec.ts` forced colours and print | Light, dark by system and by `data-theme`; forced colours axe-clean; print hides the interface and the tap underline |
| Motion | ☑ pass | `data-charts.tester.spec.ts` "nothing animates on load", "transitions stay within 200 ms" (@motion) | No animation on load; 0 ms under reduced motion |
| Zoom (200% zoom, 200% text) | ☑ pass | `data-charts.tester.spec.ts` "reflows at 200% text size and 200% zoom" | No sideways scroll, nothing off screen, on every width |
| Failures (images, video, data) | — n/a | — | — n/a: no images or video; missing and unknown data render "No data" (see Data) |
| Performance (JS budget, CLS, render time) | ☑ pass | `data-charts.spec.ts` "ship no JavaScript"; `data-charts.tester.spec.ts` layout shift after fonts; `tests/ssr` render time | JS: 0 KB. Shift after fonts < 0.001 in Chromium. Render time: see Runs |
| Cross-browser (Chromium, Firefox, WebKit) | ☑ pass | all specs, `chromium-*`, `firefox-*`, `webkit-*` | Passes in all three engines on the screens run |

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

## Test files

- `site/tests/unit/data-charts.tester.test.ts` (tester): rate digits, units, true minus, KeyFigures 2-4, colour roles, DC-1
- `site/tests/e2e/components/data-charts.tester.spec.ts` (tester): every fixture page on every screen (clipping, 200% text and zoom, motion, CLS, forced colours, print), island scripts blocked, popovers click-only, one tab stop, hover and tap tooltips, sticky first column, rate digits, missing-data hatching, DC-1, in context; `galleryChecks` for ChartFigure, DataLinks, SourcePopover and Sparkline
- `site/tests/unit/data-charts.test.ts`, `site/tests/component/chart-islands.test.tsx`, `site/tests/unit/chart-colours.test.ts`, `site/tests/e2e/components/data-charts.spec.ts` (builder): references, edge cases, CSV = table, keys and taps, colour validation, budgets
- `site/tests/ssr/`, `site/tests/integration/budgets.test.ts`: server rendering, render time, JS budgets
- Fixtures added by the tester: `fell` in BarChart, ColumnChart and LineChart edge cases; `rates` in KeyFigures edge cases

## Sign-off

☑ Every area and every screen above is passed or has an accepted exception.
Signed: Opus 5.5 component tester, 18 November 2026

## Re-test: a key figure whose value is a change shows a signed figure (PR #131, 1 December 2026)

Tester: Opus 5.5 component tester (did not build #131) · Commit tested: `1b8aebc` (`phase-4/site/scale-and-keyfigure`).
The change: `change.ts` `figureText` writes a `dv_` `pct_change`, `pp_change` or `diff` as a signed figure ("+0.1%",
"−1.9 points", "+$5.6bn"), its sign from the value; `SourceRef` takes an optional `shown`; the Markdown uses the same
function. Builder's decision kept: a signed figure, not "Up 0.1%". content-style.md "Change words" gives words or a
signed figure, and components.md now says which a key figure's value uses; the change line under it stays in words. No
contradiction with the documents.

| Area | Result | Tests (`site/tests/unit/scale-keyfigure.tester.test.ts`, `site/tests/e2e/components/scale-keyfigure.tester.spec.ts`) |
|---|---|---|
| Data, Formatting | ☑ pass | Up, down, points (singular "1 point"), basis points, money diff up and down, ≥ 1e12 ("+$1.3trn"), 0.0004% with its digits, counts, €, ₹. Zero, "0", "0.0", "−0.0" and "−0" show no sign ("0.0%", "0 points"): a signed zero would claim a direction, and content-style.md has no signed zero. The size is exactly `formatValue`'s; only the sign is added. `share`, `dp_` levels and negative levels are unchanged |
| Server rendering, HTML = Markdown | ☑ pass | Every KeyFigure and KeyFigures fixture and all seven fixture pages: the figure in HTML equals the one in index.md. No script: KeyFigure is still static |
| Design system | ☑ pass | No brand, highlight or inline colour in any key figure; computed colour equals `--color-ink` in both themes on every screen; the change line stays in words, ink-2 |
| Accessibility | ☑ pass | axe on `.key-figure` (WCAG 2.2 AA) every screen, both themes, three engines, forced colours. Accessible name is the shown text ("+0.1%", "−7.7%", U+2212, never a hyphen); the popover is named "Source for +0.1%". Screen readers: not checked by hand (none on this machine), so whether each reader announces "+" and U+2212 at its default punctuation level is unverified; the text they receive is asserted instead |
| Interaction | ☑ pass | Popover opens on click and Enter, closes on Escape, for every signed figure |
| Content edge cases, Zoom | ☑ pass | The sign never parts from its first digit (`overflow-wrap: anywhere` could do it), at 100% and 200% text, 320 to 1920; nothing clipped, no sideways scroll, no text under 12px |
| Themes, print, forced colours | ☑ pass | Light and dark (system), print, forced colours light and dark |
| Cross-browser | see Runs | |

Issues found:

| # | Area / screen | Problem | Expected, failing test |
|---|---|---|---|
| KF-1 (minor) | Interaction, all screens | A rise's popover value line says "2.0%" under a trigger "+2.0%" ("Source for +2.0%"); a fall says "−7.7%" in both. `SourcePopover.tsx:57` writes the as-reported value, which has no plus | The popover repeats the sign for a change (pass `shown`'s sign through, or `formatSigned` the exact value for a change formula). `it.fails("KF-1: …")` in the unit file |

Runs: see the ChartFigure re-test of the same date for the shared run counts.

Signed: Opus 5.5 component tester (#131), 1 December 2026. KeyFigure passes; KF-1 is minor and not blocking.
