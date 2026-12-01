//! Board's state and what its controls do. Every H-tier action is a method that a click calls; each
//! sends one request over the Hotline and shows what the service says back (its own code-rendered
//! `text`). The window (`ui.rs`) only draws this state and calls these methods.

use crate::args::{OpenTarget, Screen};
use crate::link::{ErrorInfo, Link, LinkState, Msg};
use crate::logic;
use crate::secrets::{self, Entry};
use crate::theme::Preference;
use crate::toast::{self, Toast};
use news_core::secrets::SECRETS;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// `version+commit` of this binary, as the service reports its own in `service.ping`.
pub fn own_build() -> String {
    format!(
        "{}+{}",
        news_core::VERSION,
        option_env!("NEWS_BUILD_COMMIT").unwrap_or("dev")
    )
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conn {
    Connecting,
    /// Why the Hotline did not connect, and what the Service Control Manager says about the service.
    Offline {
        reason: String,
        scm: Scm,
    },
    Online {
        /// False after an update: Board must be restarted before it sends another H-tier command.
        build_ok: bool,
        ping: Value,
    },
}

/// What the Service Control Manager says about the Bureau service while Board cannot reach it.
#[derive(Debug, Clone, PartialEq)]
pub enum Scm {
    /// Windows could not be asked.
    Unknown,
    NotInstalled,
    Running,
    /// `stopped`, `startpending`, `paused`…, with the last stop's error explained when it was not clean.
    NotRunning {
        state: String,
        last_error: Option<String>,
    },
}

/// The line above every screen while Board cannot act. Each state says one thing: Start is offered
/// only when the service is stopped, never while Windows reports it running.
#[derive(Debug, Clone, PartialEq)]
pub enum Banner {
    Connecting,
    OtherBuild,
    NotInstalled,
    /// Stopped: Board offers Start.
    Stopped {
        last_error: Option<String>,
    },
    /// Starting, stopping, pausing or paused: Board waits.
    Changing {
        state: String,
    },
    /// Running (or Windows could not be asked) but the Hotline did not connect: the reason, no Start.
    Unreachable {
        reason: String,
        running: bool,
    },
}

impl Banner {
    pub fn of(conn: &Conn) -> Option<Self> {
        Some(match conn {
            Conn::Online { build_ok: true, .. } => return None,
            Conn::Online { .. } => Self::OtherBuild,
            Conn::Connecting => Self::Connecting,
            Conn::Offline { reason, scm } => match scm {
                Scm::NotInstalled => Self::NotInstalled,
                Scm::NotRunning { state, last_error } if state == "stopped" => Self::Stopped {
                    last_error: last_error.clone(),
                },
                Scm::NotRunning { state, .. } => Self::Changing {
                    state: state_words(state).to_owned(),
                },
                Scm::Running | Scm::Unknown => Self::Unreachable {
                    reason: reason.clone(),
                    running: *scm == Scm::Running,
                },
            },
        })
    }

    /// The heading and the lines under it; Copy puts all of them on the clipboard.
    pub fn lines(&self) -> (String, Vec<String>) {
        let (head, lines): (&str, Vec<String>) = match self {
            Self::Connecting => ("Connecting to the Bureau service…", vec![]),
            Self::OtherBuild => (
                "Board and the service are different builds",
                vec!["Restart Board before you act.".to_owned()],
            ),
            Self::NotInstalled => (
                "The Bureau service is not installed",
                vec!["Run news service install in an administrator terminal.".to_owned()],
            ),
            Self::Stopped { last_error } => (
                "The Bureau service is stopped",
                last_error
                    .iter()
                    .map(|e| format!("Last error: {e}"))
                    .collect(),
            ),
            Self::Changing { state } => (
                "The Bureau service is not up yet",
                vec![format!(
                    "Windows reports it as {state}. Board connects when it is up."
                )],
            ),
            Self::Unreachable { reason, running } => (
                "Board cannot reach the Bureau service",
                vec![
                    if *running {
                        "Windows reports the service as running, but the connection failed."
                    } else {
                        "Board could not ask Windows whether the service is running."
                    }
                    .to_owned(),
                    reason.clone(),
                    "Board tries again every 2 seconds.".to_owned(),
                ],
            ),
        };
        (head.to_owned(), lines)
    }

    /// Only a stopped service can be started from here.
    pub fn offers_start(&self) -> bool {
        matches!(self, Self::Stopped { .. })
    }
}

/// A Service Control Manager state in words.
fn state_words(state: &str) -> &str {
    match state {
        "startpending" => "starting",
        "stoppending" => "stopping",
        "pausepending" => "pausing",
        "continuepending" => "resuming",
        other => other,
    }
}

/// The compact status at the right of the top bar: `Service up · Docker healthy`.
pub fn status_line(conn: &Conn, docker: &Value) -> String {
    let service = match conn {
        Conn::Connecting => return "Connecting".to_owned(),
        Conn::Online { build_ok, ping } => {
            let state = ping["state"].as_str().unwrap_or("up");
            if *build_ok {
                format!("Service {state}")
            } else {
                format!("Service {state}, other build")
            }
        }
        Conn::Offline { scm, .. } => {
            return match scm {
                Scm::Running => "Service unreachable",
                Scm::NotInstalled => "Service not installed",
                Scm::NotRunning { state, .. } if state == "stopped" => "Service stopped",
                Scm::NotRunning { .. } => "Service not up",
                Scm::Unknown => "Service offline",
            }
            .to_owned();
        }
    };
    if docker.is_null() {
        return service;
    }
    if docker["engine"]["reachable"] == false {
        return format!("{service} · Docker unreachable");
    }
    let all = docker["containers"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let unwell = all
        .iter()
        .filter(|c| {
            c["state"] != "running"
                || !matches!(c["health"].as_str(), Some("healthy" | "none") | None)
        })
        .count();
    if unwell == 0 {
        format!("{service} · Docker healthy")
    } else {
        format!("{service} · Docker: {unwell} of {} not healthy", all.len())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Feedback {
    pub ok: bool,
    pub text: String,
    /// What it is about (`run:r_51d2`, `start`), so the Runs screen shows it next to that; `None`
    /// shows it only in the bottom bar.
    pub about: Option<String>,
}

/// A destructive click waiting for its second click.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirm {
    pub label: String,
    pub cmd: String,
    pub args: Value,
}

/// The heavy slot is busy: Queue it, or pause the running one and start this.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub preset: String,
    pub args: Value,
    pub blocking: String,
    pub text: String,
}

/// What Karthik has filled in on the open Huddle form, for the form it was filled in against.
#[derive(Default)]
pub struct HuddleForm {
    /// `run.round.hash` of the form the answers belong to: another round, or a form whose questions
    /// changed, starts empty.
    pub key: String,
    pub picks: Vec<logic::Pick>,
    pub search_console: String,
    pub reading: Vec<(String, String)>,
}

/// What the Labelling screen is labelling: one A12 judge's failure mode at a time, or G3 story pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelMode {
    Judge(String),
    Pairs,
}

impl Default for LabelMode {
    fn default() -> Self {
        Self::Judge("wrong_direction".to_owned())
    }
}

impl LabelMode {
    /// The reply tag of this mode's `eval.items` and the request it sends.
    fn request(&self) -> (String, Value) {
        match self {
            Self::Judge(j) => (
                format!("labels:{j}"),
                json!({"kind": "judge", "judge": j, "limit": 10}),
            ),
            Self::Pairs => (
                "labels:pair".to_owned(),
                json!({"kind": "pair", "limit": 10}),
            ),
        }
    }
}

#[derive(Default)]
pub struct Labelling {
    pub mode: LabelMode,
    /// The last `eval.items` reply for `mode`: the next items, every judge's progress and G3's.
    pub data: Value,
}

#[derive(Default)]
pub struct Forms {
    pub huddle: HuddleForm,
    pub preset: String,
    pub args: HashMap<String, String>,
    /// A note per open gate, keyed `<run>.<gate>`.
    pub gate_notes: HashMap<String, String>,
    pub edits: HashMap<String, String>,
    pub note: String,
    pub new_schedule: String,
    pub new_source: String,
    pub secrets: HashMap<&'static str, Entry>,
}

pub struct Board {
    link: Link,
    pub conn: Conn,
    pub screen: Screen,
    pub pref: Preference,
    pub status: Value,
    pub presets: Vec<Value>,
    pub standing: Value,
    pub history: Value,
    pub history_key: Option<String>,
    pub docker: Value,
    /// The last `credential.list` reply: which credentials the service's vault holds (never a value).
    pub credentials: Value,
    pub detail: Option<Value>,
    pub selected_run: Option<String>,
    /// The right pane of Runs shows "Start a run" (and no run is selected).
    pub start_open: bool,
    pub feedback: Option<Feedback>,
    pub confirm: Option<Confirm>,
    pub offer: Option<Offer>,
    pub forms: Forms,
    pub labelling: Labelling,
    /// Toasts raised since the shell last took them.
    pub toasts: Vec<Toast>,
    pub in_flight: usize,
    last_start: Option<(String, Value)>,
    want_status: bool,
    /// A `status` request is out: another is not queued behind it (a slow service would pile up).
    status_out: bool,
    last_status: Instant,
    last_docker: Instant,
}

impl Board {
    pub fn new(link: Link) -> Self {
        let long_ago = Instant::now()
            .checked_sub(Duration::from_secs(3600))
            .unwrap_or_else(Instant::now);
        Self {
            link,
            conn: Conn::Connecting,
            screen: Screen::Runs,
            pref: Preference::System,
            status: Value::Null,
            presets: Vec::new(),
            standing: Value::Null,
            history: Value::Null,
            history_key: None,
            docker: Value::Null,
            credentials: Value::Null,
            detail: None,
            selected_run: None,
            start_open: false,
            feedback: None,
            confirm: None,
            offer: None,
            forms: Forms::default(),
            labelling: Labelling::default(),
            toasts: Vec::new(),
            in_flight: 0,
            last_start: None,
            want_status: false,
            status_out: false,
            last_status: long_ago,
            last_docker: long_ago,
        }
    }

    // ---- Reading ---------------------------------------------------------------------------------

    pub fn online(&self) -> bool {
        matches!(self.conn, Conn::Online { .. })
    }

    /// Board may send H-tier commands: connected, and the same build as the service.
    pub fn can_act(&self) -> bool {
        matches!(self.conn, Conn::Online { build_ok: true, .. })
    }

    pub fn preset(&self, id: &str) -> Option<&Value> {
        self.presets.iter().find(|p| p["id"] == id)
    }

    /// Which credentials are set, in registry order, as the service last said.
    pub fn secrets_set(&self) -> Vec<(&'static news_core::secrets::Secret, bool)> {
        SECRETS
            .iter()
            .map(|s| {
                let set = self.credentials["items"]
                    .as_array()
                    .is_some_and(|l| l.iter().any(|i| i["name"] == s.name && i["set"] == true));
                (s, set)
            })
            .collect()
    }

    pub fn refresh_credentials(&mut self) {
        self.ask("credentials", "credential.list", json!({}));
    }

    // ---- The loop --------------------------------------------------------------------------------

    /// Take what the link has received and send the refreshes that are due.
    pub fn poll(&mut self) {
        while let Some(m) = self.link.try_recv() {
            self.handle(m);
        }
        let now = Instant::now();
        if self.online() {
            let due = self.want_status
                && now.duration_since(self.last_status) > Duration::from_millis(400);
            if due || now.duration_since(self.last_status) > Duration::from_secs(15) {
                self.refresh_status();
            }
            // The top bar's Docker status needs a reading on every screen; the Docker screen a fresh one.
            let every = if self.screen == Screen::Docker { 8 } else { 60 };
            if now.duration_since(self.last_docker) > Duration::from_secs(every) {
                self.refresh_docker();
            }
        }
    }

    fn ask(&mut self, tag: &str, cmd: &str, args: Value) {
        self.in_flight += 1;
        self.link.send(tag, cmd, args);
    }

    pub fn refresh_status(&mut self) {
        if self.status_out {
            // Ask again as soon as the answer is in.
            self.want_status = true;
            return;
        }
        self.want_status = false;
        self.status_out = true;
        self.last_status = Instant::now();
        self.ask("status", "status", json!({}));
        if let Some(run) = self.selected_run.clone() {
            self.ask(&format!("detail:{run}"), "run.show", json!({"run": run}));
        }
    }

    pub fn refresh_docker(&mut self) {
        self.last_docker = Instant::now();
        self.ask("docker", "docker.status", json!({}));
    }

    pub fn refresh_standing(&mut self) {
        self.ask("standing", "standing.get", json!({}));
        let args = self
            .history_key
            .as_ref()
            .map_or_else(|| json!({"limit": 30}), |k| json!({"key": k, "limit": 30}));
        self.ask("history", "standing.history", args);
    }

    fn refresh_all(&mut self) {
        self.ask("presets", "run.presets", json!({}));
        self.refresh_status();
        self.refresh_standing();
        self.refresh_docker();
        self.refresh_credentials();
    }

    pub fn handle(&mut self, m: Msg) {
        match m {
            Msg::Link(LinkState::Online(ping)) => {
                let build_ok = ping["build"] == own_build().as_str();
                let first = !self.online();
                self.conn = Conn::Online { build_ok, ping };
                if !build_ok {
                    self.say(
                        false,
                        "Board and the service are different builds. Restart Board before sending \
                         anything.",
                        None,
                    );
                }
                if first {
                    self.refresh_all();
                }
            }
            Msg::Link(LinkState::Offline(reason)) => {
                let scm = scm_state();
                self.conn = Conn::Offline { reason, scm };
                self.in_flight = 0;
                self.status_out = false;
            }
            Msg::Event { topic, data, .. } => {
                if let Some(t) = toast::from_event(&topic, &data) {
                    self.toasts.push(t);
                }
                match topic.as_str() {
                    "run" | "gate" | "lineup" | "schedule" | "usage" => self.want_status = true,
                    "standing" => self.refresh_standing(),
                    _ => {}
                }
            }
            Msg::Reply {
                tag, cmd, result, ..
            } => {
                self.in_flight = self.in_flight.saturating_sub(1);
                self.reply(&tag, &cmd, result);
            }
        }
    }

    fn reply(&mut self, tag: &str, cmd: &str, result: Result<Value, ErrorInfo>) {
        if let Some(about) = tag.strip_prefix("act:") {
            let about = (!about.is_empty()).then(|| about.to_owned());
            return self.acted(about, cmd, result);
        }
        if tag == "status" {
            self.status_out = false;
        }
        let Ok(d) = result else {
            // A refresh that failed leaves the last good data on screen; the banner says why.
            return;
        };
        match tag {
            "status" => self.status = d,
            "presets" => {
                self.presets = d["items"].as_array().cloned().unwrap_or_default();
                if self.forms.preset.is_empty() {
                    self.forms.preset = self
                        .presets
                        .first()
                        .and_then(|p| p["id"].as_str())
                        .unwrap_or_default()
                        .to_owned();
                }
            }
            "standing" => self.standing = d,
            "history" => self.history = d,
            "docker" => self.docker = d,
            "credentials" => self.credentials = d,
            t if t.strip_prefix("labels:").is_some() && t == self.labelling.mode.request().0 => {
                self.labelling.data = d;
            }
            t if t
                .strip_prefix("detail:")
                .is_some_and(|run| self.selected_run.as_deref() == Some(run)) =>
            {
                self.detail = Some(d);
            }
            _ => {}
        }
    }

    fn acted(&mut self, about: Option<String>, cmd: &str, result: Result<Value, ErrorInfo>) {
        match result {
            Ok(d) => {
                self.feedback = Some(Feedback {
                    ok: true,
                    text: d["text"].as_str().unwrap_or("Done.").to_owned(),
                    about,
                });
                self.offer = None;
                self.confirm = None;
                self.want_status = true;
                match cmd {
                    "standing.set" => {
                        self.forms.edits.clear();
                        self.forms.note.clear();
                        self.refresh_standing();
                    }
                    c if c.starts_with("docker.") => self.refresh_docker(),
                    "form.submit" => {
                        self.forms.huddle = HuddleForm::default();
                        self.refresh_detail();
                    }
                    "eval.label" => self.refresh_labels(),
                    c if c.starts_with("credential.") => self.refresh_credentials(),
                    _ => {}
                }
            }
            Err(e) => {
                // A form that changed, or a label that did not take: show what the service has now.
                match cmd {
                    "form.submit" => self.refresh_detail(),
                    "eval.label" => self.refresh_labels(),
                    _ => {}
                }
                if cmd == "run.start"
                    && let (Some(o), Some((preset, args))) =
                        (logic::queue_offer(&e.details), self.last_start.clone())
                {
                    let blocking = o["blocking"]["short_id"].as_str().unwrap_or_default();
                    self.offer = Some(Offer {
                        preset,
                        args,
                        blocking: blocking.to_owned(),
                        text: e.shown().to_owned(),
                    });
                    return;
                }
                if cmd == "standing.set" && e.code == "conflict" {
                    // Someone changed a setting since Board read them: show the new versions.
                    self.refresh_standing();
                }
                self.feedback = Some(Feedback {
                    ok: false,
                    text: e.shown().to_owned(),
                    about,
                });
            }
        }
    }

    fn say(&mut self, ok: bool, text: impl Into<String>, about: Option<&str>) {
        self.feedback = Some(Feedback {
            ok,
            text: text.into(),
            about: about.map(str::to_owned),
        });
    }

    // ---- Opening ---------------------------------------------------------------------------------

    pub fn open(&mut self, t: &OpenTarget) {
        self.screen = t.screen();
        if self.screen == Screen::Labels {
            self.refresh_labels();
        }
        if let Some(run) = t.run() {
            self.select_run(run);
        }
    }

    pub fn select_run(&mut self, short_id: &str) {
        if self.selected_run.as_deref() == Some(short_id) && !self.start_open {
            return;
        }
        self.start_open = false;
        self.selected_run = Some(short_id.to_owned());
        self.detail = None;
        if self.online() {
            self.ask(
                &format!("detail:{short_id}"),
                "run.show",
                json!({"run": short_id}),
            );
        }
    }

    fn refresh_detail(&mut self) {
        if let Some(run) = self.selected_run.clone() {
            self.ask(&format!("detail:{run}"), "run.show", json!({"run": run}));
        }
    }

    /// Show "Start a run" in the right pane, with `preset` chosen when given.
    pub fn open_start(&mut self, preset: Option<&str>) {
        self.start_open = true;
        self.selected_run = None;
        self.detail = None;
        if let Some(p) = preset
            && p != self.forms.preset
        {
            p.clone_into(&mut self.forms.preset);
            self.forms.args.clear();
        }
    }

    // ---- Actions (H tier: each is one click) -----------------------------------------------------

    /// `false` when nothing was sent: Board is offline or is not the service's build. `about` is
    /// where the answer is shown (see [`Feedback::about`]).
    fn send_h(&mut self, cmd: &str, args: Value, about: Option<&str>) -> bool {
        if !self.can_act() {
            let text = if self.online() {
                "Restart Board: it is not the same build as the service."
            } else {
                "Nothing was sent: Board is not connected to the service."
            };
            self.say(false, text, about);
            return false;
        }
        self.ask(&format!("act:{}", about.unwrap_or_default()), cmd, args);
        true
    }

    pub fn start_run(&mut self, preset: &str, if_busy: Option<&str>) {
        let Some(decl) = self.preset(preset).cloned() else {
            return;
        };
        match logic::start_args(&decl, &self.forms.args) {
            Err(e) => self.say(false, e, Some("start")),
            Ok(args) => self.start_with(preset, args, if_busy),
        }
    }

    /// The status board's suggestion ("Rollcall is due and not scheduled"): start it with the
    /// arguments the service suggested, in the Start pane so its answer shows there.
    pub fn start_suggested(&mut self, preset: &str, args: Value) {
        self.open_start(Some(preset));
        self.start_with(preset, args, None);
    }

    fn start_with(&mut self, preset: &str, args: Value, if_busy: Option<&str>) {
        self.last_start = Some((preset.to_owned(), args.clone()));
        let mut req = json!({"preset": preset, "args": args});
        if let Some(b) = if_busy {
            req["if_busy"] = json!(b);
        }
        self.send_h("run.start", req, Some("start"));
    }

    /// The offer's "Queue it".
    pub fn queue_offered(&mut self) {
        if let Some(o) = self.offer.take() {
            self.start_with(&o.preset, o.args, Some("queue"));
        }
    }

    /// The offer's "Pause the running one and start this".
    pub fn pause_and_start(&mut self) {
        if let Some(o) = self.offer.take() {
            self.send_h(
                "run.start_after_pause",
                json!({"preset": o.preset, "args": o.args, "pause_run": o.blocking}),
                Some("start"),
            );
        }
    }

    /// Answer an open gate (`gate` is the `gateOpen` Board shows): bound to its hash and round.
    pub fn answer_gate(&mut self, gate: &Value, decision: &str) {
        let run = gate["short_id"].as_str().unwrap_or_default();
        let key = format!("{run}.{}", gate["gate"].as_str().unwrap_or_default());
        let about = format!("run:{run}");
        let note = self.forms.gate_notes.get(&key).cloned().unwrap_or_default();
        match logic::gate_answer(gate, decision, &note) {
            Ok((cmd, args)) => {
                self.forms.gate_notes.remove(&key);
                self.send_h(&cmd, args, Some(&about));
            }
            Err(e) => self.say(false, e, Some(&about)),
        }
    }

    // ---- The Huddle form (form.submit) ------------------------------------------------------------

    /// The form the run on screen waits at, if any.
    pub fn open_form(&self) -> Option<logic::FormOpen> {
        self.detail.as_ref().and_then(logic::open_form)
    }

    /// Keep Karthik's answers for the form on screen; a different form starts empty.
    pub fn sync_form(&mut self, open: &logic::FormOpen) {
        let key = format!("{}.{}.{}", open.run, open.round, open.sha);
        if self.forms.huddle.key != key {
            self.forms.huddle = HuddleForm {
                key,
                picks: vec![logic::Pick::Skip; open.questions.len()],
                search_console: String::new(),
                reading: vec![(String::new(), String::new())],
            };
        }
    }

    /// Send the answers as `form.submit`, bound to the round and the hash of the form as shown.
    pub fn submit_form(&mut self) {
        let Some(open) = self.open_form() else {
            self.say(false, "No form is waiting for you here.", None);
            return;
        };
        self.sync_form(&open);
        let about = format!("run:{}", open.run);
        let h = &self.forms.huddle;
        match logic::form_submit(&open, &h.picks, &h.search_console, &h.reading) {
            Ok(args) => {
                self.send_h("form.submit", args, Some(&about));
            }
            Err(e) => self.say(false, e, Some(&about)),
        }
    }

    // ---- Labelling (eval.items, eval.label) -------------------------------------------------------

    /// Ask for the next items of what is being labelled.
    pub fn refresh_labels(&mut self) {
        if self.online() {
            let (tag, args) = self.labelling.mode.request();
            self.ask(&tag, "eval.items", args);
        }
    }

    pub fn choose_labels(&mut self, mode: LabelMode) {
        if self.labelling.mode != mode {
            self.labelling.mode = mode;
            self.labelling.data = Value::Null;
        }
        self.refresh_labels();
    }

    /// The item on screen: the first of the batch.
    pub fn front_label(&self) -> Option<&Value> {
        self.labelling.data["items"].as_array()?.first()
    }

    /// Label the item on screen: `verdict` is Pass for a judge's failure mode, Same for a pair. The item
    /// leaves the screen at once; the reply brings the next batch.
    pub fn label_front(&mut self, verdict: bool) {
        let Some(item) = self
            .front_label()
            .and_then(|i| i["item"].as_str())
            .map(str::to_owned)
        else {
            return;
        };
        let args = match &self.labelling.mode {
            LabelMode::Judge(j) => {
                json!({"kind": "judge", "judge": j, "item": item, "pass": verdict})
            }
            LabelMode::Pairs => json!({"kind": "pair", "item": item, "same": verdict}),
        };
        if self.send_h("eval.label", args, None)
            && let Some(items) = self.labelling.data["items"].as_array_mut()
        {
            items.remove(0);
        }
    }

    /// Put the item on screen at the back of the batch.
    pub fn skip_label(&mut self) {
        if let Some(items) = self.labelling.data["items"].as_array_mut()
            && items.len() > 1
        {
            items.rotate_left(1);
        }
    }

    /// Pause, resume or cancel a run. Cancel asks twice.
    pub fn run_control(&mut self, cmd: &str, run: &str, confirmed: bool) {
        if cmd == "run.cancel" && !confirmed {
            self.confirm = Some(Confirm {
                label: format!("Cancel {run}?"),
                cmd: cmd.to_owned(),
                args: json!({"run": run}),
            });
            return;
        }
        self.send_h(cmd, json!({"run": run}), Some(&format!("run:{run}")));
    }

    pub fn remove_from_lineup(&mut self, run: &str, confirmed: bool) {
        if !confirmed {
            self.confirm = Some(Confirm {
                label: format!("Remove {run} from the Lineup?"),
                cmd: "lineup.cancel".to_owned(),
                args: json!({"run": run}),
            });
            return;
        }
        self.send_h(
            "lineup.cancel",
            json!({"run": run}),
            Some(&format!("run:{run}")),
        );
    }

    /// The second click of a confirmation.
    pub fn confirmed(&mut self) {
        if let Some(c) = self.confirm.take() {
            let about = c.args["run"].as_str().map(|r| format!("run:{r}"));
            self.send_h(&c.cmd, c.args, about.as_deref());
        }
    }

    /// Save every edited setting as one new Standing version.
    pub fn save_settings(&mut self) {
        let items = self.standing["items"].clone();
        let changes = match logic::standing_changes(&items, &self.forms.edits) {
            Ok(c) => c,
            Err(e) => {
                self.say(false, e, None);
                return;
            }
        };
        if changes.is_empty() {
            self.say(true, "Nothing changed.", None);
            return;
        }
        let base = self.standing["version"].as_i64().unwrap_or(0);
        let mut args = json!({"base_version": base, "changes": changes});
        let note = self.forms.note.trim();
        if !note.is_empty() {
            args["note"] = json!(note);
        }
        self.send_h("standing.set", args, None);
    }

    pub fn show_history(&mut self, key: Option<String>) {
        self.history_key = key;
        self.refresh_standing();
    }

    pub fn docker_control(&mut self, name: &str, start: bool) {
        let cmd = if start { "docker.start" } else { "docker.stop" };
        self.send_h(cmd, json!({"container": name}), None);
    }

    /// `service.update`: wait for a safe point, swap the binary, restart.
    pub fn update_service(&mut self) {
        self.send_h("service.update", json!({}), None);
    }

    // ---- Credentials (sent once to the service's vault; ADR 0019 §9) -----------------------------

    pub fn save_secret(&mut self, name: &str) {
        let Some(secret) = news_core::secrets::secret(name) else {
            return;
        };
        let entry = self.forms.secrets.entry(secret.name).or_default();
        match secrets::set_args(secret, entry) {
            Ok(args) => {
                self.send_h("credential.set", args, None);
            }
            Err(t) => self.say(false, t, None),
        }
    }

    pub fn remove_secret(&mut self, name: &str) {
        let Some(secret) = news_core::secrets::secret(name) else {
            return;
        };
        self.send_h("credential.delete", json!({"name": secret.name}), None);
    }

    // ---- The offline banner ----------------------------------------------------------------------

    /// "Start service": ask the Service Control Manager (not the Hotline: there is none yet).
    pub fn start_service(&mut self) {
        match news_win::scm::start(news_win::SERVICE_NAME) {
            Ok(()) => self.say(true, "Starting the Bureau service.", Some("banner")),
            Err(e) => self.say(
                false,
                format!("Could not start the service: {e}."),
                Some("banner"),
            ),
        }
    }
}

/// What the Service Control Manager says about the service, for the offline banner.
fn scm_state() -> Scm {
    match news_win::scm::status(news_win::SERVICE_NAME) {
        Ok(None) => Scm::NotInstalled,
        Ok(Some(s)) if s.running => Scm::Running,
        Ok(Some(s)) => Scm::NotRunning {
            last_error: s
                .exit_code
                .map(|c| news_win::explain_service_exit(c, news_win::recorded_root().as_deref())),
            state: s.state,
        },
        Err(_) => Scm::Unknown,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::link::{BoxStream, Connect};
    use news_core::NewsError;
    use news_hotline::{BoxFut, Bus, Peer, Refusal, Service};
    use std::sync::{Arc, Mutex};

    /// A Hotline service that answers from a table and records every request it was given.
    struct Fake {
        replies: Mutex<HashMap<String, Result<Value, NewsError>>>,
        seen: Mutex<Vec<(String, Value)>>,
        bus: Bus,
    }

    impl Fake {
        fn new() -> Arc<Self> {
            let f = Arc::new(Self {
                replies: Mutex::default(),
                seen: Mutex::default(),
                bus: Bus::default(),
            });
            f.on("service.ping", Ok(ping()));
            f.on(
                "status",
                Ok(json!({"running": [], "waiting": [], "queued": [], "text": "Quiet."})),
            );
            f.on(
                "run.presets",
                Ok(json!({"items": [
                {"id": "edition", "name": "Edition", "args": [
                    {"name": "pages", "type": "integer", "required": false, "default": null,
                     "min": 1, "max": 500, "doc": "", "choices": null}]}]})),
            );
            f.on(
                "standing.get",
                Ok(
                    json!({"version": 3, "created_at": "2026-11-12T10:00:00Z", "items": [
                {"key": "chief.stall_minutes", "type": "integer", "value": 15, "default": 15,
                 "is_set": false, "doc": "", "choices": null, "min": 1, "max": 10080}]}),
                ),
            );
            f.on("standing.history", Ok(json!({"items": []})));
            f.on(
                "docker.status",
                Ok(json!({"engine": {"reachable": true, "reason": null},
                "containers": [], "text": "Docker is running."})),
            );
            f
        }

        fn on(&self, cmd: &str, r: Result<Value, NewsError>) {
            self.replies.lock().unwrap().insert(cmd.to_owned(), r);
        }

        fn sent(&self, cmd: &str) -> Vec<Value> {
            self.seen
                .lock()
                .unwrap()
                .iter()
                .filter(|(c, _)| c == cmd)
                .map(|(_, a)| a.clone())
                .collect()
        }
    }

    fn ping() -> Value {
        json!({"service": "bureau", "state": "up", "reason": null, "version": news_core::VERSION,
               "build": own_build(), "protocol": 1, "pid": 1, "started_at": "2026-11-12T10:00:00Z",
               "settings_version": 3, "time_zone": "UTC", "text": "Bureau service up"})
    }

    impl Service for Fake {
        fn handle<'a>(
            &'a self,
            cmd: &'a str,
            args: Value,
            _p: &'a Peer,
        ) -> BoxFut<'a, Result<Value, NewsError>> {
            Box::pin(async move {
                self.seen.lock().unwrap().push((cmd.to_owned(), args));
                self.replies
                    .lock()
                    .unwrap()
                    .get(cmd)
                    .cloned()
                    .unwrap_or_else(|| Ok(json!({"text": "ok"})))
            })
        }
        fn ready(&self) -> bool {
            true
        }
        fn refused<'a>(&'a self, cmd: &'a str, _p: &'a Peer, _r: Refusal) -> BoxFut<'a, ()> {
            Box::pin(async move {
                self.seen
                    .lock()
                    .unwrap()
                    .push((format!("refused:{cmd}"), Value::Null));
            })
        }
        fn bus(&self) -> &Bus {
            &self.bus
        }
    }

    struct Duplex {
        svc: Arc<Fake>,
        peer: Peer,
    }

    impl Connect for Duplex {
        fn connect(&self) -> BoxFut<'_, Result<BoxStream, String>> {
            Box::pin(async {
                let (client, server) = tokio::io::duplex(1 << 20);
                let svc: Arc<dyn Service> = self.svc.clone();
                tokio::spawn(news_hotline::serve_conn(server, self.peer.clone(), svc));
                Ok(Box::new(client) as BoxStream)
            })
        }
    }

    struct Offline;
    impl Connect for Offline {
        fn connect(&self) -> BoxFut<'_, Result<BoxStream, String>> {
            Box::pin(async { Err("The Bureau service is not running.".to_owned()) })
        }
    }

    fn board(conn: Arc<dyn Connect>) -> Board {
        Board::new(Link::spawn(conn, || {}))
    }

    fn board_on(svc: &Arc<Fake>, peer: Peer) -> Board {
        board(Arc::new(Duplex {
            svc: svc.clone(),
            peer,
        }))
    }

    /// Poll until `cond` holds (the link runs on its own thread).
    fn wait(b: &mut Board, what: &str, cond: impl Fn(&Board) -> bool) {
        for _ in 0..400 {
            b.poll();
            if cond(b) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!(
            "timed out waiting for {what}: {:?} {:?}",
            b.conn, b.feedback
        );
    }

    const SHA: &str = "9c1e5d7a22bb9c1e5d7a22bb9c1e5d7a22bb9c1e5d7a22bb9c1e5d7a22bbaaaa";

    fn open_gate() -> Value {
        json!({"run_id": "11111111-1111-4111-8111-111111111111", "short_id": "r_51d2",
               "preset": "edition", "gate": "plan", "round": 2, "step": "plan",
               "since": "2026-11-12T16:02:11Z", "subject_sha": SHA, "summary": {"text": "Plan"},
               "preview": null, "actions": ["gate.approve", "gate.changes", "gate.reject"]})
    }

    #[test]
    fn connects_checks_the_build_and_loads_the_first_screens() {
        let svc = Fake::new();
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online with data", |b| {
            b.can_act()
                && !b.presets.is_empty()
                && b.standing["version"] == 3
                && !b.status.is_null()
        });
        assert_eq!(b.forms.preset, "edition");
    }

    #[test]
    fn a_service_of_another_build_blocks_every_action() {
        let svc = Fake::new();
        let mut other = ping();
        other["build"] = json!("0.0.0+other");
        svc.on("service.ping", Ok(other));
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.online());
        assert!(!b.can_act());
        b.docker_control("news-otel", true);
        assert!(b.feedback.as_ref().unwrap().text.contains("Restart Board"));
        assert!(svc.sent("docker.start").is_empty());
    }

    #[test]
    fn a_gate_answer_carries_the_hash_and_round_it_showed_and_changes_needs_a_note() {
        let svc = Fake::new();
        svc.on(
            "gate.approve",
            Ok(json!({"text": "Gate plan of r_51d2 approved; the run is running."})),
        );
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.can_act());
        let gate = open_gate();
        b.answer_gate(&gate, "approve");
        wait(&mut b, "feedback", |b| {
            b.feedback.as_ref().is_some_and(|f| f.ok)
        });
        // The hash of what Board showed, not the service's `subject_sha` echoed back.
        let shown =
            news_core::tier::hex(&news_core::tier::gate_sha(&json!({"text": "Plan"}), None));
        assert_ne!(shown, SHA);
        assert_eq!(
            svc.sent("gate.approve"),
            vec![json!({"run": "r_51d2", "gate": "plan", "round": 2, "subject_sha": shown})]
        );
        b.answer_gate(&gate, "changes");
        assert!(!b.feedback.as_ref().unwrap().ok, "no note, nothing sent");
        assert!(svc.sent("gate.changes").is_empty());
        b.forms
            .gate_notes
            .insert("r_51d2.plan".into(), "shorter headline".into());
        svc.on("gate.changes", Ok(json!({"text": "Sent back."})));
        b.answer_gate(&gate, "changes");
        wait(&mut b, "changes sent", |_| {
            !svc.sent("gate.changes").is_empty()
        });
        assert_eq!(svc.sent("gate.changes")[0]["note"], "shorter headline");
    }

    #[test]
    fn the_same_actions_from_the_terminal_are_refused_as_gated() {
        let svc = Fake::new();
        let terminal = Peer {
            client: news_hotline::Client::Other(news_hotline::Refusal::NotBoard),
            ..Peer::board()
        };
        // The server loop admits by peer; here the "Board" is a client that is not `news board`.
        let mut b = board_on(&svc, terminal);
        wait(&mut b, "online", |b| b.online());
        b.run_control("run.pause", "r_51d2", true);
        wait(&mut b, "a refusal", |b| b.feedback.is_some());
        let f = b.feedback.clone().unwrap();
        assert!(!f.ok);
        assert!(f.text.contains("only be taken in Board"), "{f:?}");
        assert!(svc.sent("run.pause").is_empty(), "the service never ran it");
        assert!(
            !svc.sent("refused:run.pause").is_empty()
                || svc
                    .seen
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(c, _)| c.starts_with("refused"))
        );
        // Reads from the terminal still work: the status arrived.
        assert!(!b.status.is_null());
    }

    #[test]
    fn a_busy_heavy_slot_offers_queue_or_pause_and_both_buttons_work() {
        let svc = Fake::new();
        let details = json!({"reason": "queue_offer", "requested": "edition",
                             "blocking": {"run_id": "22222222-2222-4222-8222-222222222222",
                                          "short_id": "r_old1", "preset": "flash", "status": "running", "step": null}});
        svc.on(
            "run.start",
            Err(NewsError::conflict("the heavy slot is busy")
                .with_details(details)
                .with_text("Flash r_old1 is running. Queue it, or pause that one?")),
        );
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online with presets", |b| {
            b.can_act() && !b.presets.is_empty()
        });
        b.forms.args.insert("pages".into(), "40".into());
        b.start_run("edition", None);
        wait(&mut b, "the offer", |b| b.offer.is_some());
        assert_eq!(b.offer.as_ref().unwrap().blocking, "r_old1");
        assert_eq!(
            svc.sent("run.start")[0],
            json!({"preset": "edition", "args": {"pages": 40}})
        );
        svc.on(
            "run.start",
            Ok(json!({"text": "Edition r_new queued, position 1."})),
        );
        b.queue_offered();
        wait(&mut b, "queued", |_| svc.sent("run.start").len() == 2);
        assert_eq!(svc.sent("run.start")[1]["if_busy"], "queue");
        b.offer = Some(Offer {
            preset: "edition".into(),
            args: json!({}),
            blocking: "r_old1".into(),
            text: String::new(),
        });
        b.pause_and_start();
        wait(&mut b, "pause and start", |_| {
            !svc.sent("run.start_after_pause").is_empty()
        });
        assert_eq!(svc.sent("run.start_after_pause")[0]["pause_run"], "r_old1");
    }

    #[test]
    fn cancel_asks_twice_and_one_set_carries_every_edited_setting() {
        let svc = Fake::new();
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online with settings", |b| {
            b.can_act() && b.standing["version"] == 3
        });
        b.run_control("run.cancel", "r_51d2", false);
        assert!(svc.sent("run.cancel").is_empty());
        assert_eq!(b.confirm.as_ref().unwrap().label, "Cancel r_51d2?");
        b.confirmed();
        wait(&mut b, "cancel", |_| !svc.sent("run.cancel").is_empty());
        b.forms
            .edits
            .insert("chief.stall_minutes".into(), "20".into());
        b.forms.note = "longer stall".into();
        b.save_settings();
        wait(&mut b, "set", |_| !svc.sent("standing.set").is_empty());
        assert_eq!(
            svc.sent("standing.set")[0],
            json!({"base_version": 3, "changes": [{"key": "chief.stall_minutes", "value": 20}], "note": "longer stall"})
        );
    }

    #[test]
    fn events_raise_toasts_and_refresh_the_board() {
        let svc = Fake::new();
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.can_act() && !b.status.is_null());
        let before = svc.sent("status").len();
        // Give the event connection a moment to subscribe, then emit a gate event.
        std::thread::sleep(Duration::from_millis(150));
        svc.bus.emit(
            "gate",
            json!({"run_id": "11111111-1111-4111-8111-111111111111", "short_id": "r_51d2",
                   "preset": "edition", "gate": "plan", "round": 1, "state": "open",
                   "subject_sha": SHA, "decision": null,
                   "text": "Edition r_51d2 is waiting for your approval of the plan."}),
        );
        wait(&mut b, "a toast", |b| !b.toasts.is_empty());
        let t = b.toasts.remove(0);
        assert_eq!(t.open.arg(), "gate:r_51d2.plan");
        b.open(&t.open);
        assert_eq!(b.screen, Screen::Runs);
        assert_eq!(b.selected_run.as_deref(), Some("r_51d2"));
        wait(&mut b, "a status refresh", |_| {
            svc.sent("status").len() > before
        });
    }

    #[test]
    fn with_the_service_stopped_board_is_offline_and_sends_nothing() {
        let mut b = board(Arc::new(Offline));
        wait(&mut b, "offline", |b| {
            matches!(b.conn, Conn::Offline { .. })
        });
        let Conn::Offline { reason, .. } = &b.conn else {
            unreachable!()
        };
        assert!(reason.contains("not running"));
        assert!(!b.can_act());
        b.run_control("run.pause", "r_1", true);
        assert!(!b.feedback.as_ref().unwrap().ok);
    }

    #[test]
    fn the_banner_offers_start_only_for_a_stopped_service_and_never_while_it_runs() {
        let offline = |scm: Scm| Conn::Offline {
            reason: "The Hotline pipe is not open.".to_owned(),
            scm,
        };
        let stopped = Banner::of(&offline(Scm::NotRunning {
            state: "stopped".into(),
            last_error: Some("log-on failure".into()),
        }))
        .unwrap();
        assert!(stopped.offers_start());
        assert!(
            stopped
                .lines()
                .1
                .iter()
                .any(|l| l.contains("log-on failure"))
        );
        for scm in [
            Scm::Running,
            Scm::Unknown,
            Scm::NotInstalled,
            Scm::NotRunning {
                state: "startpending".into(),
                last_error: None,
            },
        ] {
            let b = Banner::of(&offline(scm.clone())).unwrap();
            assert!(!b.offers_start(), "{scm:?}");
            let (head, lines) = b.lines();
            let all = format!("{head} {}", lines.join(" "));
            assert!(!all.contains("is stopped"), "{scm:?}: {all}");
            if scm == Scm::Running {
                assert!(all.contains("reports the service as running"));
                assert!(
                    all.contains("The Hotline pipe is not open."),
                    "the reason is shown"
                );
            }
        }
        assert_eq!(
            Banner::of(&offline(Scm::NotRunning {
                state: "stoppending".into(),
                last_error: None
            })),
            Some(Banner::Changing {
                state: "stopping".into()
            })
        );
        assert_eq!(Banner::of(&Conn::Connecting), Some(Banner::Connecting));
        let up = |build_ok| Conn::Online {
            build_ok,
            ping: ping(),
        };
        assert_eq!(Banner::of(&up(true)), None);
        assert_eq!(Banner::of(&up(false)), Some(Banner::OtherBuild));
    }

    #[test]
    fn the_status_line_names_the_service_and_dockers_health() {
        let up = Conn::Online {
            build_ok: true,
            ping: ping(),
        };
        let docker = |containers: Value| json!({"engine": {"reachable": true, "reason": null}, "containers": containers});
        let healthy = docker(json!([
            {"name": "a", "state": "running", "health": "healthy"},
            {"name": "b", "state": "running", "health": "none"}]));
        assert_eq!(status_line(&up, &healthy), "Service up · Docker healthy");
        let one_down = docker(json!([
            {"name": "a", "state": "running", "health": "unhealthy"},
            {"name": "b", "state": "exited", "health": "none"},
            {"name": "c", "state": "running", "health": "healthy"}]));
        assert_eq!(
            status_line(&up, &one_down),
            "Service up · Docker: 2 of 3 not healthy"
        );
        assert_eq!(
            status_line(&up, &json!({"engine": {"reachable": false}})),
            "Service up · Docker unreachable"
        );
        assert_eq!(status_line(&up, &Value::Null), "Service up");
        let gone = Conn::Offline {
            reason: String::new(),
            scm: Scm::NotRunning {
                state: "stopped".into(),
                last_error: None,
            },
        };
        assert_eq!(
            status_line(&gone, &healthy),
            "Service stopped",
            "no stale Docker"
        );
        assert_eq!(status_line(&Conn::Connecting, &healthy), "Connecting");
    }

    #[test]
    fn an_answer_is_shown_next_to_what_it_is_about() {
        let svc = Fake::new();
        svc.on(
            "run.pause",
            Err(NewsError::conflict("not running").with_text("r_51d2 is not running.")),
        );
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online with presets", |b| {
            b.can_act() && !b.presets.is_empty()
        });
        b.run_control("run.pause", "r_51d2", true);
        wait(&mut b, "the refusal", |b| b.feedback.is_some());
        let f = b.feedback.clone().unwrap();
        assert_eq!((f.ok, f.about.as_deref()), (false, Some("run:r_51d2")));
        // A form error is anchored too, before anything is sent.
        b.forms.args.insert("pages".into(), "zero".into());
        b.open_start(Some("edition"));
        b.forms.args.insert("pages".into(), "zero".into());
        b.start_run("edition", None);
        let f = b.feedback.clone().unwrap();
        assert_eq!((f.ok, f.about.as_deref()), (false, Some("start")));
        assert!(svc.sent("run.start").is_empty());
        // Selecting a run closes the Start pane; opening Start clears the selection.
        b.select_run("r_51d2");
        assert!(!b.start_open && b.selected_run.is_some());
        b.open_start(None);
        assert!(b.start_open && b.selected_run.is_none());
        assert_eq!(b.forms.preset, "edition");
    }

    #[test]
    fn a_secret_crosses_the_hotline_once_in_credential_set_and_nowhere_else() {
        let svc = Fake::new();
        svc.on(
            "credential.set",
            Ok(
                json!({"name": "write-api-key", "set": true, "changed_at": "2026-12-01T10:00:00Z",
                      "text": "Write API key saved in the service's vault."}),
            ),
        );
        svc.on(
            "credential.list",
            Ok(json!({"items": [{"name": "write-api-key", "label": "Write API key", "used_by": "Press",
                                 "set": true, "changed_at": "2026-12-01T10:00:00Z"}],
                      "text": "1 of 5 credentials set."})),
        );
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.can_act());
        let sentinel = "sentinel-secret-7f3a9c";
        b.forms
            .secrets
            .entry("write-api-key")
            .or_default()
            .buffer()
            .push_str(sentinel);
        b.save_secret("write-api-key");
        wait(&mut b, "the reply", |b| b.feedback.is_some());
        assert!(b.feedback.as_ref().unwrap().ok);
        assert!(!b.feedback.as_ref().unwrap().text.contains(sentinel));
        assert!(!format!("{:?}", b.forms.secrets).contains(sentinel));
        wait(&mut b, "the list", |b| {
            b.secrets_set()
                .iter()
                .any(|(s, set)| s.name == "write-api-key" && *set)
        });
        b.remove_secret("write-api-key");
        wait(&mut b, "credential.delete", |_| {
            !svc.sent("credential.delete").is_empty()
        });
        // The value went once, in credential.set, and in no other request.
        assert_eq!(
            svc.sent("credential.set"),
            [json!({"name": "write-api-key", "value": sentinel})]
        );
        let others: Vec<String> = svc
            .seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(c, _)| c != "credential.set")
            .map(|(c, a)| format!("{c} {a}"))
            .collect();
        assert!(!others.join(" ").contains(sentinel), "{others:?}");
    }

    /// `run.show` for a Huddle run waiting at its calibration form. The service's own `form_sha` is
    /// deliberately wrong: Board must send the hash of the form it shows.
    fn huddle_detail() -> Value {
        let form = json!({"text": "2 pairwise questions: which story deserved a page first?",
            "questions": [
              {"a": {"story_id": 4, "title": "Fed holds", "total": 71.2},
               "b": {"story_id": 9, "title": "Apple results", "total": 64.0}},
              {"a": {"story_id": 12, "title": "RBI cuts", "total": 58.1},
               "b": {"story_id": 3, "title": "US CPI", "total": 80.5}}]});
        json!({"run": {"short_id": "r_hud1", "preset": "huddle", "status": "waiting_approval"},
               "steps": [{"seq": 2, "id": "calibration", "title": "Ranking calibration", "kind": "form",
                          "status": "running",
                          "summary": {"text": "2 pairwise questions", "round": 1,
                                      "form_sha": SHA, "form": form}}],
               "text": "Huddle r_hud1 waits for your answers."})
    }

    fn form_sha_of(detail: &Value) -> String {
        news_core::tier::hex(&news_core::tier::form_sha(
            &detail["steps"][0]["summary"]["form"],
        ))
    }

    #[test]
    fn the_huddle_form_is_answered_with_the_round_and_hash_it_showed() {
        let svc = Fake::new();
        let detail = huddle_detail();
        svc.on("run.show", Ok(detail.clone()));
        svc.on(
            "form.submit",
            Ok(json!({"text": "Form huddle.calibration of r_hud1 submitted; the run is running."})),
        );
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.can_act());
        b.open(&crate::args::OpenTarget::parse("huddle:r_hud1").unwrap());
        wait(&mut b, "the run's form", |b| b.open_form().is_some());
        let open = b.open_form().unwrap();
        assert_eq!(open.questions.len(), 2);
        b.sync_form(&open);
        b.forms.huddle.picks[0] = logic::Pick::A;
        b.forms.huddle.picks[1] = logic::Pick::B;
        b.forms.huddle.search_console = "No coverage problems".into();
        b.forms.huddle.reading[0] = ("2026/11/us-cpi".into(), "Reads well".into());
        b.submit_form();
        wait(&mut b, "the answer", |_| {
            !svc.sent("form.submit").is_empty()
        });
        let shown = form_sha_of(&detail);
        assert_ne!(shown, SHA, "the service's own hash is not what Board sends");
        assert_eq!(
            svc.sent("form.submit"),
            vec![
                json!({"run": "r_hud1", "form": "huddle.calibration", "round": 1, "form_sha": shown,
                        "answer": {"labels": [{"a": 4, "b": 9, "winner": "a"}, {"a": 12, "b": 3, "winner": "b"}],
                                   "search_console": "No coverage problems",
                                   "reading": [{"page": "2026/11/us-cpi", "note": "Reads well"}]}})
            ]
        );
        wait(&mut b, "the form to be cleared", |b| {
            b.forms.huddle.key.is_empty()
        });
        assert!(b.feedback.as_ref().unwrap().ok);
    }

    #[test]
    fn a_form_that_changed_is_refused_and_loaded_again() {
        let svc = Fake::new();
        svc.on("run.show", Ok(huddle_detail()));
        svc.on(
            "form.submit",
            Err(
                NewsError::gated("form huddle.calibration holds a different form")
                    .with_text("The questions have changed since Board showed them."),
            ),
        );
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.can_act());
        b.select_run("r_hud1");
        wait(&mut b, "the form", |b| b.open_form().is_some());
        b.submit_form();
        wait(&mut b, "the refusal", |b| b.feedback.is_some());
        assert!(!b.feedback.as_ref().unwrap().ok);
        assert!(b.feedback.as_ref().unwrap().text.contains("have changed"));
        let before = svc.sent("run.show").len();
        wait(&mut b, "the run is read again", |_| {
            svc.sent("run.show").len() > before
        });
    }

    #[test]
    fn the_form_from_a_terminal_is_refused_as_gated_and_nothing_is_stored() {
        let svc = Fake::new();
        svc.on("run.show", Ok(huddle_detail()));
        let terminal = Peer {
            client: news_hotline::Client::Other(news_hotline::Refusal::NotBoard),
            ..Peer::board()
        };
        let mut b = board_on(&svc, terminal);
        wait(&mut b, "online", |b| b.online());
        b.select_run("r_hud1");
        wait(&mut b, "the form", |b| b.open_form().is_some());
        b.submit_form();
        wait(&mut b, "a refusal", |b| b.feedback.is_some());
        assert!(
            b.feedback
                .as_ref()
                .unwrap()
                .text
                .contains("only be taken in Board")
        );
        assert!(svc.sent("form.submit").is_empty());
    }

    fn judge_items() -> Value {
        json!({"kind": "judge", "judge": "wrong_direction",
               "items": [{"item": "jaaaa", "text": "Revenue rose to a record.", "facts": ["Revenue: 7 USD (2026)"]},
                         {"item": "jbbbb", "text": "Profit fell.", "facts": []}],
               "judges": [{"id": "wrong_direction", "name": "Wrong direction", "question": "Q?",
                           "labelled": 0, "waiting": 2, "target": 100}],
               "pairs": {"labelled": 0, "waiting": 1, "target": 200}, "text": "x"})
    }

    #[test]
    fn a_judge_label_is_sent_for_the_item_on_screen_and_the_next_one_shows_at_once() {
        let svc = Fake::new();
        svc.on("eval.items", Ok(judge_items()));
        svc.on(
            "eval.label",
            Ok(
                json!({"kind": "judge", "item": "jaaaa", "labelled": 1, "target": 100,
                      "text": "Wrong direction: 1 of 100 labelled."}),
            ),
        );
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.can_act());
        b.open(&crate::args::OpenTarget::parse("labels").unwrap());
        wait(&mut b, "the items", |b| b.front_label().is_some());
        assert_eq!(b.front_label().unwrap()["item"], "jaaaa");
        b.label_front(true);
        assert_eq!(
            b.front_label().unwrap()["item"],
            "jbbbb",
            "the next item shows before the reply"
        );
        wait(&mut b, "the label", |_| !svc.sent("eval.label").is_empty());
        assert_eq!(
            svc.sent("eval.label"),
            vec![
                json!({"kind": "judge", "judge": "wrong_direction", "item": "jaaaa", "pass": true})
            ]
        );
        wait(&mut b, "its feedback", |b| b.feedback.is_some());
        assert!(b.feedback.as_ref().unwrap().text.contains("1 of 100"));
        // A fail on the next item, then skipping goes round the batch.
        b.label_front(false);
        wait(&mut b, "two labels", |_| svc.sent("eval.label").len() == 2);
        assert_eq!(svc.sent("eval.label")[1]["pass"], false);
        // Items are asked for again after each label, so the screen never runs dry on its own.
        wait(&mut b, "a refresh", |_| svc.sent("eval.items").len() >= 3);
    }

    #[test]
    fn a_pair_label_says_same_or_different_and_each_mode_asks_for_its_own_items() {
        let svc = Fake::new();
        svc.on("eval.items", Ok(judge_items()));
        let mut b = board_on(&svc, Peer::board());
        wait(&mut b, "online", |b| b.can_act());
        b.choose_labels(LabelMode::Pairs);
        wait(&mut b, "a pair request", |_| {
            svc.sent("eval.items").iter().any(|a| a["kind"] == "pair")
        });
        svc.on(
            "eval.items",
            Ok(json!({"kind": "pair", "judge": null,
                      "items": [{"item": "g3-c7-s12", "a": {"title": "Fed holds"}, "b": {"title": "Fed decision"}}],
                      "judges": [], "pairs": {"labelled": 0, "waiting": 1, "target": 200}, "text": "x"})),
        );
        b.refresh_labels();
        wait(&mut b, "the pair", |b| {
            b.front_label().is_some_and(|i| i["item"] == "g3-c7-s12")
        });
        b.label_front(true);
        wait(&mut b, "the label", |_| !svc.sent("eval.label").is_empty());
        assert_eq!(
            svc.sent("eval.label"),
            vec![json!({"kind": "pair", "item": "g3-c7-s12", "same": true})]
        );
    }

    #[test]
    fn a_label_from_a_terminal_is_refused_as_gated_and_the_item_comes_back() {
        let svc = Fake::new();
        svc.on("eval.items", Ok(judge_items()));
        let terminal = Peer {
            client: news_hotline::Client::Other(news_hotline::Refusal::NotBoard),
            ..Peer::board()
        };
        let mut b = board_on(&svc, terminal);
        wait(&mut b, "online", |b| b.online());
        b.refresh_labels();
        wait(&mut b, "the items", |b| b.front_label().is_some());
        // Reading the items is allowed from a terminal; labelling is not.
        b.label_front(true);
        wait(&mut b, "a refusal", |b| b.feedback.is_some());
        assert!(
            b.feedback
                .as_ref()
                .unwrap()
                .text
                .contains("only be taken in Board")
        );
        assert!(svc.sent("eval.label").is_empty());
        wait(&mut b, "the item back on screen", |b| {
            b.front_label().is_some_and(|i| i["item"] == "jaaaa")
        });
    }
}
