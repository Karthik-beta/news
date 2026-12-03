//! The tools (ADR 0020). Reads pass straight to the Hotline commands Board reads; the four actions are
//! the only ones the service lets an agent client send (`news_hotline::AGENT_COMMANDS`, plus jobs
//! retry, which runs the terminal's `news jobs retry` with its 50-job limit). Nothing here reaches
//! credentials, Standing, the service or home publication, and the service enforces that again.

use crate::Backend;
use news_core::NewsError;
use news_core::tier::{gate_sha, hex};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

/// A successful tool call: the text the model reads, and the structured result.
pub struct Out {
    pub text: String,
    pub data: Value,
}

/// `Err` is the failure text, in words, with the hint (reported as a tool error, not a protocol one).
pub type Outcome = Result<Out, String>;

const RUN: &str =
    r"^(r_[a-z0-9]{4,16}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$";
const GATE: &str = r"^[a-z]+(:[A-Za-z0-9_.-]{1,64})?$";
const WORD: &str = r"^[A-Za-z0-9_-]{1,64}$";
/// Rows kept per section of an events summary.
const EVENT_ROWS: usize = 50;

struct Def {
    name: &'static str,
    title: &'static str,
    description: String,
    schema: Value,
    read_only: bool,
    destructive: bool,
    validator: jsonschema::Validator,
}

fn obj(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

fn defs() -> &'static [Def] {
    static DEFS: OnceLock<Vec<Def>> = OnceLock::new();
    DEFS.get_or_init(|| {
        let run = json!({"type": "string", "pattern": RUN, "description": "A run's short id (r_a7k2) or its uuid"});
        let limit = json!({"type": "integer", "minimum": 1, "maximum": 100});
        let none = obj(json!({}), &[]);
        let all: Vec<(&str, &str, &str, Value, bool, bool)> = vec![
            ("bureau_status", "Bureau status", "What the Bureau is doing now: the service's state, the heavy slot, what runs, what waits for an answer, what is queued or due, and what is wrong (red sources, dead jobs, failed runs, refused commands).", none.clone(), true, false),
            ("runs_list", "List runs", "Recent runs, newest first, each with its status, step and progress.",
                obj(json!({"active": {"type": "boolean", "description": "Only runs that are not finished"}, "preset": {"type": "string"}, "limit": limit, "cursor": {"type": "string", "description": "next_cursor of the previous page"}}), &[]), true, false),
            ("run_get", "Get a run", "One run in full: arguments, Budget, steps, its gates (each with the subject shown for approval), the newest AI calls and its Wrap.", obj(json!({"run": run}), &["run"]), true, false),
            ("lineup_list", "The Lineup", "The queue of runs waiting for the heavy slot, in order, and who holds the slot.", none.clone(), true, false),
            ("presets_list", "List presets", "Every preset with its steps, gates and the arguments run_start accepts (name, type, required, default, choices).", none.clone(), true, false),
            ("sources_list", "List sources", "Every source with its health, whether its key and contact are set (never the values), last fetch and last error.", none.clone(), true, false),
            ("usage_history", "AI usage", "AI calls, tokens and the recorded API-equivalent cost per local day and preset, with the daily cap.", obj(json!({"days": {"type": "integer", "minimum": 1, "maximum": 90, "description": "Local days ending today; default 7"}}), &[]), true, false),
            ("home_versions", "Home page versions", "The published home page curations, newest first, with the run that made each and which is live.", obj(json!({"limit": limit}), &[]), true, false),
            ("gates_list", "Gates waiting", "Gates waiting for an answer: run, gate, round, since and the summary line. Use gate_get to read a subject before answering.", none.clone(), true, false),
            ("gate_get", "Read a gate", "The open gates of a run with their whole subject (summary and preview) and its subject_sha. gate_answer works only with a subject_sha this tool returned, so the subject is read before it is answered. Pass gate and round to read an answered one.",
                obj(json!({"run": run, "gate": {"type": "string", "pattern": GATE}, "round": {"type": "integer", "minimum": 1}}), &["run"]), true, false),
            ("jobs_dead", "Dead jobs", "Dead jobs grouped by error class and fingerprint (from PostgreSQL, as `news jobs dead`).", obj(json!({"class": {"type": "string", "pattern": r"^[a-z_]{1,32}$"}}), &[]), true, false),
            ("events_summary", "Events summary", "What a deployment recorded: step timeline, failed jobs and calls, AI calls, request latency, slowest operations (ClickHouse, as `bun run local:events`). Defaults to the local deployment.",
                obj(json!({"since": {"type": "string", "pattern": r"^[1-9][0-9]{0,3}[mhd]$", "description": "Window like 30m, 2h, 7d; default 24h"}, "deployment": {"type": "string", "pattern": WORD, "description": "local (default) or live"}, "run": {"type": "string", "pattern": WORD, "description": "A run's short id or uuid"}}), &[]), true, false),
            ("run_start", "Start a run", "Start a preset run (presets_list). Arguments are checked against the preset's declaration. If the heavy slot is busy the error offers a queue; call again with if_busy set to queue to join the Lineup.",
                obj(json!({"preset": {"type": "string"}, "args": {"type": "object", "description": "The preset's arguments by name; {} for none"}, "if_busy": {"enum": ["offer", "queue"]}}), &["preset"]), false, false),
            ("run_cancel", "Cancel a run", "Cancel a running or queued run. A running run stops after its work in flight and ends cancelled.", obj(json!({"run": run}), &["run"]), false, true),
            ("gate_answer", "Answer a gate", "Approve, request changes to (note required) or reject an open gate, bound to the subject_sha gate_get returned. Works only when the service runs the local deployment; on live approvals are Board-only.",
                obj(json!({"run": run, "gate": {"type": "string", "pattern": GATE}, "round": {"type": "integer", "minimum": 1}, "decision": {"enum": ["approve", "changes", "reject"]},
                           "subject_sha": {"type": "string", "pattern": "^[0-9a-f]{64}$"}, "note": {"type": "string", "maxLength": 4000}}), &["run", "gate", "round", "decision", "subject_sha"]), false, true),
            ("jobs_retry", "Retry dead jobs", "Requeue dead jobs: one by job id, or every dead job of an error class when there are at most 50 (more is Board's or Salvage's).",
                json!({"type": "object", "properties": {"job": {"type": "integer", "minimum": 1}, "class": {"type": "string", "pattern": r"^[a-z_]{1,32}$"}},
                       "oneOf": [{"required": ["job"]}, {"required": ["class"]}], "additionalProperties": false}), false, true),
        ];
        all.into_iter()
            .filter_map(|(name, title, description, schema, read_only, destructive)| {
                let validator = jsonschema::draft202012::options().build(&schema).ok()?;
                Some(Def { name, title, description: description.to_owned(), schema, read_only, destructive, validator })
            })
            .collect()
    })
}

/// `tools/list`.
pub fn list() -> Vec<Value> {
    defs()
        .iter()
        .map(|d| {
            json!({"name": d.name, "title": d.title, "description": d.description, "inputSchema": d.schema,
                   "annotations": {"readOnlyHint": d.read_only, "destructiveHint": d.destructive,
                                   "idempotentHint": d.read_only, "openWorldHint": false}})
        })
        .collect()
}

/// A failure in words: what happened, what the service said to Karthik, the hint, and the code.
pub fn words(e: &NewsError) -> String {
    let mut s = e.message.clone();
    if let Some(t) = e.text.as_deref().filter(|t| *t != e.message) {
        s = format!("{s}. {t}");
    }
    if let Some(h) = &e.hint {
        s = format!("{s} Hint: {h}.");
    }
    format!("{s} ({})", e.code)
}

pub struct Tools {
    backend: Arc<dyn Backend>,
    /// Gate subjects `gate_get` has returned this session: `run|gate|round|subject_sha`, under both of
    /// the run's names. `gate_answer` accepts nothing else.
    shown: Mutex<HashSet<String>>,
}

type R<T> = Result<T, String>;

impl Tools {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self {
            backend,
            shown: Mutex::default(),
        }
    }

    /// `None` for a name that is no tool.
    pub async fn call(&self, name: &str, args: Value) -> Option<Outcome> {
        let def = defs().iter().find(|d| d.name == name)?;
        if let Some(e) = def.validator.iter_errors(&args).next() {
            return Some(Err(format!(
                "Invalid arguments for {name}: {} at {}",
                e,
                e.instance_path()
            )));
        }
        Some(self.run(name, args).await)
    }

    async fn hot(&self, op: &str, args: Value) -> R<Value> {
        self.backend.call(op, args).await.map_err(|e| words(&e))
    }

    async fn read(&self, op: &str, args: Value) -> Outcome {
        Ok(out(self.hot(op, args).await?))
    }

    async fn run(&self, name: &str, a: Value) -> Outcome {
        match name {
            "bureau_status" => self.read("status", json!({})).await,
            "runs_list" => self.read("run.list", a).await,
            "run_get" => self.read("run.show", a).await,
            "lineup_list" => self.read("lineup.list", json!({})).await,
            "presets_list" => self.read("run.presets", json!({})).await,
            "sources_list" => self.read("sources.list", json!({})).await,
            "usage_history" => self.read("usage.history", a).await,
            "home_versions" => self.read("home.list", a).await,
            "jobs_dead" => self.read("jobs.dead", a).await,
            "events_summary" => {
                let mut d = self.hot("events.summary", a).await?;
                let mut cut = Map::new();
                for (k, v) in d.as_object_mut().into_iter().flatten() {
                    if let Some(rows) = v.as_array_mut().filter(|r| r.len() > EVENT_ROWS) {
                        cut.insert(k.clone(), json!(rows.len()));
                        rows.truncate(EVENT_ROWS);
                    }
                }
                if !cut.is_empty() {
                    d["truncated_sections"] = Value::Object(cut);
                }
                Ok(out(d))
            }
            "gates_list" => self.gates_list().await,
            "gate_get" => self.gate_get(&a).await,
            "run_start" => self.run_start(&a).await,
            "run_cancel" => self.read("run.cancel", a).await,
            "gate_answer" => self.gate_answer(&a).await,
            "jobs_retry" => {
                let d = self.hot("jobs.retry", a).await?;
                let n = |k: &str| d[k].as_array().map_or(0, Vec::len);
                let text = format!(
                    "Requeued {} dead jobs; skipped {}.",
                    n("requeued"),
                    n("skipped")
                );
                Ok(Out { text, data: d })
            }
            _ => unreachable!("every listed tool is handled"),
        }
    }

    async fn gates_list(&self) -> Outcome {
        let d = self.hot("status", json!({})).await?;
        let waiting = d["waiting"].as_array().cloned().unwrap_or_default();
        let (mut items, mut board) = (Vec::new(), 0);
        for w in &waiting {
            let g = &w["gate"];
            if w["kind"] != "gate" || g.is_null() {
                board += 1;
                continue;
            }
            items.push(json!({"run": w["short_id"], "run_id": w["run_id"], "preset": w["preset"], "gate": g["gate"],
                              "round": g["round"], "since": g["since"], "summary": g["summary"]["text"]}));
        }
        let mut text: Vec<String> = items
            .iter()
            .map(|i| {
                let s = |k: &str| i[k].as_str().unwrap_or_default().to_owned();
                format!(
                    "{} {}: gate {} round {} since {}: {}",
                    s("run"),
                    s("preset"),
                    s("gate"),
                    i["round"],
                    s("since"),
                    s("summary")
                )
            })
            .collect();
        if text.is_empty() {
            text.push("No gate is waiting.".into());
        }
        if board > 0 {
            text.push(format!(
                "{board} more wait for Board (a form, or a paused run)."
            ));
        }
        Ok(Out {
            text: text.join("\n"),
            data: json!({"items": items, "needs_board": board}),
        })
    }

    async fn gate_get(&self, a: &Value) -> Outcome {
        let d = self.hot("run.show", json!({"run": a["run"]})).await?;
        let (rid, sid) = (
            d["run"]["run_id"].as_str().unwrap_or_default(),
            d["run"]["short_id"].as_str().unwrap_or_default(),
        );
        let (want_gate, want_round) = (a["gate"].as_str(), a["round"].as_i64());
        let (mut gates, mut text) = (Vec::new(), Vec::new());
        for g in d["gates"].as_array().into_iter().flatten() {
            let open = g["answered_at"].is_null();
            let named = want_gate.is_some_and(|w| g["gate"] == w);
            if !(named || want_gate.is_none() && open)
                || want_round.is_some_and(|r| g["round"] != r)
            {
                continue;
            }
            // The hash is computed here from the subject returned, as Board computes it from what it
            // shows; a service claim that differs is reported and never remembered.
            let local = hex(&gate_sha(&g["summary"], Some(&g["preview"])));
            let verified = g["subject_sha"] == local.as_str();
            if verified && open {
                let mut shown = self
                    .shown
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                for r in [rid, sid] {
                    shown.insert(format!(
                        "{r}|{}|{}|{local}",
                        g["gate"].as_str().unwrap_or_default(),
                        g["round"]
                    ));
                }
            }
            let mut item = g.clone();
            item["subject_sha_verified"] = json!(verified);
            text.push(format!(
                "Gate {} round {} of {sid} ({}), opened {}.\n{}\nsubject_sha: {}\nsummary: {}\npreview: {}",
                g["gate"].as_str().unwrap_or_default(),
                g["round"],
                if open { "open".to_owned() } else { format!("answered: {}", g["decision"].as_str().unwrap_or_default()) },
                g["opened_at"].as_str().unwrap_or_default(),
                g["summary"]["text"].as_str().unwrap_or_default(),
                if verified { local } else { "NOT VERIFIED: the service's subject_sha does not match the subject; do not answer this gate".to_owned() },
                g["summary"],
                g["preview"],
            ));
            gates.push(item);
        }
        if text.is_empty() {
            text.push(format!("{sid} has no open gate."));
        }
        Ok(Out {
            text: text.join("\n\n"),
            data: json!({"run_id": rid, "short_id": sid, "preset": d["run"]["preset"], "gates": gates}),
        })
    }

    async fn run_start(&self, a: &Value) -> Outcome {
        let preset = a["preset"].as_str().unwrap_or_default();
        let p = news_chief::presets::preset(preset).ok_or_else(|| {
            format!("No preset {preset:?}. Hint: presets_list shows them. (usage)")
        })?;
        let args = a["args"].as_object().cloned().unwrap_or_default();
        p.resolve_args(&args).map_err(|e| words(&e))?;
        let mut req = json!({"preset": preset, "args": args});
        if let Some(b) = a.get("if_busy") {
            req["if_busy"] = b.clone();
        }
        self.read("run.start", req).await
    }

    async fn gate_answer(&self, a: &Value) -> Outcome {
        let s = |k: &str| a[k].as_str().unwrap_or_default().to_owned();
        let (run, gate, sha) = (s("run"), s("gate"), s("subject_sha"));
        let key = format!("{run}|{gate}|{}|{sha}", a["round"]);
        if !self
            .shown
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(&key)
        {
            return Err(format!(
                "That subject has not been read in this session. Hint: call gate_get for run {run}, read the subject, then answer with the subject_sha it returns for gate {gate} round {}. (precondition)",
                a["round"]
            ));
        }
        let (cmd, note) = match a["decision"].as_str() {
            Some("approve") => ("gate.approve", a.get("note")),
            Some("reject") => ("gate.reject", a.get("note")),
            _ => ("gate.changes", a.get("note")),
        };
        if cmd == "gate.changes"
            && !note
                .and_then(Value::as_str)
                .is_some_and(|n| !n.trim().is_empty())
        {
            return Err("Requesting changes needs a note saying what to change. (usage)".into());
        }
        let mut req = json!({"run": run, "gate": gate, "round": a["round"], "subject_sha": sha});
        if let Some(n) = note {
            req["note"] = n.clone();
        }
        let r = self.backend.call(cmd, req).await;
        // Answered, or the subject moved on: either way what was read is spent.
        if r.as_ref()
            .map_or_else(|e| e.code == news_core::ErrorCode::Gated, |_| true)
        {
            self.shown
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .retain(|k| !k.ends_with(&format!("|{sha}")));
        }
        r.map(out).map_err(|e| words(&e))
    }
}

/// The reply's own `text` (rendered by code in the Bureau), else its JSON, with the whole reply as the
/// structured result.
fn out(data: Value) -> Out {
    let text = data["text"]
        .as_str()
        .map_or_else(|| data.to_string(), str::to_owned);
    Out { text, data }
}
