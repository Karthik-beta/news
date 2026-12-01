//! Board's window: the top bar, the offline banner and the screens of Bureau §8.1. It draws `Board`'s
//! state and calls its methods; all colours and sizes come from `theme`. Structure is rules and
//! spacing, not boxes: a 2 px ink rule opens each section, hairlines separate rows. Runs is two panes
//! (design/layout.md, "Board"): an inbox in attention order on the left, the selected item on the right.

use crate::app::{Banner, Board, Conn, Feedback, LabelMode, status_line};
use crate::args::Screen;
use crate::logic::{
    self, FormOpen, Group, Pick, PreviewRow, READING_ROWS, local_time, progress_text, short_sha,
};
use crate::theme::{self, Preference, Tones, border, layout, size, space};
use egui::{Align, Button, Layout, RichText, ScrollArea, TextEdit, Ui};
use serde_json::{Value, json};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn tones(ui: &Ui) -> Tones {
    theme::tones(ui.ctx().theme())
}

/// The state of the whole window for one frame.
pub fn show(b: &mut Board, ui: &mut Ui) {
    // Every bar and pane keeps the same 16 px gutter at its sides.
    let bar = egui::Frame::side_top_panel(ui.style())
        .inner_margin(egui::Margin::symmetric(space::S5 as i8, 0));
    egui::Panel::top("nav").frame(bar).show(ui, |ui| nav(b, ui));
    if let Some(banner) = Banner::of(&b.conn) {
        egui::Panel::top("banner")
            .frame(bar)
            .show(ui, |ui| banner_ui(b, ui, &banner));
    }
    egui::Panel::bottom("feedback")
        .frame(bar)
        .show_separator_line(true)
        .show(ui, |ui| feedback(b, ui));
    let pane = egui::Frame::central_panel(ui.style())
        .inner_margin(egui::Margin::symmetric(space::S5 as i8, space::S3 as i8));
    if b.screen == Screen::Runs {
        let side = egui::Frame::side_top_panel(ui.style())
            .inner_margin(egui::Margin::symmetric(space::S5 as i8, space::S3 as i8));
        // 38% of the window, at least the rail's width, and never more than half of it.
        let w = ui.available_width();
        let width = (w * 0.38).max(layout::RAIL).min(w * 0.5);
        egui::Panel::left("inbox")
            .resizable(false)
            .exact_size(width)
            .frame(side)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("inbox")
                    .auto_shrink([false, false])
                    .show(ui, |ui| inbox(b, ui));
            });
        egui::CentralPanel::default().frame(pane).show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("pane")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // At most the article measure, never wider than the pane.
                    ui.set_max_width(layout::ARTICLE.min(ui.available_width()));
                    pane_ui(b, ui);
                });
        });
        return;
    }
    egui::CentralPanel::default().frame(pane).show(ui, |ui| {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(layout::CONTAINER.min(ui.available_width()));
                match b.screen {
                    Screen::Settings => settings(b, ui),
                    Screen::Docker => docker(b, ui),
                    Screen::Labels => labelling(b, ui),
                    Screen::Runs => {}
                }
            });
    });
}

fn nav(b: &mut Board, ui: &mut Ui) {
    let t = tones(ui);
    ui.add_space(space::S3);
    let (picker_here, status_here) = ui
        .horizontal(|ui| {
            // The wordmark is Board's one use of crimson as the brand.
            ui.label(
                RichText::new("News Board")
                    .font(theme::serif(size::HEADLINE_S))
                    .color(t.brand),
            );
            ui.add_space(space::S7);
            for (screen, label) in [
                (Screen::Runs, "Runs"),
                (Screen::Settings, "Settings"),
                (Screen::Docker, "Docker"),
                (Screen::Labels, "Labelling"),
            ] {
                // The current screen is underlined in crimson (design/components.md, "current nav").
                let r = tab(ui, b.screen == screen, label, t.brand);
                if r.clicked() {
                    b.screen = screen;
                    if screen == Screen::Docker && b.online() {
                        b.refresh_docker();
                    }
                    if screen == Screen::Labels {
                        b.refresh_labels();
                    }
                }
            }
            // The theme picker and the status take only the width the nav leaves; what does not fit
            // goes to a second line rather than over the nav.
            let room = ui.available_width();
            let (picker, status) = (picker_width(ui), text_width(ui, status_text(b, &t)));
            let gap = space::S5;
            let picker_here = room >= picker + gap;
            let status_here = room >= picker + status + 2.0 * gap;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if status_here {
                    ui.label(status_text(b, &t));
                    ui.add_space(gap);
                }
                if picker_here {
                    theme_picker(b, ui, picker);
                }
            });
            (picker_here, status_here)
        })
        .inner;
    if !picker_here || !status_here {
        ui.horizontal_wrapped(|ui| {
            if !picker_here {
                let w = picker_width(ui);
                theme_picker(b, ui, w);
            }
            if !status_here {
                ui.label(status_text(b, &t));
            }
        });
    }
    ui.add_space(space::S2);
}

fn status_text(b: &Board, t: &Tones) -> RichText {
    RichText::new(status_line(&b.conn, &b.docker))
        .size(size::LABEL)
        .color(t.ink_2)
}

/// The width `text` takes on one line.
fn text_width(ui: &Ui, text: RichText) -> f32 {
    egui::WidgetText::from(text)
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
}

/// The theme picker's width: its longest choice, the arrow and the button's padding.
fn picker_width(ui: &Ui) -> f32 {
    text_width(ui, RichText::new(Preference::System.label()))
        + ui.spacing().icon_width
        + ui.spacing().icon_spacing
        + 2.0 * ui.spacing().button_padding.x
}

fn theme_picker(b: &mut Board, ui: &mut Ui, width: f32) {
    let before = b.pref;
    egui::ComboBox::from_id_salt("theme")
        .width(width)
        .selected_text(b.pref.label())
        .show_ui(ui, |ui| {
            for p in [Preference::System, Preference::Light, Preference::Dark] {
                ui.selectable_value(&mut b.pref, p, p.label());
            }
        });
    if b.pref != before {
        theme::install(ui.ctx(), b.pref);
    }
}

/// One of a row of choices (the screens, label modes, Huddle answers): plain text, the chosen one
/// underlined 2 px in `mark`, never a filled box; the frame shows only on hover and as the focus ring.
fn tab(ui: &mut Ui, on: bool, label: &str, mark: egui::Color32) -> egui::Response {
    let r = ui.selectable_label(false, label);
    if on {
        ui.painter().hline(
            r.rect.x_range(),
            r.rect.bottom() + 1.0,
            egui::Stroke::new(border::FOCUS, mark),
        );
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    r
}

/// Whether `f` is drawn next to what it is about on the screen as it is now; then the bottom bar does
/// not repeat it.
fn shown_inline(b: &Board, f: &Feedback) -> bool {
    match f.about.as_deref() {
        Some("banner") => Banner::of(&b.conn).is_some(),
        Some("start") => b.screen == Screen::Runs && b.start_open,
        Some(a) => {
            b.screen == Screen::Runs
                && !b.start_open
                && a.strip_prefix("run:") == b.selected_run.as_deref()
        }
        None => false,
    }
}

fn feedback(b: &mut Board, ui: &mut Ui) {
    let t = tones(ui);
    ui.add_space(space::S2);
    let f = b.feedback.clone().filter(|f| !shown_inline(b, f));
    ui.horizontal(|ui| match f {
        Some(f) => {
            let c = if f.ok { t.ink_2 } else { t.error };
            ui.label(RichText::new(&f.text).color(c));
            if !f.ok {
                copy_button(ui, &f.text);
            }
            if ui.button("Dismiss").clicked() {
                b.feedback = None;
            }
        }
        None => {
            let line = if b.in_flight > 0 {
                "Working…"
            } else {
                // The status board's own text starts with its first line; the panes show the rest.
                s(&b.status, "text").lines().next().unwrap_or_default()
            };
            ui.label(RichText::new(line).color(t.ink_3).size(size::SOURCE));
        }
    });
    ui.add_space(space::S2);
}

/// The answer to what Karthik did here (`about` is [`Feedback::about`]), next to the control he used.
/// A refusal is a form error: crimson, in words, with Copy.
fn answer(b: &mut Board, ui: &mut Ui, about: &str) {
    let Some(f) = b
        .feedback
        .clone()
        .filter(|f| f.about.as_deref() == Some(about))
    else {
        return;
    };
    let t = tones(ui);
    ui.horizontal_wrapped(|ui| {
        let c = if f.ok { t.ink_2 } else { t.error };
        ui.label(RichText::new(&f.text).color(c));
        if !f.ok {
            copy_button(ui, &f.text);
        }
        if ui.button("Dismiss").clicked() {
            b.feedback = None;
        }
    });
}

/// The line above every screen while Board cannot act: one state, said once (`Banner`).
fn banner_ui(b: &mut Board, ui: &mut Ui, banner: &Banner) {
    let t = tones(ui);
    let (head, lines) = banner.lines();
    ui.add_space(space::S3);
    ui.horizontal_wrapped(|ui| {
        ui.label(strong(&head).size(size::BODY_S));
        if banner.offers_start() && ui.button("Start service").clicked() {
            b.start_service();
        }
        if !lines.is_empty() {
            copy_button(ui, &format!("{head}\n{}", lines.join("\n")));
        }
    });
    for l in &lines {
        ui.label(RichText::new(l).color(t.ink_2));
    }
    answer(b, ui, "banner");
    ui.add_space(space::S3);
}

/// "Copy": puts the full text of an error on the clipboard, so it can be pasted into a message.
fn copy_button(ui: &mut Ui, text: &str) {
    if ui
        .button("Copy")
        .on_hover_text("Copy the full text")
        .clicked()
    {
        copy(ui, text);
    }
}

/// Puts `text` on the Windows clipboard; egui's own clipboard (in-app only) where that fails or off
/// Windows, so tests and the in-window paste still work.
fn copy(ui: &mut Ui, text: &str) {
    if news_win::copy_text(text).is_err() {
        ui.ctx().copy_text(text.to_owned());
    }
}

/// A section opens with a 2 px ink rule (design/layout.md) and a heading.
fn section(ui: &mut Ui, title: &str) {
    ui.add_space(space::S5);
    rule(ui, border::SECTION);
    ui.label(RichText::new(title).font(theme::serif(size::HEADLINE_S)));
}

/// A smaller section inside a pane: the same 2 px ink rule, an interface-size heading.
fn sub_section(ui: &mut Ui, title: &str) {
    ui.add_space(space::S5);
    rule(ui, border::SECTION);
    ui.label(strong(title));
}

fn rule(ui: &mut Ui, weight: f32) {
    let t = tones(ui);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, weight), egui::Sense::hover());
    let colour = if weight >= border::SECTION {
        t.ink
    } else {
        t.rule
    };
    ui.painter().rect_filled(rect, 0.0, colour);
}

/// Bold ink: Fira Sans 600 at the interface size (egui's `strong()` only recolours, and Board's
/// strong colour is the body ink). Chain `.size()` for another size.
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(theme::sans_semibold(size::UI))
}

fn weak(ui: &mut Ui, text: &str) {
    let t = tones(ui);
    ui.label(RichText::new(text).color(t.ink_3).size(size::SOURCE));
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::serif(size::HEADLINE_S)));
}

/// A preset's name from `run.presets`, or its id.
fn preset_name(b: &Board, id: &str) -> String {
    b.preset(id)
        .and_then(|p| p["name"].as_str())
        .unwrap_or(id)
        .to_owned()
}

// ---- Runs: the inbox -------------------------------------------------------------------------------

fn inbox(b: &mut Board, ui: &mut Ui) {
    next_line(b, ui);
    ui.add_space(space::S3);
    if ui
        .add_enabled(!b.presets.is_empty(), Button::new("Start a run"))
        .clicked()
    {
        b.open_start(None);
    }
    let groups = logic::inbox(&b.status);
    if groups.is_empty() {
        ui.add_space(space::S5);
        weak(
            ui,
            if b.status.is_null() {
                "Runs show here when the service is connected."
            } else {
                "Nothing is running or waiting for you."
            },
        );
    }
    for (group, items) in groups {
        sub_section(ui, group.title());
        for it in items {
            let run = s(&it, "short_id").to_owned();
            let (title, line) = row_text(b, group, &it);
            let selected = !b.start_open && b.selected_run.as_deref() == Some(run.as_str());
            if inbox_row(ui, selected, group == Group::NeedsYou, &title, &line).clicked() {
                b.select_run(&run);
            }
        }
    }
    problems(b, ui);
}

/// The status board's next action ("Rollcall is due and not scheduled") and a button that does it.
fn next_line(b: &mut Board, ui: &mut Ui) {
    let next = b.status["next"].clone();
    let reason = s(&next, "reason");
    if next["rule"] == "nothing_due" || reason.is_empty() {
        return;
    }
    let (preset, run) = (s(&next, "preset"), s(&next, "short_id"));
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(reason).size(size::BODY_S));
        let can = b.can_act();
        match s(&next, "action") {
            "run.start" if !preset.is_empty() => {
                let label = format!("Start {}", preset_name(b, preset));
                if ui.add_enabled(can, Button::new(label)).clicked() {
                    let args = match &next["args"] {
                        Value::Null => json!({}),
                        a => a.clone(),
                    };
                    b.start_suggested(preset, args);
                }
            }
            "run.pause"
                if !run.is_empty()
                    && ui
                        .add_enabled(can, Button::new(format!("Pause {run}")))
                        .clicked() =>
            {
                b.select_run(run);
                b.run_control("run.pause", run, true);
            }
            "open.run" | "open.form"
                if !run.is_empty() && ui.button(format!("Open {run}")).clicked() =>
            {
                b.select_run(run);
            }
            _ => {}
        }
    });
}

/// An inbox row's two lines: the run, and what it is doing or waits for.
fn row_text(b: &Board, group: Group, it: &Value) -> (String, String) {
    let run = s(it, "short_id");
    let name = match s(it, "preset_name") {
        "" => preset_name(b, s(it, "preset")),
        n => n.to_owned(),
    };
    let title = format!("{name} {run}");
    let line = match group {
        Group::NeedsYou => s(&it["summary"], "text").to_owned(),
        Group::Running => {
            let step = step_line(it);
            if it["stalled"] == true {
                format!("Stalled. {step}")
            } else {
                step
            }
        }
        Group::Lineup => format!(
            "Position {}, {}, held by {}{}",
            it["position"],
            s(it, "origin"),
            s(it, "held_by"),
            if it["start_by"].is_null() {
                String::new()
            } else {
                format!(", start by {}", local_time(s(it, "start_by")))
            }
        ),
        Group::Recent => {
            let reason = match s(it, "reason") {
                "" => String::new(),
                r => format!(": {r}"),
            };
            format!(
                "{} {}{reason}",
                capitalised(s(it, "status")),
                local_time(s(it, "finished_at"))
            )
        }
    };
    (title, line)
}

fn capitalised(w: &str) -> String {
    let mut c = w.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// `Step 2 of 5: Fetch, 3 of 12 done`, from a `runSummary`.
fn step_line(r: &Value) -> String {
    let step = &r["step"];
    if step.is_null() {
        return capitalised(&s(r, "status").replace('_', " "));
    }
    let prog = progress_text(&r["progress"])
        .map(|p| format!(", {p} done"))
        .unwrap_or_default();
    format!(
        "Step {} of {}: {}{prog}",
        step["seq"],
        r["steps"],
        s(step, "title")
    )
}

/// One inbox row: the whole row is the target. Selected rows sit on the wash; what needs Karthik has
/// a 2 px crimson rule at its left edge (its group heading says so in words too).
fn inbox_row(
    ui: &mut Ui,
    selected: bool,
    needs_you: bool,
    title: &str,
    line: &str,
) -> egui::Response {
    let t = tones(ui);
    let (pad, left) = (space::S3, space::S4);
    let w = ui.available_width();
    let wrap = (w - left - pad).max(space::S10);
    let galley = |text: RichText| {
        egui::WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Wrap),
            wrap,
            egui::TextStyle::Body,
        )
    };
    let title_g = galley(strong(title).color(t.ink));
    let line_g = galley(RichText::new(line).size(size::LABEL).color(t.ink_2));
    let (title_h, line_h) = (title_g.size().y, line_g.size().y);
    let h = pad + title_h + space::S1 + line_h + pad;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0.0, t.wash);
    }
    if needs_you {
        let marker =
            egui::Rect::from_min_size(rect.min, egui::vec2(border::SECTION, rect.height()));
        p.rect_filled(marker, 0.0, t.brand);
    }
    let x = rect.left() + left;
    p.galley(egui::pos2(x, rect.top() + pad), title_g, t.ink);
    p.galley(
        egui::pos2(x, rect.top() + pad + title_h + space::S1),
        line_g,
        t.ink_2,
    );
    p.hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(border::HAIRLINE, t.rule),
    );
    if resp.has_focus() {
        p.rect_stroke(
            rect.shrink(border::FOCUS),
            0.0,
            ui.visuals().selection.stroke,
            egui::StrokeKind::Inside,
        );
    }
    let label = if needs_you {
        format!("Needs you: {title}. {line}")
    } else {
        format!("{title}. {line}")
    };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Source health and refused control attempts. A refusal is a security signal: shown, never hidden.
fn problems(b: &mut Board, ui: &mut Ui) {
    let p = b.status["problems"].clone();
    let sources = arr(&p["sources"]);
    let refused = arr(&p["refused_control"]);
    if sources.is_empty() && refused.is_empty() {
        return;
    }
    sub_section(ui, "Problems");
    for x in sources {
        ui.label(format!(
            "Source {} is {}: {}",
            s(x, "source_id"),
            s(x, "health"),
            s(x, "reason")
        ));
    }
    for r in refused {
        let line = format!(
            "{}: {} was refused ({})",
            local_time(s(r, "at")),
            s(r, "cmd"),
            s(r, "refusal")
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(strong(&line));
            copy_button(ui, &line);
        });
    }
}

// ---- Runs: the right pane --------------------------------------------------------------------------

fn pane_ui(b: &mut Board, ui: &mut Ui) {
    if b.start_open {
        return start_pane(b, ui);
    }
    let Some(run) = b.selected_run.clone() else {
        ui.add_space(space::S7);
        weak(ui, "Choose a run on the left, or start one.");
        return;
    };
    run_pane(b, ui, &run);
}

fn run_pane(b: &mut Board, ui: &mut Ui, run: &str) {
    let find = |v: &Value| arr(v).iter().find(|x| s(x, "short_id") == run).cloned();
    let waiting = find(&b.status["waiting"]);
    let running = find(&b.status["running"]);
    let queued = find(&b.status["queued"]);
    let failed = find(&b.status["problems"]["failed_runs"]);
    let about = format!("run:{run}");
    let can = b.can_act();
    let form_open = b.open_form().is_some();
    ui.add_space(space::S5);
    if let Some(w) = waiting.as_ref().filter(|w| s(w, "kind") == "gate") {
        gate_pane(b, ui, w, run);
    } else if let Some(w) = &waiting {
        heading(ui, &format!("{} {run}", preset_name(b, s(w, "preset"))));
        ui.label(s(&w["summary"], "text"));
        if s(w, "kind") == "paused" {
            ui.horizontal(|ui| {
                if ui.add_enabled(can, Button::new("Resume")).clicked() {
                    b.run_control("run.resume", run, true);
                }
                if ui.add_enabled(can, Button::new("Cancel")).clicked() {
                    b.run_control("run.cancel", run, false);
                }
            });
        }
    } else if let Some(r) = &running {
        heading(ui, &format!("{} {run}", s(r, "preset_name")));
        ui.label(RichText::new(step_line(r)).color(tones(ui).ink_2));
        let (done, total) = (
            r["progress"]["done"].as_f64(),
            r["progress"]["total"].as_f64(),
        );
        if let (Some(done), Some(total)) = (done, total)
            && total > 0.0
        {
            progress_rule(ui, (done / total) as f32);
        }
        if r["stalled"] == true {
            ui.label(strong(
                "Stalled: nothing has moved for longer than the stall limit in Settings.",
            ));
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(can, Button::new("Pause")).clicked() {
                b.run_control("run.pause", run, true);
            }
            if ui.add_enabled(can, Button::new("Cancel")).clicked() {
                b.run_control("run.cancel", run, false);
            }
        });
    } else if let Some(q) = &queued {
        heading(ui, &format!("{} {run}", preset_name(b, s(q, "preset"))));
        ui.label(row_text(b, Group::Lineup, q).1);
        if ui
            .add_enabled(can, Button::new("Remove from the Lineup"))
            .clicked()
        {
            b.remove_from_lineup(run, false);
        }
    } else {
        let preset = b
            .detail
            .as_ref()
            .map(|d| s(&d["run"], "preset").to_owned())
            .or_else(|| failed.as_ref().map(|f| s(f, "preset").to_owned()))
            .unwrap_or_default();
        heading(ui, format!("{} {run}", preset_name(b, &preset)).trim());
        if let Some(f) = &failed {
            ui.label(row_text(b, Group::Recent, f).1);
        }
    }
    confirm(b, ui, run);
    if !form_open {
        answer(b, ui, &about);
    }
    steps(b, ui, failed.as_ref());
}

/// A thin progress rule: the hairline track and the done part in ink.
fn progress_rule(ui: &mut Ui, done: f32) {
    let t = tones(ui);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, border::SECTION), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, t.rule);
    let part = egui::Rect::from_min_size(
        rect.min,
        egui::vec2(w * done.clamp(0.0, 1.0), rect.height()),
    );
    ui.painter().rect_filled(part, 0.0, t.ink);
}

/// An open gate: what is being approved in plain words, the preview as rows, the note and the three
/// answers, each bound to the round and the hash of what is shown here.
fn gate_pane(b: &mut Board, ui: &mut Ui, w: &Value, run: &str) {
    let t = tones(ui);
    let g = w["gate"].clone();
    let what = match s(&g["summary"], "text") {
        "" => s(&w["summary"], "text"),
        x => x,
    };
    heading(ui, what);
    let mut meta = format!(
        "{} {run} · gate {} · round {}",
        preset_name(b, s(w, "preset")),
        s(&g, "gate"),
        g["round"]
    );
    if let Some(wait) = logic::waiting_for(s(&g, "since"), chrono::Utc::now()) {
        meta.push_str(&format!(" · {wait}"));
    }
    ui.label(RichText::new(meta).size(size::LABEL).color(t.ink_2));
    ui.label(
        RichText::new(format!(
            "Your answer is bound to what is shown here: hash {}",
            short_sha(&logic::shown_gate_sha(&g))
        ))
        .size(size::SOURCE)
        .color(t.ink_3),
    );
    if !g["preview"].is_null() {
        sub_section(ui, "What you are approving");
        preview_ui(ui, &logic::preview_rows(&g["preview"]));
        egui::CollapsingHeader::new("Show raw")
            .id_salt(("raw", run))
            .show(ui, |ui| {
                ui.label(serde_json::to_string_pretty(&g["preview"]).unwrap_or_default());
            });
    }
    ui.add_space(space::S5);
    let key = format!("{run}.{}", s(&g, "gate"));
    let label = ui.label("Note (needed to request changes)");
    let note = b.forms.gate_notes.entry(key).or_default();
    ui.add(
        TextEdit::multiline(note)
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label.id);
    ui.horizontal(|ui| {
        let can = b.can_act();
        if ui.add_enabled(can, Button::new("Approve")).clicked() {
            b.answer_gate(&g, "approve");
        }
        if ui
            .add_enabled(can, Button::new("Request changes"))
            .clicked()
        {
            b.answer_gate(&g, "changes");
        }
        if ui.add_enabled(can, Button::new("Reject")).clicked() {
            b.answer_gate(&g, "reject");
        }
    });
}

/// The preview as rows (`logic::preview_rows`): names in secondary ink, values in ink, nested values
/// indented, lists of records as tables.
fn preview_ui(ui: &mut Ui, rows: &[PreviewRow]) {
    let t = tones(ui);
    let indent = |d: &usize| *d as f32 * space::S5;
    for (i, r) in rows.iter().enumerate() {
        match r {
            PreviewRow::Field {
                depth,
                label,
                value,
            } => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(indent(depth));
                    if !label.is_empty() {
                        ui.label(RichText::new(label).color(t.ink_2));
                    }
                    ui.label(value);
                });
            }
            PreviewRow::Heading { depth, label } => {
                ui.horizontal(|ui| {
                    ui.add_space(indent(depth));
                    ui.label(strong(label));
                });
            }
            PreviewRow::Table {
                depth,
                columns,
                rows,
            } => {
                ui.horizontal(|ui| {
                    ui.add_space(indent(depth));
                    // A table wider than the pane scrolls sideways inside its own area.
                    ScrollArea::horizontal()
                        .id_salt(("preview-table", i))
                        .show(ui, |ui| {
                            egui::Grid::new(("preview-grid", i))
                                .spacing(egui::vec2(space::S5, space::S2))
                                .show(ui, |ui| {
                                    for c in columns {
                                        ui.label(RichText::new(c).size(size::LABEL).color(t.ink_2));
                                    }
                                    ui.end_row();
                                    for row in rows {
                                        for cell in row {
                                            ui.add(egui::Label::new(cell).extend());
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                });
            }
        }
    }
}

/// The second click of Cancel or Remove, under the run it is about.
fn confirm(b: &mut Board, ui: &mut Ui, run: &str) {
    let Some(c) = b.confirm.clone().filter(|c| c.args["run"] == run) else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label(strong(&c.label));
        if ui.button("Yes").clicked() {
            b.confirmed();
        }
        if ui.button("No").clicked() {
            b.confirm = None;
        }
    });
}

/// The run's steps with their status; a failed step carries the run's failure reason and Copy.
fn steps(b: &mut Board, ui: &mut Ui, failed: Option<&Value>) {
    sub_section(ui, "Steps");
    let Some(d) = b.detail.clone() else {
        weak(ui, "Loading…");
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(s(&d, "text")).color(tones(ui).ink_2));
        // The whole run as JSON: every step's status, summary and error, for a bug report.
        if ui
            .button("Copy details")
            .on_hover_text("Copy this run's steps and errors")
            .clicked()
        {
            copy(ui, &serde_json::to_string_pretty(&d).unwrap_or_default());
        }
    });
    let reason = match s(&d["wrap"], "reason") {
        "" => failed.map_or("", |f| s(f, "reason")),
        r => r,
    }
    .to_owned();
    for st in arr(&d["steps"]) {
        let status = s(st, "status");
        ui.add_space(space::S2);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{}. {}", st["seq"], s(st, "title")));
            let words = status.replace('_', " ");
            ui.label(if status == "failed" {
                strong(words)
            } else {
                RichText::new(words).color(tones(ui).ink_2)
            });
            if let Some(p) = progress_text(&st["progress"]) {
                weak(ui, &format!("{p} done"));
            }
        });
        if !st["summary"].is_null() {
            weak(ui, s(&st["summary"], "text"));
        }
        if status == "failed" && !reason.is_empty() {
            let line = format!("Failed: {reason}");
            ui.horizontal_wrapped(|ui| {
                ui.label(strong(&line));
                copy_button(ui, &line);
            });
        }
        rule(ui, border::HAIRLINE);
    }
    if let Some(open) = b.open_form() {
        huddle_form(b, ui, &open);
    }
    if !d["wrap"].is_null() {
        sub_section(ui, "Wrap");
        ui.label(s(&d["wrap"], "text"));
    }
}

// ---- Runs: Start a run -----------------------------------------------------------------------------

/// The presets, each with what it does and whether it is due or heavy, then the chosen one's form.
fn start_pane(b: &mut Board, ui: &mut Ui) {
    ui.add_space(space::S5);
    heading(ui, "Start a run");
    if b.presets.is_empty() {
        weak(ui, "The presets load when the service is connected.");
        return;
    }
    ui.add_space(space::S3);
    for p in b.presets.clone() {
        let id = s(&p, "id");
        let mut title = s(&p, "name").to_owned();
        if logic::is_due(&b.status, id) {
            title.push_str(" · due");
        }
        if p["heavy"] == true {
            title.push_str(" · heavy");
        }
        let selected = b.forms.preset == id;
        if inbox_row(ui, selected, false, &title, logic::preset_about(id)).clicked() {
            b.open_start(Some(id));
        }
    }
    let preset = b.forms.preset.clone();
    let Some(decl) = b.preset(&preset).cloned() else {
        return;
    };
    sub_section(ui, &format!("Start {}", s(&decl, "name")));
    for a in arr(&decl["args"]) {
        arg_field(b, ui, a);
    }
    ui.add_space(space::S3);
    ui.horizontal(|ui| {
        if ui.add_enabled(b.can_act(), Button::new("Start")).clicked() {
            b.start_run(&preset, None);
        }
        if decl["heavy"] == true {
            weak(ui, "Heavy: uses the one heavy slot.");
        }
    });
    if let Some(o) = b.offer.clone() {
        ui.add_space(space::S3);
        ui.label(strong(&o.text));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Queue it").clicked() {
                b.queue_offered();
            }
            if ui.button("Pause the running one and start this").clicked() {
                b.pause_and_start();
            }
            if ui.button("Never mind").clicked() {
                b.offer = None;
            }
        });
    }
    answer(b, ui, "start");
}

/// One argument of the Start form, with a visible label that screen readers read with the field.
fn arg_field(b: &mut Board, ui: &mut Ui, a: &Value) {
    let name = s(a, "name").to_owned();
    let label = format!(
        "{name}{}",
        if a["required"] == true {
            " (required)"
        } else {
            ""
        }
    );
    ui.add_space(space::S2);
    let text = b.forms.args.entry(name.clone()).or_default();
    match s(a, "type") {
        "boolean" => {
            let mut on = text == "true";
            if ui.checkbox(&mut on, label).changed() {
                *text = on.to_string();
            }
        }
        "enum" => {
            ui.horizontal(|ui| {
                ui.label(&label);
                egui::ComboBox::from_id_salt(format!("arg-{name}"))
                    .selected_text(if text.is_empty() {
                        "default"
                    } else {
                        text.as_str()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(text, String::new(), "default");
                        for c in arr(&a["choices"]) {
                            let c = c.as_str().unwrap_or_default();
                            ui.selectable_value(text, c.to_owned(), c);
                        }
                    });
            });
        }
        _ => {
            let l = ui.label(&label);
            ui.add(TextEdit::singleline(text).desired_width(280.0))
                .labelled_by(l.id);
        }
    }
    let doc = s(a, "doc");
    if !doc.is_empty() {
        weak(ui, doc);
    }
}

/// Huddle's calibration form: the pairwise questions, the Search Console status and the reading notes.
/// `form.submit` carries the round and the hash of this form as displayed.
fn huddle_form(b: &mut Board, ui: &mut Ui, open: &FormOpen) {
    b.sync_form(open);
    sub_section(ui, "Your answers");
    weak(
        ui,
        &format!(
            "{}. Round {}, shows hash {}.",
            open.text.trim_end_matches('.'),
            open.round,
            short_sha(&open.sha)
        ),
    );
    ui.add_space(space::S3);
    if !open.questions.is_empty() {
        ui.label(strong("Which story deserved a page first?"));
    }
    for (i, q) in open.questions.iter().enumerate() {
        ui.add_space(space::S2);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{}.", i + 1));
            let ink = tones(ui).ink;
            if let Some(pick) = b.forms.huddle.picks.get_mut(i) {
                for (value, label) in [
                    (Pick::A, s(&q["a"], "title")),
                    (Pick::B, s(&q["b"], "title")),
                    (Pick::Skip, "Skip"),
                ] {
                    if value == Pick::B {
                        ui.label("or");
                    }
                    if tab(ui, *pick == value, label, ink).clicked() {
                        *pick = value;
                    }
                }
            }
        });
    }
    ui.add_space(space::S3);
    let l = ui.label(strong("Search Console status"));
    ui.add(
        TextEdit::multiline(&mut b.forms.huddle.search_console)
            .hint_text("What the Coverage and Performance reports say this week")
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    )
    .labelled_by(l.id);
    ui.add_space(space::S3);
    ui.label(strong("Pages you read"));
    for (page, note) in &mut b.forms.huddle.reading {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(page)
                    .hint_text("Page id or slug")
                    .desired_width(220.0),
            );
            ui.add(
                TextEdit::singleline(note)
                    .hint_text("What you found")
                    .desired_width(f32::INFINITY),
            );
        });
    }
    if b.forms.huddle.reading.len() < READING_ROWS && ui.button("Add a page").clicked() {
        b.forms.huddle.reading.push((String::new(), String::new()));
    }
    ui.add_space(space::S3);
    let answered = b
        .forms
        .huddle
        .picks
        .iter()
        .filter(|p| **p != Pick::Skip)
        .count();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(b.can_act(), Button::new("Send answers"))
            .clicked()
        {
            b.submit_form();
        }
        weak(
            ui,
            &format!(
                "{answered} of {} questions answered; a skipped one sends no label.",
                open.questions.len()
            ),
        );
    });
    answer(b, ui, &format!("run:{}", open.run));
}

// ---- Labelling -------------------------------------------------------------------------------------

/// Karthik's labels for the A12 judges and for G3 (Bureau §9.1): one failure mode or the story pairs at a
/// time, one item on screen, a click or a key per label. Items show no verdict, seeded fault or cosine.
fn labelling(b: &mut Board, ui: &mut Ui) {
    ui.add_space(space::S3);
    weak(
        ui,
        "Label stored outputs for the A12 judges, one failure mode at a time, and story pairs for G3. \
         Nothing here shows what a judge said, which fault was seeded or how close two stories are.",
    );
    if b.labelling.data.is_null() {
        ui.add_space(space::S3);
        weak(
            ui,
            "Loading… Items are stored by the news eval draft command.",
        );
        return;
    }
    let judges = arr(&b.labelling.data["judges"]).to_vec();
    let pairs = b.labelling.data["pairs"].clone();
    section(ui, "What to label");
    ui.horizontal_wrapped(|ui| {
        for j in &judges {
            let mode = LabelMode::Judge(s(j, "id").to_owned());
            let on = b.labelling.mode == mode;
            let label = format!("{} {} of {}", s(j, "name"), j["labelled"], j["target"]);
            if tab(ui, on, &label, tones(ui).ink).clicked() {
                b.choose_labels(mode);
            }
        }
        let on = b.labelling.mode == LabelMode::Pairs;
        let label = format!("Story pairs {} of {}", pairs["labelled"], pairs["target"]);
        if tab(ui, on, &label, tones(ui).ink).clicked() {
            b.choose_labels(LabelMode::Pairs);
        }
    });
    match b.labelling.mode.clone() {
        LabelMode::Judge(id) => {
            let Some(j) = judges.iter().find(|j| s(j, "id") == id) else {
                return;
            };
            section(ui, s(j, "name"));
            ui.label(s(j, "question"));
            weak(
                ui,
                &format!(
                    "{} waiting. Pass means the text has none of this failure.",
                    j["waiting"]
                ),
            );
            let Some(item) = b.front_label().cloned() else {
                weak(
                    ui,
                    "Nothing waits for this judge. The news eval draft command stores more.",
                );
                return;
            };
            ui.add_space(space::S3);
            ui.label(RichText::new(s(&item, "text")).size(size::BODY));
            let facts = arr(&item["facts"]);
            if !facts.is_empty() {
                ui.collapsing("Recorded figures", |ui| {
                    for f in facts {
                        weak(ui, f.as_str().unwrap_or_default());
                    }
                });
            }
            label_buttons(b, ui, ("Pass", egui::Key::P), ("Fail", egui::Key::F));
        }
        LabelMode::Pairs => {
            section(ui, "Same story or different?");
            ui.label("Do these two describe the same story, so they belong on one page?");
            weak(ui, &format!("{} waiting.", pairs["waiting"]));
            let Some(item) = b.front_label().cloned() else {
                weak(
                    ui,
                    "No pair waits. The news eval draft command stores more.",
                );
                return;
            };
            ui.add_space(space::S3);
            ui.columns(2, |cols| {
                let (a, st) = (&item["a"], &item["b"]);
                cols[0].label(strong(s(a, "title")));
                weak(&mut cols[0], &format!("An item from {}", s(a, "source")));
                cols[0].label(s(a, "text"));
                cols[1].label(strong(s(st, "title")));
                weak(&mut cols[1], "A story, with some of its items:");
                for m in arr(&st["members"]) {
                    cols[1].label(m.as_str().unwrap_or_default());
                }
            });
            label_buttons(
                b,
                ui,
                ("Same story", egui::Key::S),
                ("Different", egui::Key::D),
            );
        }
    }
}

/// The two label buttons and Skip; the keys do the same while no text box has the keyboard. Neither
/// answer is coloured: a label is not good or bad, up or down.
fn label_buttons(b: &mut Board, ui: &mut Ui, yes: (&str, egui::Key), no: (&str, egui::Key)) {
    ui.add_space(space::S3);
    let keys = !ui.ctx().egui_wants_keyboard_input();
    let pressed = |k: egui::Key| keys && ui.input(|i| i.key_pressed(k));
    let (key_yes, key_no, key_skip) = (pressed(yes.1), pressed(no.1), pressed(egui::Key::K));
    let can = b.can_act();
    ui.horizontal(|ui| {
        let (mut y, mut n) = (false, false);
        y |= ui
            .add_enabled(can, Button::new(format!("{} ({:?})", yes.0, yes.1)))
            .clicked();
        n |= ui
            .add_enabled(can, Button::new(format!("{} ({:?})", no.0, no.1)))
            .clicked();
        if ui.button("Skip (K)").clicked() || key_skip {
            b.skip_label();
        }
        if y || key_yes {
            b.label_front(true);
        } else if n || key_no {
            b.label_front(false);
        }
    });
}

// ---- Settings & schedules --------------------------------------------------------------------------

fn settings(b: &mut Board, ui: &mut Ui) {
    if b.standing.is_null() {
        ui.add_space(space::S5);
        weak(ui, "Settings load when the service is connected.");
        secrets(b, ui);
        return;
    }
    let items = arr(&b.standing["items"]).to_vec();
    let version = b.standing["version"].clone();
    ui.add_space(space::S3);
    weak(
        ui,
        &format!(
            "Standing version {version}. Every save is one new version with who, when, and old and new values."
        ),
    );

    let mut group = String::new();
    for it in items
        .iter()
        .filter(|i| !s(i, "key").starts_with("schedules."))
    {
        let key = s(it, "key").to_owned();
        let g = key.split('.').next().unwrap_or_default().to_owned();
        if g != group {
            section(ui, &g);
            group = g;
        }
        setting_row(b, ui, it, &key);
    }

    section(ui, "Sources on or off");
    weak(
        ui,
        "A switch here overrides the source's Contacts file; a source you have not switched follows the file.",
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("Source id");
        ui.add(TextEdit::singleline(&mut b.forms.new_source).desired_width(160.0));
        for (label, on) in [("On", "true"), ("Off", "false")] {
            if ui.button(label).clicked() {
                let id = b.forms.new_source.trim().to_owned();
                if !id.is_empty() {
                    b.forms
                        .edits
                        .insert(format!("sources.{id}.enabled"), on.to_owned());
                    b.forms.new_source.clear();
                }
            }
        }
    });
    let pending: Vec<String> = b
        .forms
        .edits
        .iter()
        .filter(|(k, _)| {
            k.starts_with("sources.") && !items.iter().any(|i| s(i, "key") == k.as_str())
        })
        .map(|(k, v)| format!("{k}: {v}"))
        .collect();
    for line in pending {
        weak(ui, &format!("Pending: {line}"));
    }

    section(ui, "Schedules");
    weak(
        ui,
        "Each schedule is {preset, args, cron, enabled}; the cron runs in the time zone above.",
    );
    for it in items
        .iter()
        .filter(|i| s(i, "key").starts_with("schedules."))
    {
        let key = s(it, "key").to_owned();
        ui.label(strong(&key));
        let current = serde_json::to_string_pretty(&it["value"]).unwrap_or_default();
        // Only an edit that differs from the stored value counts as a change.
        let mut text = b
            .forms
            .edits
            .get(&key)
            .cloned()
            .unwrap_or_else(|| current.clone());
        if ui
            .add(
                TextEdit::multiline(&mut text)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            if text == current {
                b.forms.edits.remove(&key);
            } else {
                b.forms.edits.insert(key.clone(), text);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Revert").clicked() {
                b.forms.edits.remove(&key);
            }
            if ui.button("History").clicked() {
                b.show_history(Some(key.clone()));
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("New schedule id");
        ui.add(TextEdit::singleline(&mut b.forms.new_schedule).desired_width(160.0));
        if ui.button("Add").clicked() {
            let id = b.forms.new_schedule.trim().to_owned();
            if !id.is_empty() {
                let preset = if b.forms.preset.is_empty() { "edition".to_owned() } else { b.forms.preset.clone() };
                b.forms.edits.insert(
                    format!("schedules.{id}"),
                    format!("{{\"preset\": \"{preset}\", \"args\": {{}}, \"cron\": \"0 11 * * *\", \"enabled\": false}}"),
                );
                b.forms.new_schedule.clear();
            }
        }
    });
    // A new schedule is not in `items` yet: list its draft.
    let drafts: Vec<String> = b
        .forms
        .edits
        .keys()
        .filter(|k| k.starts_with("schedules.") && !items.iter().any(|i| s(i, "key") == k.as_str()))
        .cloned()
        .collect();
    for k in drafts {
        ui.label(strong(format!("{k} (new)")));
        if let Some(text) = b.forms.edits.get_mut(&k) {
            ui.add(
                TextEdit::multiline(text)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
        }
    }

    ui.add_space(space::S5);
    let n = b.forms.edits.len();
    ui.horizontal_wrapped(|ui| {
        ui.add(
            TextEdit::singleline(&mut b.forms.note)
                .hint_text("Note for this version (optional)")
                .desired_width(320.0),
        );
        if ui
            .add_enabled(
                b.can_act() && n > 0,
                Button::new(format!("Save {n} change(s)")),
            )
            .clicked()
        {
            b.save_settings();
        }
        if ui.add_enabled(n > 0, Button::new("Discard")).clicked() {
            b.forms.edits.clear();
        }
    });

    history(b, ui);
    secrets(b, ui);
    service(b, ui);
}

fn setting_row(b: &mut Board, ui: &mut Ui, it: &Value, key: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(strong(key));
        let edited = b.forms.edits.contains_key(key);
        let shown = value_text(&it["value"]);
        let ty = s(it, "type").to_owned();
        match ty.as_str() {
            "boolean" => {
                let mut on = b
                    .forms
                    .edits
                    .get(key)
                    .map_or(it["value"] == true, |t| t == "true");
                if ui.checkbox(&mut on, "").changed() {
                    b.forms.edits.insert(key.to_owned(), on.to_string());
                }
            }
            "enum" => {
                let cur = b
                    .forms
                    .edits
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| shown.clone());
                egui::ComboBox::from_id_salt(format!("set-{key}"))
                    .selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for c in arr(&it["choices"]) {
                            let c = c.as_str().unwrap_or_default();
                            if ui.selectable_label(cur == c, c).clicked() {
                                b.forms.edits.insert(key.to_owned(), c.to_owned());
                            }
                        }
                    });
            }
            _ => {
                let mut text = b
                    .forms
                    .edits
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| shown.clone());
                if ui
                    .add(TextEdit::singleline(&mut text).desired_width(180.0))
                    .changed()
                {
                    b.forms.edits.insert(key.to_owned(), text);
                }
            }
        }
        weak(ui, &format!("default {}", value_text(&it["default"])));
        if edited && ui.button("Revert").clicked() {
            b.forms.edits.remove(key);
        }
        if it["is_set"] == true && ui.button("Reset to default").clicked() {
            b.forms
                .edits
                .insert(key.to_owned(), crate::logic::RESET.to_owned());
        }
        if ui.button("History").clicked() {
            b.show_history(Some(key.to_owned()));
        }
    });
    weak(ui, s(it, "doc"));
}

/// A setting's value as text: strings bare, `null` as empty (no value).
fn value_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(x) => x.clone(),
        other => other.to_string(),
    }
}

fn history(b: &mut Board, ui: &mut Ui) {
    let title = b
        .history_key
        .as_ref()
        .map_or_else(|| "History".to_owned(), |k| format!("History of {k}"));
    section(ui, &title);
    if b.history_key.is_some() && ui.button("Show every key").clicked() {
        b.show_history(None);
    }
    for v in arr(&b.history["items"]) {
        ui.label(strong(format!(
            "Version {} by {}, {}{}",
            v["version"],
            s(v, "who"),
            local_time(s(v, "created_at")),
            v["note"]
                .as_str()
                .map(|n| format!(": {n}"))
                .unwrap_or_default()
        )));
        for c in arr(&v["changes"]) {
            weak(
                ui,
                &format!("{}: {} to {}", s(c, "key"), c["old"], c["new"]),
            );
        }
    }
}

fn secrets(b: &mut Board, ui: &mut Ui) {
    section(ui, "Secrets");
    weak(
        ui,
        "Stored in Windows Credential Manager under your account. They never go over the Hotline, into PostgreSQL or a file.",
    );
    for (secret, set) in b.secrets_set() {
        ui.horizontal_wrapped(|ui| {
            ui.label(strong(secret.label));
            weak(ui, if set { "set" } else { "not set" });
            let entry = b.forms.secrets.entry(secret.name).or_default();
            ui.add(
                TextEdit::singleline(entry.buffer())
                    .password(true)
                    .desired_width(220.0),
            );
            if ui.button("Save").clicked() {
                b.save_secret(secret.name);
            }
            if set && ui.button("Remove").clicked() {
                b.remove_secret(secret.name);
            }
        });
        weak(ui, &format!("Read by {}", secret.used_by));
    }
}

fn service(b: &mut Board, ui: &mut Ui) {
    section(ui, "Service");
    if let Conn::Online { ping, .. } = b.conn.clone() {
        ui.label(s(&ping, "text"));
        weak(
            ui,
            &format!(
                "Build {} · settings version {}",
                s(&ping, "build"),
                ping["settings_version"]
            ),
        );
    }
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(b.can_act(), Button::new("Update the service")).clicked() {
            b.update_service();
        }
        weak(ui, "Waits for AI calls and publishes to finish, swaps in news.exe.new and restarts. Restart Board afterwards.");
    });
}

// ---- Docker health ---------------------------------------------------------------------------------

fn docker(b: &mut Board, ui: &mut Ui) {
    section(ui, "Docker health");
    if b.docker.is_null() {
        weak(ui, "Docker status loads when the service is connected.");
        return;
    }
    let d = b.docker.clone();
    if d["engine"]["reachable"] == false {
        let line = format!("Docker is not reachable: {}", s(&d["engine"], "reason"));
        ui.label(strong(&line));
        copy_button(ui, &line);
        return;
    }
    for c in arr(&d["containers"]) {
        let name = s(c, "name").to_owned();
        ui.horizontal(|ui| {
            ui.label(strong(&name));
            let health = match s(c, "health") {
                "none" => String::new(),
                h => format!(" ({h})"),
            };
            ui.label(format!("{}{}", s(c, "state"), health));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if c["managed"] == true {
                    let running = matches!(s(c, "state"), "running" | "starting");
                    let can = b.can_act();
                    if ui
                        .add_enabled(can && running, Button::new("Stop"))
                        .clicked()
                    {
                        b.docker_control(&name, false);
                    }
                    if ui
                        .add_enabled(can && !running, Button::new("Start"))
                        .clicked()
                    {
                        b.docker_control(&name, true);
                    }
                } else {
                    weak(ui, "shared: health only");
                }
            });
        });
        ui.separator();
    }
    if ui.button("Refresh").clicked() {
        b.refresh_docker();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::app::Scm;
    use crate::link::{BoxStream, Connect, Link};
    use crate::secrets::Store;
    use news_hotline::BoxFut;
    use std::sync::Arc;

    struct Nothing;
    impl Connect for Nothing {
        fn connect(&self) -> BoxFut<'_, Result<BoxStream, String>> {
            Box::pin(async { Err("The Bureau service is not running.".to_owned()) })
        }
    }
    struct NoStore;
    impl Store for NoStore {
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

    /// Every screen draws, in both themes, offline and with data, without panicking.
    #[test]
    fn every_screen_draws_in_both_themes_offline_and_with_data() {
        let ctx = egui::Context::default();
        theme::install(&ctx, Preference::Light);
        let mut b = Board::new(Link::spawn(Arc::new(Nothing), || {}), Box::new(NoStore));
        b.status = serde_json::json!({"text": "Quiet.\nmore",
            "next": {"rule": "rollcall_due", "action": "run.start", "preset": "rollcall", "args": {},
                     "reason": "Rollcall is due and not scheduled."},
            "due": {"rollcall": {"state": "due"}},
            "waiting": [{"kind": "gate", "short_id": "r_1", "preset": "edition", "since": "2026-11-12T10:00:00Z",
                "summary": {"text": "Plan waiting."},
                "gate": {"short_id": "r_1", "gate": "plan", "round": 1, "subject_sha": "9c1e5d7a22bb",
                         "since": "2026-11-12T10:00:00Z", "summary": {"text": "Plan: 3 items to write"},
                         "preview": {"pages": 3, "items": [{"page_id": "p1", "tier": 1}, {"page_id": "p2", "tier": 2}],
                                     "notes": ["a", {"deep": true}]}}},
                {"kind": "paused", "short_id": "r_4", "preset": "flash", "since": "2026-11-12T09:00:00Z",
                 "summary": {"text": "Paused by you"}},
                {"kind": "form", "short_id": "r_hud1", "preset": "huddle", "since": "2026-11-12T09:00:00Z",
                 "summary": {"text": "A form waits for your answers"}}],
            "running": [{"short_id": "r_2", "preset_name": "Flash", "status": "running", "steps": 5, "stalled": true,
                "step": {"seq": 2, "title": "Fetch"}, "progress": {"done": 3, "total": 12}}],
            "queued": [{"position": 1, "short_id": "r_3", "preset": "edition", "origin": "schedule", "held_by": "slot",
                        "start_by": "2026-11-12T18:00:00Z"}],
            "problems": {"failed_runs": [{"short_id": "r_9", "preset": "edition", "status": "failed",
                                          "finished_at": "2026-11-11T10:00:00Z", "reason": "no budget"}],
                         "sources": [{"source_id": "fred", "health": "red", "reason": "503"}],
                         "refused_control": [{"at": "2026-11-12T10:00:00Z", "cmd": "run.start", "refusal": "not_board"}]}});
        b.standing = serde_json::json!({"version": 2, "items": [
            {"key": "chief.stall_minutes", "type": "integer", "value": 15, "default": 15, "is_set": false, "doc": "d"},
            {"key": "quiet_hours.enabled", "type": "boolean", "value": false, "default": false, "is_set": true, "doc": "d"},
            {"key": "schedules.edition", "type": "schedule", "value": {"preset": "edition"}, "default": null, "is_set": true, "doc": "d"}]});
        b.docker = serde_json::json!({"engine": {"reachable": true, "reason": null}, "containers": [
            {"name": "news-postgres", "role": "postgres", "managed": true, "state": "running", "health": "healthy"},
            {"name": "ch", "role": "clickhouse", "managed": false, "state": "running", "health": "healthy"}]});
        // A run waiting at Huddle's form, and the labelling screen on each of its modes.
        b.selected_run = Some("r_hud1".to_owned());
        let huddle = serde_json::json!({"run": {"short_id": "r_hud1", "preset": "huddle"},
            "text": "Huddle r_hud1 waits.", "wrap": null,
            "steps": [{"seq": 2, "id": "calibration", "title": "Ranking calibration", "kind": "form",
                       "status": "running",
                       "summary": {"text": "1 pairwise question", "round": 1, "form_sha": "x",
                                   "form": {"text": "1 pairwise question", "questions": [
                                       {"a": {"story_id": 4, "title": "Fed holds"},
                                        "b": {"story_id": 9, "title": "Apple results"}}]}}}]});
        b.detail = Some(huddle.clone());
        b.labelling.data = serde_json::json!({"kind": "judge", "judge": "wrong_direction",
            "items": [{"item": "j1", "text": "Revenue rose.", "facts": ["Revenue: 7 USD (2026)"]}],
            "judges": [{"id": "wrong_direction", "name": "Wrong direction", "question": "Q?",
                        "labelled": 2, "waiting": 1, "target": 100}],
            "pairs": {"labelled": 0, "waiting": 1, "target": 200}, "text": "x"});
        let judge_data = b.labelling.data.clone();
        b.presets = vec![
            serde_json::json!({"id": "edition", "name": "Edition", "heavy": true, "args": [
                {"name": "pages", "type": "integer", "required": false, "doc": "How many"},
                {"name": "review_plan", "type": "boolean", "required": false, "doc": ""},
                {"name": "mode", "type": "enum", "required": true, "choices": ["a", "b"], "doc": ""}]}),
            serde_json::json!({"id": "rollcall", "name": "Rollcall", "heavy": false, "args": []}),
        ];
        let draw = |b: &mut Board| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| show(b, ui));
            out.textures_delta.clear();
        };
        for theme_pref in [Preference::Light, Preference::Dark] {
            theme::install(&ctx, theme_pref);
            for screen in [
                Screen::Runs,
                Screen::Settings,
                Screen::Docker,
                Screen::Labels,
            ] {
                b.screen = screen;
                draw(&mut b);
            }
            b.labelling.mode = crate::app::LabelMode::Pairs;
            b.labelling.data = serde_json::json!({"kind": "pair", "judge": null,
                "items": [{"item": "g3-c1-s2", "a": {"title": "Fed holds", "source": "wire-a", "text": "Rates."},
                           "b": {"title": "Fed decision", "members": ["Fed holds rates"]}}],
                "judges": [], "pairs": {"labelled": 0, "waiting": 1, "target": 200}, "text": "x"});
            b.screen = Screen::Labels;
            draw(&mut b);
            b.labelling.mode = crate::app::LabelMode::default();
            b.labelling.data = judge_data.clone();

            // The right pane: a gate, a running run with a failed step, the Lineup, a failed run,
            // nothing selected, and Start a run with a queue offer and a refusal next to Start.
            b.screen = Screen::Runs;
            let failed_detail = serde_json::json!({"run": {"short_id": "r_2", "preset": "flash"},
                "text": "Flash r_2 failed.", "wrap": {"text": "Failed at Fetch.", "reason": "upstream 503"},
                "steps": [{"seq": 1, "title": "Fetch", "status": "failed", "summary": null,
                           "progress": {"done": 3, "total": 12}}]});
            for (run, detail) in [
                ("r_1", None),
                ("r_2", Some(failed_detail)),
                ("r_3", None),
                ("r_4", None),
                ("r_9", None),
            ] {
                b.select_run(run);
                b.detail = detail;
                b.feedback = Some(Feedback {
                    ok: false,
                    text: "Refused.".into(),
                    about: Some(format!("run:{run}")),
                });
                b.forms
                    .gate_notes
                    .insert("r_1.plan".into(), "shorter".into());
                draw(&mut b);
            }
            b.selected_run = None;
            draw(&mut b);
            b.open_start(Some("edition"));
            b.offer = Some(crate::app::Offer {
                preset: "edition".into(),
                args: serde_json::json!({}),
                blocking: "r_2".into(),
                text: "Flash r_2 is running.".into(),
            });
            b.feedback = Some(Feedback {
                ok: false,
                text: "pages must be a whole number.".into(),
                about: Some("start".into()),
            });
            draw(&mut b);
            b.offer = None;
            b.start_open = false;
            b.selected_run = Some("r_hud1".to_owned());
            b.detail = Some(huddle.clone());

            // Every state of the banner, over the Runs screen and another one.
            for conn in [
                Conn::Connecting,
                Conn::Offline {
                    reason: "The Hotline pipe is not open.".into(),
                    scm: Scm::Running,
                },
                Conn::Offline {
                    reason: "x".into(),
                    scm: Scm::NotRunning {
                        state: "stopped".into(),
                        last_error: Some("log-on failure".into()),
                    },
                },
                Conn::Offline {
                    reason: "x".into(),
                    scm: Scm::NotRunning {
                        state: "startpending".into(),
                        last_error: None,
                    },
                },
                Conn::Offline {
                    reason: "x".into(),
                    scm: Scm::NotInstalled,
                },
                Conn::Offline {
                    reason: "x".into(),
                    scm: Scm::Unknown,
                },
                Conn::Online {
                    build_ok: false,
                    ping: serde_json::json!({"state": "up"}),
                },
                Conn::Online {
                    build_ok: true,
                    ping: serde_json::json!({"state": "up"}),
                },
            ] {
                b.conn = conn;
                b.feedback = Some(Feedback {
                    ok: true,
                    text: "Starting the Bureau service.".into(),
                    about: Some("banner".into()),
                });
                for screen in [Screen::Runs, Screen::Settings] {
                    b.screen = screen;
                    draw(&mut b);
                }
            }
            b.conn = Conn::Connecting;
        }
        // Nothing at all: the inbox says so in one line.
        b.status = serde_json::Value::Null;
        b.presets.clear();
        b.screen = Screen::Runs;
        draw(&mut b);
    }
}
