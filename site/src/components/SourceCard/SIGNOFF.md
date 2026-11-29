# SourceCard — test sign-off

Status: **signed off**

Tester: Opus 5.5 component tester (not the builder) · Builder: Opus 5.5 component builder (issue #11, extension set) · Date: 29 November 2026
Branch / commit: `phase-4/site/extension-set` (PR #107). First round at 4e25bd6 (28 November, SC-1 found); the fix at
0774ba5; this re-test, its tests and this sign-off in the commit after it.

Scope: the full procedure. Chromium at every width, light and dark, both landscapes, print, motion and forced colours
light and dark. Firefox and WebKit: a smoke subset at 360 this round (Firefox is very slow on this laptop); the whole
matrix ran in both on 28 November at 4e25bd6 with nothing failing on a SourceCard page, and the SC-1 fix changed only
the Markdown, not the HTML or CSS. Every axe and token test also switches to the other theme by `data-theme` inside the
test, so both themes are checked at every width. One Playwright worker throughout.

## All areas

| Area | Result | Tests | Notes |
|---|---|---|---|
| Rendering | ☑ pass | `tests/unit/extension-set.tester.test.ts` "SourceCard"; `tests/component/extension-set.test.tsx` (builder) | Every source type (filing, dataset, press release, statement, report, paper, preprint, news, other), primary and context; badges as in the sources panel; title link with the external-link icon (`aria-hidden`), same tab; meta "Type, Publisher, published D Month YYYY" |
| Data | ☑ pass | same file: "every word it shows comes from the source record", "an unknown source says No data", "cites its source", "a card alone is enough" | Every word from `sources.json`; an unknown `src_` says No data, links nothing, is reported (`unknown-source`) and is not listed; showing the card cites the source, listed once in the sources panel even when a value on the page cites it too |
| Content edge cases | ☑ pass | `extension-set.tester.spec.ts` "a long unbroken title wraps inside the card on every screen", "nothing clipped, outside the screen, overlapping or under 12px"; `edge-cases` fixture | Long unbroken title, preprint (two badges), context source, missing source |
| Formatting | ☑ pass | "dates are day month year with no comma …"; SC-1 tests (below) | 22 October 2024, 1 February 2025; no date written when the record has none; Markdown meta sentence ends with exactly one stop |
| Server rendering | ☑ pass | `extension-set.spec.ts` "SourceCard and Steps ship no JavaScript" (builder); tester "JavaScript only for chart islands" | Complete static HTML; no script on the SourceCard pages; 0 KB JS |
| Design-system compliance | ☑ pass | "SourceCard › in the tokens of this theme, by system setting and by data-theme" | 1px ink rule on top; title Literata 600 headline-s; meta Fira `type.label`, ink-2; no background, radius or shadow; both themes |
| Accessibility | ☑ pass | axe in both themes on every screen; "the accessibility tree: badges, a link named by the title, the meta line"; "the title is one link … visible focus ring" | axe: zero violations; one link named by the title; visible focus ring; targets ≥ 24px. Screen readers checked by hand: none (no NVDA, VoiceOver or TalkBack on this machine) |
| Interaction | ☑ pass | "the title is one link …" (keyboard focus) | The link is the only interactive part |
| Themes (light, dark ×2, forced colours, print) | ☑ pass | token, forced-colours and print tests | Forced colours: rule and text kept, axe clean; print: every word and the rule print |
| Motion | ☑ pass | "nothing animates under reduced motion"; "nothing animates on load" (@motion) | No animation |
| Zoom (200% zoom, 200% text) | ☑ pass | "reflows at 200% text and 200% zoom" | No lost content, no sideways scroll |
| Failures (images, video, data) | ☑ pass | "still reads with the web fonts blocked"; unknown-source test | No images or video; missing source says No data |
| Performance (JS budget, CLS, render time) | ☑ pass | "JavaScript only for chart islands; no layout shift once fonts are in"; `tests/ssr` | 0 KB JS; shift after fonts < 0.001 |
| Cross-browser (Chromium, Firefox, WebKit) | ☑ pass | Chromium matrix; Firefox and WebKit smoke at 360 | See Runs |

## Different screens

| Width | Light | Dark | Notes |
|---|---|---|---|
| 320 | ☑ | ☑ | |
| 360 | ☑ | ☑ | Firefox light, WebKit dark too |
| 390 | ☑ | ☑ | |
| 430 | ☑ | ☑ | |
| 600 | ☑ | ☑ | |
| 768 | ☑ | ☑ | |
| 980 | ☑ | ☑ | |
| 1120 | ☑ | ☑ | |
| 1440 | ☑ | ☑ | |
| 1920 | ☑ | ☑ | |
| Landscape phone 844×390 | ☑ | ☑ | |
| Touch (phone, tablet) | ☑ | ☑ | Touch emulated below 980px; targets ≥ 24px |
| Scale factors 1× / 2× / 3× | ☑ | ☑ | 3× phones, 2× tablets and small laptops, 1× desktops |
| In context (article, home fixtures) | ☑ | ☑ | `Steps/in-context`: the card in an explainer body between prose and steps, left edge on the prose measure, ≥ 16px from its neighbours, axe-clean; its source is in the sources panel. No home fixture uses it (a card belongs in a page body) |

## Runs (29 November 2026, at 0774ba5 plus the tester's tests)

Laptop shared with another agent's Rust build; one Playwright worker; `extension-set.tester.spec.ts` and the builder's
`extension-set.spec.ts`, Steps' own tests left out (signed off 28 November), `Steps/in-context` kept for context.

- **Chromium**, every width light and dark, both landscapes, print, motion, forced colours light and dark: 1,094 runs,
  946 passed, 148 skipped (by design: `@visual` outside Docker, 200% zoom below 640px, keyboard tests on touch phones),
  0 failed. First slice (light 360) before it: 40 passed, 10 skipped.
- **Firefox** light 360 and **WebKit** dark 360, smoke subset (SourceCard tokens, link and focus, accessibility tree;
  `SourceCard/default` clipping and axe; every LineChart notes test; `LineChart/notes` clipping and 200% text): 34 runs,
  30 passed, 4 skipped (keyboard on a touch phone, 200% zoom below 640px), 0 failed.
- **Skipped this round:** the other Firefox and WebKit widths, landscape, print and motion. They ran on 28 November at
  4e25bd6 with no SourceCard failure, and nothing in the HTML or CSS has changed since.
- **Vitest** (`--maxWorkers=1`), whole suite: 2,886 tests in 67 files, 2,885 passed; the 1 failure was the
  `LineChart/notes` Markdown snapshot, changed on purpose by the tester's new fixture charts and updated. Tester unit file
  after the lint fixes: 46 of 46.
- **SSR in Bun** (`bun test tests/ssr`): 184 passed, 0 failed. `bun run typecheck`: 0 errors; `bun run lint`: no
  errors; `bun run validate`: OK.

## Issues found

| # | Area / screen | Problem | Fix, test |
|---|---|---|---|
| SC-1 | Formatting (Markdown) / every screen (not visual) | The Markdown meta sentence ended "Apple Inc.." when the publisher ends in a full stop and the record has no date | Fixed at 0774ba5: `spec.ts` closes the sentence with the shared `sentence()` from `renderer/markdown.ts`, as the sources list does. Tests: tester "Markdown: one full stop … (SC-1)" and the re-test table "Markdown meta sentence for publisher …" (Apple Inc. with and without a date, "Yahoo!", "Who? Ltd", trailing spaces, a plain name); builder's "ends its Markdown sentence with one full stop" in `extension-set.test.tsx`. **Closed** |

## Accepted exceptions and open questions

| Exception | Reason | Approved by |
|---|---|---|
| A preprint shows a Preprint badge and the type "Preprint" | The same as the sources panel, so the two read alike; tested ("a preprint shows its Preprint badge and its type") | Tester (consistency with the sources panel) |
| The missing state's Markdown is "No data" with no full stop | The shared missing text every component writes | Tester (shared rule) |

## Screenshots

Compared in the Playwright Docker image at this commit (`bun scripts/visual.ts … --update-snapshots=missing`,
Chromium light and dark 360 and 1440, light 768 and 980): `SourceCard/default`, `SourceCard/edge-cases` and
`Steps/in-context` match the baselines made on 28 November (reason recorded in `Steps/SIGNOFF.md`); no SourceCard
baseline changed.

## Test files

- `site/tests/unit/extension-set.tester.test.ts` (tester): the "SourceCard" describe, including the SC-1 re-test table
- `site/tests/e2e/components/extension-set.tester.spec.ts` (tester): every fixture page on every screen, tokens, link
  and focus, accessibility tree, long title, sources panel, in context, screenshots
- `site/tests/component/extension-set.test.tsx`, `site/tests/e2e/components/extension-set.spec.ts` (builder)

## Sign-off

☑ Every area and every screen above is passed or explained.
Signed (pass): Opus 5.5 component tester, 29 November 2026
