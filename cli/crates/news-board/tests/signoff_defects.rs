//! Tester's sign-off checks (1 Dec 2026) for Board's design rules that the draw tests do not assert.
//! Tests marked `#[ignore]` fail today; each names its defect in SIGNOFF.md. Run them with
//! `cargo test -p news-board --test signoff_defects -- --include-ignored`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use egui::epaint::{RectShape, Shape};
use egui::{Color32, Context, RawInput, Theme};
use news_board::theme::{self, Preference};

fn c(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<RectShape> {
    fn walk(s: &Shape, out: &mut Vec<RectShape>) {
        match s {
            Shape::Rect(r) => out.push(r.clone()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for cs in shapes {
        walk(&cs.shape, &mut out);
    }
    out
}

/// Draws one frame with a focused widget made by `add`, and returns the rectangles painted.
fn focused(
    theme_pref: Preference,
    add: impl Fn(&mut egui::Ui) -> egui::Response,
) -> Vec<RectShape> {
    let ctx = Context::default();
    theme::install(&ctx, theme_pref);
    let mut id = None;
    let mut out = ctx.run_ui(RawInput::default(), |ui| id = Some(add(ui).id));
    out.textures_delta.clear();
    ctx.memory_mut(|m| m.request_focus(id.unwrap()));
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        add(ui);
    });
    out.textures_delta.clear();
    rects(&out.shapes)
}

fn has_focus_ring(rs: &[RectShape], focus: Color32) -> bool {
    rs.iter()
        .any(|r| r.stroke.color == focus && r.stroke.width >= theme::border::FOCUS)
}

/// design/accessibility.md: "Focus ring: 2px solid color.focus ... on every interactive element."
#[test]
#[ignore = "M4: egui draws a focused Button with the `active` visuals (rule fill, 1px ink), not the 2px focus ring"]
fn a_focused_button_shows_the_2px_focus_ring_in_both_themes() {
    for (pref, p) in [
        (Preference::Light, &theme::LIGHT),
        (Preference::Dark, &theme::DARK),
    ] {
        let rs = focused(pref, |ui| ui.button("Copy"));
        assert!(
            has_focus_ring(&rs, c(p.focus)),
            "{pref:?}: no 2px focus ring on a focused button: {rs:?}"
        );
    }
}

#[test]
#[ignore = "M4: the same for the nav's selectable labels and the theme ComboBox"]
fn a_focused_nav_item_shows_the_2px_focus_ring() {
    for (pref, p) in [
        (Preference::Light, &theme::LIGHT),
        (Preference::Dark, &theme::DARK),
    ] {
        let rs = focused(pref, |ui| ui.selectable_label(false, "Settings"));
        assert!(
            has_focus_ring(&rs, c(p.focus)),
            "{pref:?}: no focus ring on a nav item"
        );
    }
}

/// Passes: a focused text box does get the ring (egui uses `selection.stroke` for it).
#[test]
fn a_focused_text_box_shows_the_2px_focus_ring() {
    for (pref, p) in [
        (Preference::Light, &theme::LIGHT),
        (Preference::Dark, &theme::DARK),
    ] {
        let rs = focused(pref, |ui| {
            let mut s = String::from("note");
            ui.text_edit_singleline(&mut s)
        });
        assert!(
            has_focus_ring(&rs, c(p.focus)),
            "{pref:?}: no focus ring on a text box"
        );
    }
}

/// design/layout.md (Board): "stalled runs, refusals and Docker trouble are written in bold ink"; the
/// inbox row has "the run in bold". Board writes them with `RichText::strong()`, which in egui only
/// changes the colour to `widgets.active.fg_stroke`; Board sets that to ink, the same as body text,
/// and egui has no bold. So "strong" text is drawn exactly like body text.
#[test]
#[ignore = "M3: RichText::strong() is identical to body text (same face, same ink); nothing is bold"]
fn strong_text_differs_from_body_text() {
    for t in [Theme::Light, Theme::Dark] {
        let v = theme::visuals(t);
        assert_ne!(
            v.strong_text_color(),
            v.text_color(),
            "{t:?}: strong() draws in the body colour, and egui has no bold weight to fall back on"
        );
    }
}

/// design/layout.md (Board): crimson only on the wordmark, the current-screen underline, the Needs you
/// rule and form errors. The current nav item is a `selectable_label(true, ..)`, which egui fills
/// with `selection.bg_fill` (a blue box behind "Runs"), in addition to the crimson underline.
#[test]
#[ignore = "M5: the current nav item sits in a filled selection box (no boxes; current nav is the underline)"]
fn the_current_nav_item_has_no_filled_box() {
    for (pref, p) in [
        (Preference::Light, &theme::LIGHT),
        (Preference::Dark, &theme::DARK),
    ] {
        let ctx = Context::default();
        theme::install(&ctx, pref);
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let _ = ui.selectable_label(true, "Runs");
        });
        out.textures_delta.clear();
        let filled = rects(&out.shapes)
            .into_iter()
            .any(|r| r.fill == c(p.selection));
        assert!(
            !filled,
            "{pref:?}: the current nav item is filled with color.selection"
        );
    }
}

/// Copy (errors, the banner, refusals, run details) calls `ctx.copy_text`. eframe reaches the Windows
/// clipboard only with its `clipboard` feature; without it egui-winit keeps a clipboard inside the
/// app and Copy puts nothing where Karthik can paste it (seen live: Get-Clipboard unchanged).
#[test]
#[ignore = "B1: eframe is built without the `clipboard` feature (cli/Cargo.toml), so Copy never reaches Windows"]
fn eframe_is_built_with_the_os_clipboard() {
    let toml = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"),
    )
    .unwrap();
    let line = toml
        .lines()
        .find(|l| l.trim_start().starts_with("eframe ="))
        .expect("eframe in the workspace dependencies");
    let default_off = line.contains("default-features = false");
    assert!(
        !default_off || line.contains("\"clipboard\""),
        "eframe without the clipboard feature: {line}"
    );
}

struct Never;
impl news_board::link::Connect for Never {
    fn connect(&self) -> news_hotline::BoxFut<'_, Result<news_board::link::BoxStream, String>> {
        Box::pin(async { Err("test: no Hotline".to_owned()) })
    }
}
struct NoStore;
impl news_board::secrets::Store for NoStore {
    fn write(&self, _: &str, _: &str) -> std::io::Result<()> {
        Ok(())
    }
    fn exists(&self, _: &str) -> bool {
        false
    }
    fn delete(&self, _: &str) -> std::io::Result<()> {
        Ok(())
    }
}

/// The rightmost x of anything Board paints in a `width`-wide window, on `screen`.
fn widest(width: f32, setup: impl Fn(&mut news_board::app::Board)) -> f32 {
    use news_board::app::{Board, Conn};
    let ctx = Context::default();
    theme::install(&ctx, Preference::Light);
    let mut b = Board::new(
        news_board::link::Link::spawn(std::sync::Arc::new(Never), || {}),
        Box::new(NoStore),
    );
    b.conn = Conn::Online {
        build_ok: true,
        ping: serde_json::json!({"state": "up"}),
    };
    setup(&mut b);
    let input = || RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, 800.0),
        )),
        ..Default::default()
    };
    let mut max = 0.0_f32;
    for _ in 0..3 {
        let mut out = ctx.run_ui(input(), |ui| news_board::ui::show(&mut b, ui));
        out.textures_delta.clear();
        max = out
            .shapes
            .iter()
            .filter(|s| s.clip_rect.is_positive())
            .map(|s| s.shape.visual_bounding_rect().max.x)
            .filter(|x| x.is_finite())
            .fold(0.0, f32::max);
    }
    max
}

/// design/layout.md (Board): the right pane is "at most layout.article wide"; Settings, Docker and
/// Labelling are at most layout.container. `ui.set_max_width(ARTICLE | CONTAINER)` widens the pane
/// to 720 / 1120 when the window is narrower, so rules, text and right-aligned buttons run off it.
#[test]
#[ignore = "M1: Runs' right pane and the other screens overflow windows narrower than ~1190 / ~1136 px"]
fn nothing_is_painted_past_the_window_at_900_and_1100() {
    for width in [900.0, 1100.0] {
        let run = widest(width, |b| {
            b.status = serde_json::json!({"waiting": [], "running": [], "queued": [],
                "problems": {"failed_runs": [{"short_id": "r_9", "preset": "edition", "status": "failed",
                    "finished_at": "2026-11-30T10:00:00Z", "reason": "no source is enabled"}]}});
            b.select_run("r_9");
            b.detail = Some(
                serde_json::json!({"run": {"short_id": "r_9", "preset": "edition"},
                "text": "Edition r_9 failed: preflight blockers: no source is enabled. Steps done 0 of 11.",
                "wrap": null, "steps": [{"seq": 1, "title": "Preflight", "status": "failed", "summary": null}]}),
            );
        });
        assert!(run <= width + 1.0, "Runs at {width}: painted to x = {run}");
        let docker = widest(width, |b| {
            b.screen = news_board::args::Screen::Docker;
            b.docker = serde_json::json!({"engine": {"reachable": true}, "containers": [
                {"name": "news-postgres", "managed": true, "state": "running", "health": "healthy"}]});
        });
        assert!(
            docker <= width + 1.0,
            "Docker at {width}: painted to x = {docker}"
        );
    }
}
