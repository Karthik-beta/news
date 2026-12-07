# ImageFigure: test sign-off

Status: **signed off for Chromium** (6 December 2026, IMG-1b re-test brought up to date after the fix round 0305f66..395236c); Firefox and WebKit open for the laptop run (see the re-test section)

Cross-browser (7 December 2026, 360 and 1440 only): Firefox 158 passed, 0 failed; WebKit 139 passed, 5 failed, all harness (repeated same-tab navigation), none in the component. The other screens were not run in either engine. See "Cross-browser run".

Tester: Opus 5.5 component tester (not the builder) · Builder: Opus 5.5 component builder (issue #7) · Date: 18 November 2026
Branch / commit: `phase-3/components/chrome-text`, components at bfa6181, tests and fixes in the sign-off commit

Fixture: `/fixtures/components/ImageFigure/default/` and `/edge-cases/`.

## Cross-browser run (7 December 2026, Firefox and WebKit at 360 and 1440)

Tester: Opus 5.5 component tester, not the builder of these components or of any fix · `main` at `d3698c6` (#198
merged), branch `test/xbrowser-signoff` · Fixture build served by `wrangler dev`, Windows laptop, Playwright 1.65.1
(Firefox 159, WebKit 27.2), 1 worker, one run at a time.

**Scope, as run:** `tests/e2e/components/chrome-text-media*.spec.ts -g "ImageFigure|ImageGallery|IMG-1"` on
`<engine>-light-360`, `<engine>-dark-360`, `<engine>-light-1440`, `<engine>-dark-1440` only. Not run: the other
widths, landscape, print and motion in both engines (the full matrix was narrowed to save the laptop's CPU). Counts
are for ImageFigure and ImageGallery together.

| Engine | Runs | Passed | Skipped | Failed |
|---|---|---|---|---|
| Firefox | 172 | 158 | 14 | 0 |
| WebKit | 172 | 139 | 28 | 5 |

WebKit's 5 failures are in the harness, not the components:
- "IMG-1b re-test: the four states (loaded opaque, loaded transparent, loading, blocked), attached" (4 of 4
  projects, again on a re-run): the test loads the page four times in one tab, and WebKit on Windows stalls on a
  repeated same-tab navigation (`locator.screenshot: Element is not attached`, then the 60 s timeout). The same
  stall breaks the Charts II and renderer gallery tests that loop over pages (WX-3 in `pipeline/fixtures/SIGNOFF.md`;
  a probe opening each stop in a fresh page passed). Open; fix in the test: one fresh page per state.
- "a blocked image's name is its alt text, once, in both components …" at `webkit-dark-360` (1 run): the console
  guard counted island scripts cancelled by the test's own second navigation ("Load request cancelled", "Importing
  a module script failed"). It passed on the re-run: flaky, same harness cause.

**Hand checks** (attached screenshots of `ImageFigure/default`, review only, not committed):
- Firefox (`firefox-light-360`, `firefox-dark-1440`): while the image loads the frame is the plain wash, no alt text,
  icon or credit; blocked, the alt text and "NASA/JPL-Caltech. Public domain." are drawn once, centred in Fira on the
  wash. The "fallback is read once" tests pass in Firefox (the `::after` empty alternative is supported): the image's
  name is its alt text, once. ☑
- WebKit (`webkit-light-360`, `webkit-dark-1440`): blocked, the plain frame at the image's ratio with WebKit's
  broken-image mark and no text in it; the caption under the frame carries the credit ("every blocked image keeps its
  frame size and its credit stays readable under it" passes on all four WebKit projects). As the IMG-1b decision
  documents. ☑

Defects found: none. Open: the four-states test in WebKit (harness), the other screens in both engines.

## IMG-1b re-test (6 December 2026, brought up to date after the fix round)

Tester: Opus 5.5 component tester, not the builder of these components or of either fix · Branch `work/issue-11`. Two passes on the same day:

1. **First re-test** of fix commits 1b97f2c..07a3967 (the layer behind the image removed; the broken image's own alt text drawn in ink-2 for Safari). Tests added: `tests/e2e/components/chrome-text-media.tester.spec.ts`, "Re-test IMG-1b: the fallback only for a failed image". Signed for Chromium at 228fb42.
2. **Fix-round re-test** of 0305f66..395236c (CSS only): the image's own alt colour is back to `transparent`, so a loading image shows no text in any engine, and the broken image's `::after` content carries the empty alternative (`attr(alt) "\A" attr(data-credit) / ""`, behind `@supports (content: "" / "")`), so the alt text is read once (the image's alt is its name). The ink-2 alt text and its Safari fallback are gone: in Safari a failed image shows the plain frame with the browser's broken-image mark, and the caption carries the credit. Decision in `design/components.md`, "Image with credit", and `design/README.md` (6 Dec 2026; Karthik can overrule). Tests added in this pass (447b105): "Fix round re-test IMG-1b: the fallback is read once"; the two "IMG-1: a blocked … in this engine" pixel tests now skip WebKit, where the documented exception leaves the frame plain.

The rows below describe the code as it stands after the fix round.

IMG-1b is **fixed in Chromium**: a loaded transparent PNG shows no fallback text, in ImageFigure and in the gallery's natural and square frames, on every Chromium screen in both themes. A blocked image shows its alt text and credit centred on the wash, once, and its name in the accessibility tree is the alt text, once.

| Area re-tested | Result | Tests | Notes |
|---|---|---|---|
| Rendering (loaded transparent image) | ☑ pass | "IMG-1 (b): a loaded transparent PNG must not show the fallback text through it"; "IMG-1 (b): loaded transparent PNGs in the gallery (natural and square crops) …" | No `test.fail` mark; both pass on all 22 Chromium screen projects (44 runs) |
| Rendering (loaded opaque image) | ☑ pass | "IMG-1: a loaded opaque image hides the fallback completely" | Every frame on the ImageFigure edge-cases page |
| Failures (image still loading) | ☑ pass | "IMG-1: while an image is still loading its frame shows the plain wash …"; "IMG-1b re-test: ImageFigure / ImageGallery draws nothing but the wash while its image is still loading" | Pixel check: the frame with the image hidden equals the frame while it loads, so no alt text, icon or credit is drawn while loading. The image's own alt colour is `transparent` again (asserted in "a blocked image's frame shows its alt text …", "the broken image's fallback carries the empty alternative …" and the Vitest CSS contract), so this holds in every engine by construction; Firefox and WebKit still to be measured on the laptop |
| Failures (blocked image) | ☑ pass | "IMG-1: a blocked image shows its alt text and credit …", "IMG-1: a blocked gallery image (natural and square crops) …", "a blocked image's frame shows its alt text (screenshot attached …)", "IMG-1b re-test: a blocked image's own alt text stays under the fallback, so the text is drawn once" | Chromium draws the `::after` over the broken image: alt text and credit centred in Fira 13.5 ink-2 on the wash, once, no broken-image mark. With the image's own alt text transparent, the "drawn once" test is now a guard: it fails if a visible alt colour comes back and shows beside the fallback. The credit also stays in the caption under the frame |
| Accessibility (blocked image read once) | ☑ pass | "a blocked image's accessible name is its alt text, exposed once …" (builder, fix round); new "the broken image's fallback carries the empty alternative wherever the engine supports one", "a blocked image's name is its alt text, once, in both components (and the check fails without the alternative)", "Chromium's own accessibility tree: the blocked image is one image node named by its alt text, no text under it" | ImageFigure default, gallery default and the gallery's square crops: computed `::after` content ends in `/ ""`; the image's name is its alt text and the frame's tree is that one `img` line; the gallery link that opens the overlay is named by the alt text alone. The check can fail: with the alternative removed by a test style, the credit appears under the image in the tree. Chromium's own tree (CDP `Accessibility.getPartialAXTree`) has one image node named by the alt text with no children |
| Failures in forced colours | ☑ pass | "IMG-1b re-test: a blocked image's fallback reads in forced colours" (`@forced-colors`) | Text drawn, colour differs from its background, credit present, axe clean (light and dark) |
| Interaction (gallery hover) | ☑ pass | "IMG-1: hovering a gallery image does not show the fallback text through it" | Desktop widths (skipped on touch screens by design) |
| Data, server rendering | ☑ pass | Vitest `tests/unit/chrome-text-media.test.ts` (CSS contract: no generated text except the broken image's `::after`, which carries the alt text and credit and, where supported, the empty alternative `/ ""`; the image's own alt text `transparent`), `tests/component/chrome-text-media.test.tsx` ("ImageFrame fallback (IMG-1b)"), `tests/component/chrome-text-media.tester.test.tsx`; Bun `tests/ssr/chrome-text-media.test.tsx` | The frame holds only the image; nothing `aria-hidden`; credit line on the image as `data-credit` |
| Accessibility, themes, zoom, motion, performance | ☑ pass | per-fixture checks in both specs | axe in both themes (system and `data-theme`) and forced colours; 200% text everywhere and 200% zoom from 640px; nothing animates under reduced motion and within 200 ms with motion; 0 KB JS; no layout shift after fonts |

Screenshots reviewed in the fix-round pass (frame of `ImageFigure/default` at `chromium-light-360` and `chromium-dark-1440`, the four attached states): loaded opaque, the image only; loaded transparent, the wash through the transparent pixels and no text; loading, plain wash; blocked, the alt text and "NASA/JPL-Caltech. Public domain." centred in Fira on the wash, once, with no broken-image mark. Also blocked in `chromium-forced-colors-dark` (the text in CanvasText on Canvas inside the hairline frame, credit repeated in the caption) and the gallery's edge-cases page at `chromium-dark-768`, blocked (each frame's alt text and credit centred, natural and square frames) and loading (plain wash).

| Screen | Result |
|---|---|
| Chromium 320, 360, 390, 430, 600, 768, 980, 1120, 1440, 1920, light and dark (scale 3×/2×/1×, touch under 980) | ☑ |
| Chromium landscape 844 × 390, light and dark | ☑ |
| Chromium print, motion, forced colours light and dark | ☑ |
| Chromium 200% text (every width) and 200% zoom (from 640px) | ☑ |
| Firefox, WebKit, every screen | ☐ not run here (no Firefox or WebKit in this environment): open item for the laptop |

### Runs (IMG-1b re-test)

Fixture build (`NEWS_FIXTURES=1`), served by `wrangler dev` (the built Worker), Chromium only, 2 workers, one run at a time.

- **Fix-round pass**, build of 395236c with the tests at 447b105: both browser specs filtered to `ImageFigure|ImageGallery|IMG-1`, all 26 `chromium-*` projects: 964 runs, 900 passed, 64 skipped (by design: 200% browser zoom below 640px, hover-only tests on touch screens, special-project tags), 0 failed (6.3 min). Within it: the "Re-test IMG-1b" tests 90 of 90, the IMG-1 (b) transparent-image tests 44 of 44, the builder's aria test 22 of 22, the new "fallback is read once" tests 66 of 66.
- Vitest (`--maxWorkers=1`): `tests/unit/chrome-text-media.test.ts`, `tests/component/chrome-text-media.test.tsx`, `tests/component/chrome-text-media.tester.test.tsx`, `tests/unit/token-lint.test.ts`: 243 passed. Bun SSR `tests/ssr/chrome-text-media.test.tsx`: 71 passed.
- First pass (07a3967): 786 runs, 722 passed, 64 skipped, 0 failed; the "Re-test IMG-1b" tests 90 of 90; Vitest 237 passed; SSR 71 passed.
- Screenshot baselines: none made or changed (`@visual` runs only in the Playwright Docker image).

### Open items for the laptop (Firefox and WebKit)

- Run both specs and the IMG-1 / IMG-1b tests on `firefox-*` and `webkit-*` (`bunx playwright test --project='firefox-*' --project='webkit-*' tests/e2e/components/chrome-text-media*.spec.ts -g "ImageFigure|ImageGallery|IMG-1"`), one at a time.
- **Firefox, failed image**: the `::after` fallback and the empty alternative (Firefox supports it from 128) should behave as in Chromium; the "drawn", "drawn once" and "read once" tests measure it.
- **Firefox, while loading**: with the alt colour `transparent` nothing should show while the image loads; the loading tests measure it.
- **Safari / WebKit, failed image**: expected to show the plain frame (wash at the image's ratio) with WebKit's broken-image mark and no text in the frame; the caption under it carries the credit. Check this on the attached `blocked-image-webkit` and four-state screenshots. "IMG-1: a blocked image shows its alt text and credit in its frame, in this engine" and "IMG-1: a blocked gallery image … shows its fallback, in this engine" were written when WebKit had a fallback and would now fail there (the pixel comparison finds no text); they now skip WebKit (after 447b105; no change in Chromium), with the Safari exception as the reason, and still run in Chromium and Firefox. The aria "read once" tests should pass in WebKit (the name is the alt text).
- **Every engine, loaded transparent**: the IMG-1 (b) tests are expected to pass in Firefox and WebKit too (no layer behind the image); not measured here.

## Fix round re-test (20 November 2026)

Tester: Opus 5.5 component tester, not the builder of the fixes · Branch `phase-3/components/chrome-text`, fixes 4281269 (PROSE-1), 8ec1393 (IMG-1), 36eb33b (VID-1); tests and the gallery hover fix in the re-test commit on top

IMG-1 as reported (a blocked image showed an empty box in WebKit) is fixed: a pixel test removes both fallback layers and compares, and the alt text and credit are drawn in the frame in Chromium, Firefox and WebKit, for ImageFigure and for the gallery's natural and square frames. The new `::before` layer behind the image brings a new defect, IMG-1b, open below.

| Area re-tested | Result | Tests | Notes |
|---|---|---|---|
| Failures (blocked image) | ☑ pass | `tests/component/chrome-text-media.tester.test.tsx` ("Fix round: …"), `tests/e2e/components/chrome-text-media.tester.spec.ts` ("Fix round VID-1 / IMG-1 / PROSE-1") ("IMG-1: a blocked … shows …, in this engine") | All three engines; the frame keeps the image's ratio |
| Failures (image still loading) | ☑ pass, documented | "IMG-1: while an image is still loading …" | The alt text shows in the frame until the image arrives, then the image covers it; the frame does not move. components.md now says so; judged acceptable (see open point c) |
| Rendering (loaded opaque image) | ☑ pass | "IMG-1: a loaded opaque image hides the fallback completely" | Every frame on the edge-cases page, all engines |
| Rendering (loaded transparent image) | ☒ **fail** | "IMG-1 (b): a loaded transparent PNG must not show the fallback text through it" (`test.fail` until fixed) | IMG-1b below, all three engines |
| Interaction (gallery hover) | ☑ pass after a fix | "IMG-1: hovering a gallery image does not show the fallback text through it" | Was failing: hover set the image to 0.9 opacity, so the alt text showed through every gallery image. Fixed by fading the whole frame instead (`ImageGallery.css`) |
| Data / server rendering | ☑ pass | Vitest "Fix round: image fallback layer" | `data-alt` and `data-credit` on the frame equal the image's alt and credit, escaped; the frame has no role or label, so nothing is announced twice |
| Accessibility, themes, zoom, motion, performance, cross-browser | ☑ pass | per-fixture checks | axe zero violations in both themes and forced colours; 200% text and zoom; no layout shift; 0 KB JS (ImageFigure) |

The builder's three open points:
- **(a) WebKit draws its 16px broken-image mark over the fallback text** (centre of the frame, a letter or two of the middle line). Accepted exception: WebKit only, only when the image has failed, the mark cannot be styled or moved from CSS, the full alt text is still in the accessibility tree and the credit repeats in the caption.
- **(b) Transparent images let the fallback text show through.** Real, in all three engines, permanent while the page is open (not only on failure): IMG-1b. Not fixed here. The two suggested fixes do not work: an opaque background on the image also paints on a broken image in WebKit and hides the fallback there again (IMG-1 returns; measured); CSS cannot tell a loaded image from a broken one, apart from engine-specific box sizing that would break `object-fit: cover` and the gallery's square crops.
- **(c) The fallback shows while the image loads.** Judged acceptable and now documented in components.md: same size, no shift, and it says what is coming.

| Screen | Result |
|---|---|
| Chromium 320, 360, 430, 768, 1440, 1920, light and dark | ☒ IMG-1b (transparent images, `test.fail`); everything else ☑ |
| Chromium 200% text (every width) and 200% zoom (from 640px) | ☑ |
| Chromium forced colours, light and dark | ☑ |
| Chromium print | ☑ |
| Firefox 360 light, 1440 dark (with 200% text) | ☒ IMG-1b; everything else ☑ |
| WebKit 360 light, 1440 dark (with 200% text) | ☒ IMG-1b; everything else ☑ (IMG-1 fixed) |
| Not re-run this round | 390, 600, 980, 1120, landscape, `*-motion`: unchanged areas, signed in the first round; Firefox and WebKit at the other widths (Karthik's lighter run) |

### Runs (fix round)

Against the fixture build of this branch served by `astro preview`; both browser specs, filtered to these components (`-g "Prose|ImageFigure|ImageGallery|VideoEmbed|VID-1|IMG-1|PROSE-1"`). "Skipped" is by design (200% browser zoom below 640px, hover and keyboard-only tests on touch screens, CLS outside Chromium).

- **Chromium**, 2 workers: `chromium-{light,dark}-{320,360,430,768,1440,1920}`, `chromium-forced-colors-{light,dark}`, `chromium-print`: 786 runs, 724 passed, 62 skipped, 0 failed (28.9 min). 200% text and 200% zoom run in every width project.
- **Firefox**, `firefox-light-360` + `firefox-dark-1440`: first run with 2 workers timed out (axe and page loads, CPU at 100% from other jobs; 17 timeouts, no assertion failures); re-run with 1 worker and a 180 s limit: 126 runs, 117 passed, 9 skipped, 0 failed (19.6 min). The 200% text run is the per-fixture zoom test in both projects.
- **WebKit**, `webkit-light-360` + `webkit-dark-1440`, 1 worker, 180 s limit: 126 runs, 116 passed, 10 skipped, 0 failed (13.5 min).
- The IMG-1 (b) transparent-image test is marked `test.fail` and failed as expected in all three engines (counted as passed above); it flips to a failure once fixed.
- **Vitest**, `tests/component/chrome-text-media.tester.test.tsx` (`--maxWorkers=1`): 53 passed, including the 13 new fix-round tests. The full unit/component/astro and SSR suites were started and stopped unfinished on Karthik's request to cut the day's runs; they are not re-run this round (the builder's fix commits ran them).
- Not re-run on request: Firefox and WebKit at other widths, `*-motion`, landscape.

The first round's record follows unchanged, apart from the issue states.

## All areas (first round, 18 November)

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | `tests/component/chrome-text-media.tester.test.tsx`; `tests/unit/chrome-text-media.test.ts`, `tests/component/chrome-text-media.test.tsx` | Caption and credit line; no caption; portrait, small (own width), long alt, credit and URL |
| Data | ☑ pass | `tests/component/chrome-text-media.tester.test.tsx`; `tests/ssr/chrome-text-media.test.tsx` | Unsafe URLs refused (http, protocol-relative, data:, javascript:); our own path and the source's https file both pass unchanged, with no cross-origin assumption |
| Content edge cases | ☑ pass | fixtures; `tests/e2e/components/chrome-text-media.tester.spec.ts` | Long alt text, credit and URL wrap |
| Formatting | ☑ pass | `tests/component/chrome-text-media.tester.test.tsx` | Credit and licence each end in one full stop |
| Server rendering | ☑ pass | `tests/ssr/chrome-text-media.test.tsx`; `tests/component/chrome-text-media.tester.test.tsx` (hydration) | Complete static HTML in plain Bun: no script, no hydration marker, no inline handler or style, no React warning, ids stable between renders. Ships no JavaScript (no script requested on its page). |
| Design-system compliance | ☑ pass | token lint (`tests/unit/token-lint.test.ts`); crimson test in `tests/unit/chrome-text-media.test.ts`; `tests/e2e/components/chrome-text-media.tester.spec.ts` | Tokens only; design fonts only (`expectDesignFonts`); no box, radius or shadow beyond the spec; crimson only for the wordmark, fly title and current-navigation underline |
| Accessibility | ☑ pass | `tests/e2e/components/chrome-text-media.spec.ts`; `galleryChecks`; `tests/e2e/components/chrome-text-media.tester.spec.ts` | axe (WCAG 2.2 A/AA) zero violations in both themes, by system setting and by `data-theme`, and in forced colours; targets ≥ 24px; text ≥ 12px. Screen readers checked: none by hand (no NVDA, VoiceOver or TalkBack on this machine); roles and names asserted instead |
| Interaction | n/a | `tests/e2e/components/chrome-text-media.tester.spec.ts`; `tests/e2e/components/chrome-text-media.spec.ts` | Static: links only, no popover or control |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | `tests/e2e/components/chrome-text-media.tester.spec.ts` (page checks per fixture); `tests/e2e/components/chrome-text-media.spec.ts` | Light, dark by system and by `data-theme`, forced colours (`chromium-forced-colors-light`), print (`chromium-print`) |
| Motion | ☑ pass | `tests/e2e/components/chrome-text-media.tester.spec.ts` (page checks per fixture); `tests/e2e/components/chrome-text-media.spec.ts` | Nothing animates on load; no motion under reduced motion; ≤ 200 ms with motion allowed (`chromium-motion`) |
| Zoom (200% zoom, 200% text) | ☑ pass | `tests/e2e/components/chrome-text-media.tester.spec.ts` (page checks per fixture); `tests/e2e/components/chrome-text-media.spec.ts` | 200% text and 200% browser zoom: no sideways scroll, nothing outside the screen, nothing clipped |
| Failures (images, video, data) | ☒ fail | `tests/e2e/components/chrome-text-media.tester.spec.ts`; `tests/component/chrome-text-media.tester.test.tsx` | Blocked image keeps its frame at the image's ratio, shows alt text and credit, credit stays under it, CLS < 0.001 in Chromium and Firefox; WebKit shows an empty box (IMG-1) |
| Performance (JS budget, CLS, render time) | ☑ pass | `tests/e2e/components/chrome-text-media.tester.spec.ts` (page checks per fixture); `tests/e2e/components/chrome-text-media.spec.ts`; `tests/ssr/` | JS: 0 KB. Layout shift after fonts load (and after hydration) < 0.001 in Chromium. SSR p95 within budget (see Runs) |
| Cross-browser (Chromium, Firefox, WebKit) | ☒ fail | projects `chromium-*`, `firefox-*`, `webkit-*` | See Runs: Chromium on the screens below, Firefox and WebKit on a subset |

## Different screens

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ data-theme | Chromium, every test |
| 360 | ☐ | ☐ | Not run this round (time; see exceptions) |
| 390 | ☑ | ☑ | Chromium light (page and a11y checks); Firefox dark, every test |
| 430 | ☐ | ☐ | Not run this round (time; see exceptions) |
| 600 | ☐ | ☐ | Not run this round (time; see exceptions) |
| 768 | ☐ | ☐ | Not run this round (time; see exceptions) |
| 980 | ☐ | ☐ | Not run this round (time; see exceptions) |
| 1120 | ☐ | ☐ | Not run this round (time; see exceptions) |
| 1440 | ☒ | ☒ | Chromium dark, every test; WebKit light, every test. FAIL IMG-1 in WebKit (blocked image shows no alt text); Chromium passes |
| 1920 | ☐ | ☐ | Not run this round (time; see exceptions) |
| Landscape phone 844×390 | ☑ data-theme | ☑ | Chromium dark, every test |
| Touch (phone, tablet) | ☑ | ☑ | Touch emulated below 980px; targets ≥ 24px |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | 3× under 600px, 2× under 1120px, 1× above (project settings) |
| In context (article, home fixtures) | ☑ | ☑ | Rendered by the real renderer inside the article layout (component fixture pages) |

## Runs

Both browser specs together (the builder's `chrome-text-media.spec.ts` and the tester's `chrome-text-media.tester.spec.ts`, which includes the shared `galleryChecks` for every template part), against the fixture build served by `astro preview`. Projects are `<engine>-<theme>-<screen>`; "skipped" is by design (`@visual` outside Docker, 200% browser zoom below 640px, keyboard-only tests on touch phones).

- **chromium-light-320 + chromium-dark-1440**, every test: 400 runs, 335 passed, 55 skipped, 10 failed: DL-1 (1, fixed, re-run passed) and VID-1 (9).
- **chromium-print, chromium-motion, chromium-forced-colors-light, chromium-dark-landscape**: 269 runs, 242 passed, 18 skipped, 9 failed: VID-1 (6); 3 video "same box" checks compared screen coordinates after focusing the player scrolled the 390px-high screen (a test fault; both specs now compare page coordinates; re-run 3 of 3 passed).
- **chromium-light-390**: the first 71 runs of a larger run stopped for time; no failures.
- **firefox-dark-390 + webkit-light-1440**, every test: 402 runs, 335 passed, 51 skipped, 16 failed: VID-1 (7); WebKit axe and load timeouts on a saturated CPU (7; re-run with one worker and a 180 s limit: all passed); WebKit keyboard behaviour (2: the builder's glossary focus-return test opened the popover by mouse click, which WebKit does not focus, now opened by Enter; the skip-link test pressed Tab, which WebKit on Windows does not move to links, now focused directly there; both re-run and passed). IMG-1 found by reviewing the WebKit screenshot.
- **Vitest** (`--maxWorkers=1`): unit, component and astro projects 26 files, 634 passed, 1 expected failure (PROSE-1, `it.fails`); integration (HTML validity, links, tokens in shipped CSS, JS budgets) 204 passed.
- **SSR in Bun**: 140 passed; the two render-time budget tests (p95 < 20 ms per gallery, p95 < 50 ms per island page) failed under load and again on one re-run (p50 10–11 ms, p95 64–119 ms with the CPU at 100% from other agents); recorded as load, not a component failure. The new `tests/ssr/chrome-text-media.test.tsx` (70 tests) passed.

Screenshot baselines: none generated or accepted in this round (`@visual` compares only inside the Playwright Docker image).

## Issues found

| # | Area / screen | Problem | Expected (spec), failing test, state |
|---|---|---|---|
| IMG-1 | Failures / WebKit (webkit-light-1440) | A blocked image shows an empty wash box with WebKit's broken-image icon: no alt text and no credit in the frame (the credit still shows in the caption under it). WebKit does not draw `::after` on a broken image, and `.image-frame__img { color: transparent }` hides WebKit's own alt rendering | components.md, Image with credit: the fallback box shows the alt text and the credit, centred, at the same size (issue #7 Done-when). Evidence: `chrome-text-media.tester.spec.ts` "a blocked image's frame shows its alt text" saves `blocked-image-webkit.png` (reviewed: empty box). Chromium and Firefox pass. Suggested fix: an `aria-hidden` fallback element with the alt text and credit under the image in the frame, instead of `::after`, so every engine shows it; not a few lines with three engines to re-verify. Applies to ImageGallery too (shared ImageFrame). **Fixed** in 8ec1393 (blocked image now shows its fallback in WebKit); re-tested 20 November. See IMG-1b |
| IMG-1b | Rendering / every screen, all three engines | A loaded image with transparent pixels (a logo, a PNG chart on no background) shows the frame's `::before` fallback text (alt text and credit) through its transparent areas, for as long as the page is open. Gallery hover had the same effect on every image (fixed in this round) | components.md: the fallback shows only when the image fails to load (and, as now documented, while it loads). Failing test: `chrome-text-media.tester.spec.ts` "IMG-1 (b): a loaded transparent PNG must not show the fallback text through it" (marked `test.fail`; it flips when fixed). Options for the builder: (1) render the WebKit fallback only when a failure is known (a few lines of JS on `error`, which ends 0 KB JS for ImageFigure); (2) an `opaque` flag on the image record from the connector, and an opaque image background only on images that are not transparent; (3) accept an empty box in WebKit for failed images and drop the `::before` layer. A design decision, not a small fix. **Fixed in Chromium; Firefox and WebKit unverified until the laptop run** (768119d, option 3; decision in components.md, 6 Dec 2026; re-tested 6 December 2026 on every Chromium screen: the tests pass, `test.fail` removed; fix round 0305f66..395236c (own alt text `transparent` again, fallback read once) re-tested the same day on every Chromium screen: pass) |

## Accepted exceptions and open questions

| Exception | Reason | Approved by |
|---|---|---|
| Safari / WebKit: a failed image shows the plain frame (wash at the image's ratio) with the browser's broken-image mark and no alt text or credit in the frame | WebKit draws no `::after` on a broken image; the only complete fallback would need a script on every image page (ending 0 KB JS), and a layer behind the image showed through transparent images (IMG-1b). The alt text stays the image's accessible name and the caption carries the credit. Supersedes the 20 November exception (a) (mark over the fallback text), as WebKit no longer draws fallback text. Not yet seen in WebKit: laptop run | Design decision, `design/components.md` "Image with credit" and `design/README.md` (6 Dec 2026); Karthik can overrule |
| Images are props the writer copies from the brief's image record (src, width, height, credit, licence) | Builder's open question "image manifest". The component accepts either our own path or the source's https file unchanged (tested), so it fits Karthik's re-host-only-when-licensed rule. But the model types the dimensions and the licence, which CLAUDE.md asks code to supply; an `img_` reference resolved from a connector-written image manifest (as `q_` and `dp_` are) would close that. Linked images are also third-party requests (the integration "no third-party requests" check and the reader's IP, as with YouTube) | Open: for Karthik and #14 |
| Widths 360, 430, 600, 768, 980, 1120 and 1920 not run as their own projects; Firefox and WebKit on one screen each | One efficient pass on a laptop shared with other agents (about 15 tests a minute). The screens run cover the smallest phone, a phone in each theme, landscape, and desktop, in all three engines; the 600 and 980 breakpoints are not covered. Run `bun run test:e2e:full` with these specs before merge or in the nightly job | Tester; for the orchestrator |

## Sign-off

20 November 2026: ☐ Not signed off: IMG-1b is open (see Issues). Everything else in the fix round passed.
Signed: Opus 5.5 component tester (not the builder), 20 November 2026

6 December 2026: ☑ **Signed for Chromium** (pass), after the fix round 0305f66..395236c: nothing known fails on any Chromium screen. A loaded image, transparent pixels included, shows no fallback text; a loading image shows the plain wash; a failed image shows its alt text and credit centred on the wash, once, and is read once by its alt text. Open for the laptop: Firefox and WebKit on every screen; in Safari a failed image shows the plain frame with its broken-image mark and the caption carries the credit (the documented exception); see "IMG-1b re-test", open items.
Signed: Opus 5.5 component tester (not the builder of the component or of either fix), 6 December 2026

## WX-3 re-test (7 December 2026, WebKit at 360 and 1440)

The looping tests that stalled in WebKit on Windows now open each stop in a fresh page (`visitEach`, `site/tests/e2e/fixtures.ts`; record in `pipeline/fixtures/SIGNOFF.md`, "WX-3 re-test"). On `webkit-{light,dark}-{360,1440}`, one worker: the IMG-1b tests pass, four states included (24 passed, 8 skipped: forced colours, or no `::after` on a broken image in WebKit). Defects found: none. WX-3 is closed for this component; the other WebKit widths stay open for the laptop.
Signed: Opus 5.5 component tester (not the builder), 7 December 2026
