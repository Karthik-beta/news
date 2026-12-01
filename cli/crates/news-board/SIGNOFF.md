# Board redesign (#133) and fonts (#134): test sign-off

Tester: Opus 5.5 component tester (did not build either PR) · Date: 1 Dec 2026
Branch tested: `phase-6/board-fonts` at 85d3a5f merged with `phase-6/board-redesign` (Board code identical to f3bf415, where this file was committed), debug build of `news.exe`, Windows 11, one 1920×1080 display at 100% (96 dpi).

**Result: FAIL.** One blocker and five majors below, each with a test in `tests/signoff_defects.rs` (marked `#[ignore]` until fixed; run them with `cargo test -p news-board --test signoff_defects -- --include-ignored`). The layout, banner states, fonts and both themes are otherwise right.

## How it was tested

- `cargo clippy -p news-board --all-targets -- -D warnings`: clean. `cargo test -p news-board`: 41 passed, 0 failed (before the sign-off tests were added). `tests/signoff_defects.rs`: 1 passes (a focused text box gets the ring), 6 fail with `--include-ignored`, one per defect below.
- **Live**: `news board` (debug build) against the real Bureau service, read-only. The service reported the same build, so action buttons were live; only navigation, row selection, Copy, the theme picker, Tab and resizing were used. Screens were opened by keyboard (Tab, then Space on a nav item, the focused item checked by screenshot first) and with `--open run:<id>` / `--open docker:`. Synthetic mouse clicks (SendInput and posted `WM_LBUTTONDOWN`) did not reach the winit window from the test session; keyboard input did.
- **Fixture data**: Board has no demo mode, so a throwaway harness (`examples/board_fixture.rs`, not committed) ran the real `ui::show` over fixture status (a gate with a nested preview, tables and a 150-character URL; running, stalled, paused, queued and failed runs; Huddle's form; Start a run with the heavy-slot offer and a refusal; every banner state; Settings, Docker up and unreachable, Labelling judge and pairs) with a connector that never opens the Hotline. Nothing was sent to the service.
- Window widths 700, 900, 1100 (the default), 1280 and 1920, light and dark; egui zoom to 150% (Ctrl+=). Screenshots by `CopyFromScreen` over the client area, kept outside git.

## Areas

| Area | Result | Notes |
|---|---|---|
| Layout B: top bar, two panes, inbox order | pass with defects | Wordmark, four screens, theme picker and status line present; inbox 38% (≥ `layout.rail`), groups in attention order, empty groups dropped, one quiet line when all are empty; selected row on `wash`; Needs you rows carry the 2px crimson rule and the group says "Needs you". Fails at narrow widths: M1, M2 |
| Right pane: gate | pass with defects | Heading, meta line, hash in source size, preview as rows with indented nesting and record lists as tables, Show raw, note, Approve / Request changes / Reject in neutral controls. Clipped below ~1190px (M1); minor content nits m4 |
| Right pane: run | pass with defects | Step line, 2px ink-on-hairline progress rule, Pause/Cancel, steps with status, failure reason under the failed step with Copy, Copy details, Wrap. Refusal shows next to Pause/Cancel in error crimson with Copy and Dismiss. Copy does not reach Windows (B1); "Stalled" and "Failed" lines are not bold (M3) |
| Start a run | pass | Every preset with one line, "due" and "heavy" in words, the form, Start, the heavy-slot offer and the refusal under Start |
| Banner and states | pass | Connecting; stopped (Start service + last error + Copy); starting (no Start); running but unreachable (reason, retry line, Copy, no Start); not installed; other build (actions disabled). Status line matches each. Start service only when stopped, confirmed in every state |
| Answers next to controls | pass | Refusal under the control that sent it; the bottom bar shows only the status line or "Working…" |
| Fonts (#134) | pass | Literata 700 renders for the wordmark and headings, Fira Sans 400 for everything else, in both themes and at 150% zoom; digits are one width (unit test `fonts_load_…` asserts every digit's advance). Literata 400 is loaded but unused (m5) |
| Design-system compliance | fail | No shadows; radius 0 on content and 5px on controls; 2px ink section rules and hairlines. But the current screen sits in a filled blue box besides its crimson underline (M5), and "bold ink" text is not bold (M3). Crimson otherwise only on the wordmark, nav underline, Needs you rule and errors |
| Accessibility | fail | Focus ring is not the 2px `color.focus` ring on buttons, nav items, the theme picker and checkboxes (M4); dark current-nav text 4.05:1 (M5). Text contrast otherwise ≥ 4.17:1 (ink-3 on the pressed-control fill) and ≥ 4.6:1 on paper and wash; every target ≥ 24px; Tab order follows reading order; inbox rows show the focus ring and carry an accessible label with "Needs you". Narrator not checked |
| Themes | pass | Light and dark from tokens, Follow Windows (dark here) and the manual override switch live; dark is not an inversion |
| Zoom | pass with defect | Ctrl+= scales everything; at 150% the run pane overflows (M1) |
| Copy | fail | B1 |

## Screens

| Width | Light | Dark | Notes |
|---|---|---|---|
| 700 | fail | fail | Theme picker drawn over Docker and Labelling (M2); right pane and other screens cut off (M1) |
| 900 | fail | fail | Gate table loses Page id and Tier; Docker's Start/Stop off-screen; Labelling intro cut (M1) |
| 1100 (default window) | fail | fail | Right pane rules and long lines run ~46px past the window; Docker buttons off-screen (M1) |
| 1280 | pass | pass | |
| 1920 | pass | pass | Status line touches the right edge (m1) |

## Issues found

| # | Severity | Where | Problem | Expected | Test |
|---|---|---|---|---|---|
| B1 | blocker | `cli/Cargo.toml:72` | eframe is built with `default-features = false` and without `clipboard`, so egui keeps its own in-app clipboard: every Copy (errors, banner, refusals, Copy details; `ui.rs:226`, `ui.rs:784`) puts nothing on the Windows clipboard. Repro: live Board, `--open run:r_baecb87e`, Tab to the failed step's Copy, Space: `Get-Clipboard` unchanged | Copy puts the full text on the Windows clipboard (layout.md, "with Copy") | `eframe_is_built_with_the_os_clipboard` |
| M1 | major | `ui.rs:55`, `ui.rs:65` | `ui.set_max_width(ARTICLE)` / `(CONTAINER)` widens the inner UI to 720 / 1120 even when the panel is narrower (egui does not clamp), so content runs past the window below ~1190px (Runs) and ~1136px (other screens), including the default 1100×780 window: hidden gate table columns, cut headings and URLs, off-screen Copy details and Docker Start/Stop. The Runs case is new in #133; the other screens had it on `main` | At most article / container wide, never wider than the window: `set_max_width(ARTICLE.min(ui.available_width()))` | `nothing_is_painted_past_the_window_at_900_and_1100` |
| M2 | major | `ui.rs:115` | The right-to-left group (status line, theme picker) is laid out over the nav when the bar is too narrow: at 700px the picker covers Docker and Labelling, so they cannot be clicked | Nav stays visible and clickable; the status line shortens or wraps | screenshot `live-runs-700-dark.png` |
| M3 | major | `ui.rs` (25 uses of `.strong()`), `theme.rs:125-135` | `RichText::strong()` only recolours to `widgets.active.fg_stroke`, which Board sets to ink, the body colour; egui has no bold. Inbox run names, group headings, "Stalled…", "Failed: …", refused commands, Docker trouble and the banner heading all look like body text | "Written in bold ink" (layout.md, Board): use `theme::sans_semibold` / `sans_medium`, already loaded | `strong_text_differs_from_body_text` |
| M4 | major | `theme.rs:122-134` | A focused button, nav item, ComboBox or checkbox draws egui's `active` visuals (rule fill, 1px ink), not the focus ring; only inbox rows (`ui.rs:480`) and text boxes get the 2px `color.focus` ring | 2px solid `color.focus` on every interactive element (accessibility.md) | `a_focused_button_shows_the_2px_focus_ring_in_both_themes`, `a_focused_nav_item_shows_the_2px_focus_ring` |
| M5 | major | `ui.rs:96` (also `ui.rs:962`, `ui.rs:1047`) | The current screen is a `selectable_label(true, …)`: a filled `color.selection` box with text in `color.focus`, besides the crimson underline. In dark that text is 4.05:1 (#8FC0EA on #085491), below 4.5:1 | Current screen = crimson underline only, text in ink (layout.md, components.md current nav) | `the_current_nav_item_has_no_filled_box` |
| m1 | minor | `ui.rs:76-135` | The top bar has no right inset (the status line touches the window edge at 1280 and 1920) and an 8px left inset where the panes use 16px | Same gutter as the panes | screenshot |
| m2 | minor | `ui.rs:1036`, `ui.rs:1074`, `ui.rs:1095`, `app.rs:108` | Backticks show literally ("\`news eval draft\`") | Plain words, or the command in the interface face | screenshot |
| m3 | minor | `ui.rs:947` | "2 pairwise questions Round 1, shows hash …": no full stop before Round | "… questions. Round 1 …" | screenshot |
| m4 | minor | `logic.rs:411-420` | In a mixed list only the non-plain items are numbered ("2" with no "1"); object keys show in alphabetical order (serde_json without `preserve_order`), not the order the service sent | Number every item or none; source order | screenshot |
| m5 | minor | `theme.rs:177` | Literata 400 (`serif_regular`) is loaded and never used; reading text (labelling item, summaries) is Fira | Use it for reading text, or drop it (the 1 Dec decision row names it) | — |
| m6 | minor, on `main` | `ui.rs:1225` | Opening Settings puts every schedule into `edits`, so "Save 1 change(s)" and Discard are enabled with nothing changed | Count only changed values | screenshot |

## Accepted exceptions

| Exception | Reason |
|---|---|
| No pixel baselines committed | Board is egui; the draw test proves every screen draws in both themes without panicking, and this sign-off's screenshots are the visual record |
| Mouse-driven checks done by keyboard | Synthetic mouse input did not reach the window from the test session |
| Narrator not run | Not available to the tester; accesskit is on and inbox rows carry labels |
| Cross-browser, server rendering, JS budget, print | Not applicable to a desktop app |

## Sign-off

Not signed off: B1 and M1–M5 need fixing, then the affected screens re-run (700, 900, 1100 in both themes; Copy live; Tab focus). Minor items can go in the same fix round or later.
Signed: Opus 5.5 component tester, 1 Dec 2026
