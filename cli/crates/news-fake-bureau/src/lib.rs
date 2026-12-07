//! A fake Bureau service for Board's CI and screenshots (ADR 0019 §7.4).
//!
//! [`FixtureService`] implements `news_hotline::Service`, so the real `news_hotline::serve_conn` runs each
//! connection: framing, the command table, argument validation, H-tier admission and the "service not
//! up" reply are the real ones and cannot drift. Only what a handler would answer comes from
//! `contracts/hotline/fixtures/` (embedded at build time). Nothing has side effects: an H-tier command
//! answers with its fixture reply and every later read is unchanged.
//!
//! # Which fixture answers
//!
//! Fixture cases the frame layer produces itself (`request_invalid`, the `not_from_board` refusals and
//! `service_not_up`) are never used. Of the rest, for one command:
//!
//! 1. The pool is the cases whose `args` equal the request's as JSON. If none do, a read command uses all
//!    of its cases (so Board's screens render whatever page size or filter they ask for), except
//!    `run.show`, which uses the cases about the run asked for (short id or uuid) and is `not_found`
//!    when there are none, as the real service answers. An H-tier
//!    request that matches a fixture but for its `subject_sha` or `form_sha` gets the command's `gated`
//!    case (`subject_changed`, `form_changed`), as the real service answers a hash that is not the
//!    current one; any other H-tier mismatch is `usage` with `details.fixture_args`.
//! 2. `failures` takes the first error case (exact matches first, then any) when the command has one,
//!    unless the scenario names a case for the command (`run.list` and `run.show` show the failed run).
//! 3. A case the scenario names for the command (`quiet`'s empty states, `failures`' failed run,
//!    `service-down`'s ping).
//! 4. Otherwise the first success case in the pool, then the first case.

use news_core::{ErrorCode, NewsError};
use news_hotline::{BoxFut, Bus, Peer, Refusal, Service, Tier, contracts};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

include!(concat!(env!("OUT_DIR"), "/fixtures.rs"));

/// Every fake pipe starts with this, the only prefix Board's `Fixture` build accepts for `--pipe`.
pub const PIPE_PREFIX: &str = "news-hotline-test-";
const PIPE_NS: &str = r"\\.\pipe\";
const RUN_SHOW: &str = "run.show";
/// The pause before each replayed event, so the subscriber is listening.
const EVENT_GAP: Duration = Duration::from_millis(200);

pub const USAGE: &str = "usage: news-fake-bureau [--pipe news-hotline-test-<letters, digits, ->] [--scenario needs-you|quiet|failures|service-down|empty-plan|home-preview] [--exit-with-stdin]";

/// The full pipe path for `--pipe`, or why the name is refused. Board's rule: the prefix, then at least one
/// ASCII letter, digit or `-`, so the name cannot climb out of the test namespace.
pub fn pipe_path(arg: &str) -> Result<String, String> {
    let name = arg.strip_prefix(PIPE_NS).unwrap_or(arg);
    let suffix = name.strip_prefix(PIPE_PREFIX).unwrap_or("");
    if suffix.is_empty()
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(format!(
            "refusing pipe {arg:?}: a fake Bureau serves only {PIPE_PREFIX}<letters, digits or ->"
        ));
    }
    Ok(format!("{PIPE_NS}{name}"))
}

/// What the fake Bureau looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// The fixtures' afternoon: a stalled Edition, a Frontpage gate with a preview, two queued runs; every
    /// subscribe replays `fixtures/events.json`.
    NeedsYou,
    /// Nothing running, nothing waiting, empty lists; no events.
    Quiet,
    /// Every command that has a handler error fixture answers with it; no events.
    Failures,
    /// The service is waiting for PostgreSQL: `service.ping` says so, everything else is the real loop's
    /// `upstream_unavailable`.
    ServiceDown,
    /// A Catchup waits at its plan gate with nothing to write: no pages, no chunks, no token estimate, and
    /// the stories it skipped, with why. Nothing else is running or waiting; no events.
    EmptyPlan,
    /// A Frontpage gate whose preview names the four views, the page's URL and the draft's SHA-256: Board
    /// takes the screenshots and checks `X-News-Preview` against that hash. Nothing else waits; no events.
    HomePreview,
}

pub const SCENARIOS: [(&str, Scenario); 6] = [
    ("needs-you", Scenario::NeedsYou),
    ("quiet", Scenario::Quiet),
    ("failures", Scenario::Failures),
    ("service-down", Scenario::ServiceDown),
    ("empty-plan", Scenario::EmptyPlan),
    ("home-preview", Scenario::HomePreview),
];

/// (scenario, command, case) chosen ahead of the first success case.
pub const NAMED: &[(Scenario, &str, &str)] = &[
    (Scenario::Quiet, "status", "idle"),
    (Scenario::Quiet, "lineup.list", "empty"),
    (Scenario::Quiet, "sources.list", "none_synced"),
    (
        Scenario::Quiet,
        "usage.history",
        "default_window_with_no_calls",
    ),
    (Scenario::Quiet, "huddle.questions", "none_left"),
    (Scenario::Quiet, "eval.items", "nothing_left_anywhere"),
    (Scenario::Quiet, "credential.list", "all_set"),
    (Scenario::Quiet, "home.list", "none_published"),
    (Scenario::Quiet, "service.log", "nothing_new"),
    (
        Scenario::EmptyPlan,
        "status",
        "a_catchup_plan_with_nothing_to_write",
    ),
    (
        Scenario::HomePreview,
        "status",
        "a_frontpage_gate_with_the_four_views",
    ),
    (Scenario::Failures, "run.list", "recent_with_a_failure"),
    (Scenario::Failures, "run.show", "failed_flash"),
    (
        Scenario::ServiceDown,
        "service.ping",
        "waiting_for_database",
    ),
];

impl Scenario {
    pub fn named(name: &str) -> Option<Self> {
        SCENARIOS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
    }

    pub fn name(self) -> &'static str {
        SCENARIOS
            .iter()
            .find(|(_, s)| *s == self)
            .map_or("", |(n, _)| n)
    }
}

/// The command line.
pub struct Args {
    pub pipe: String,
    pub scenario: Scenario,
    /// Stop when stdin reaches end of file: a test harness that holds stdin open cannot leak the fake,
    /// because the OS closes it when the harness dies.
    pub exit_with_stdin: bool,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
        let (mut pipe, mut scenario, mut exit_with_stdin) = (None, Scenario::NeedsYou, false);
        let mut it = args.into_iter();
        while let Some(flag) = it.next() {
            if flag == "--exit-with-stdin" {
                exit_with_stdin = true;
                continue;
            }
            let value = it
                .next()
                .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))?;
            match flag.as_str() {
                "--pipe" => pipe = Some(pipe_path(&value)?),
                "--scenario" => {
                    scenario = Scenario::named(&value)
                        .ok_or_else(|| format!("no scenario {value:?}\n{USAGE}"))?
                }
                _ => return Err(USAGE.to_owned()),
            }
        }
        let pipe = pipe.unwrap_or_else(|| format!("{PIPE_NS}{PIPE_PREFIX}{}", std::process::id()));
        Ok(Args {
            pipe,
            scenario,
            exit_with_stdin,
        })
    }
}

// ---- Fixtures ----------------------------------------------------------------------------------

struct Case {
    name: String,
    args: Value,
    envelope: Value,
}

impl Case {
    fn ok(&self) -> bool {
        self.envelope["ok"] == true
    }
}

/// Cases the real `serve_conn` produces itself, so a fixture for them would shadow the real reply.
fn frame_layer(case: &Value) -> bool {
    let e = &case["reply"]["envelope"]["error"];
    case["request_invalid"] == true
        || e["details"]["refusal"].is_string()
        || e["message"] == "the Bureau service is not up yet"
}

/// Handler cases by command: `<cmd>.json` before `recorded/<cmd>.json`, each in file order.
fn load_cases() -> Result<HashMap<String, Vec<Case>>, String> {
    let mut files: Vec<&(&str, &str)> = FIXTURES.iter().collect();
    files.sort_by_key(|(path, _)| path.starts_with("recorded/"));
    let mut out: HashMap<String, Vec<Case>> = HashMap::new();
    for (path, text) in files {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("{path}: {e}"))?;
        let Some(cmd) = v["cmd"].as_str() else {
            continue; // events.json and framing.json
        };
        for c in v["cases"].as_array().into_iter().flatten() {
            if !frame_layer(c) {
                out.entry(cmd.to_owned()).or_default().push(Case {
                    name: c["name"].as_str().unwrap_or_default().to_owned(),
                    args: c["request"]
                        .get("args")
                        .cloned()
                        .unwrap_or_else(|| json!({})),
                    envelope: c["reply"]["envelope"].clone(),
                });
            }
        }
    }
    Ok(out)
}

/// (topic, data) of every frame in `fixtures/events.json` but `lagged`, which only the real loop sends.
fn load_events() -> Result<Vec<(String, Value)>, String> {
    let text = FIXTURES
        .iter()
        .find(|(p, _)| *p == "events.json")
        .map(|(_, t)| *t)
        .ok_or("no fixtures/events.json")?;
    let v: Value = serde_json::from_str(text).map_err(|e| format!("events.json: {e}"))?;
    Ok(v["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["frame"]["event"] != "lagged")
        .map(|e| {
            (
                e["frame"]["event"].as_str().unwrap_or_default().to_owned(),
                e["frame"]["data"].clone(),
            )
        })
        .collect())
}

/// The `gated` case of a gate or form command, when `args` match one of `all` once the hashes are left out
/// of both: Board sent a hash that is not the fixture's golden one.
fn hash_changed<'a>(all: &'a [Case], args: &Value) -> Option<&'a Case> {
    let strip = |v: &Value| {
        let mut v = v.clone();
        if let Some(m) = v.as_object_mut() {
            m.remove("subject_sha");
            m.remove("form_sha");
        }
        v
    };
    let want = strip(args);
    if want == *args || !all.iter().any(|c| strip(&c.args) == want) {
        return None;
    }
    all.iter().find(|c| c.envelope["error"]["code"] == "gated")
}

fn to_result(envelope: &Value) -> Result<Value, NewsError> {
    if envelope["ok"] == true {
        return Ok(envelope["data"].clone());
    }
    Err(
        serde_json::from_value(envelope["error"].clone()).unwrap_or_else(|e| {
            NewsError::new(
                ErrorCode::Internal,
                format!("a fixture error does not parse: {e}"),
            )
        }),
    )
}

// ---- The service -------------------------------------------------------------------------------

struct Inner {
    scenario: Scenario,
    cases: HashMap<String, Vec<Case>>,
    events: Vec<(String, Value)>,
    bus: Bus,
}

/// The fake Bureau's handlers. Cheap to clone; stateless apart from the event bus.
#[derive(Clone)]
pub struct FixtureService(Arc<Inner>);

impl FixtureService {
    pub fn new(scenario: Scenario) -> Result<Self, String> {
        let cases = load_cases()?;
        if let Some(c) = contracts()
            .commands()
            .find(|c| !cases.contains_key(&c.name))
        {
            return Err(format!("no handler fixture for {}", c.name));
        }
        Ok(Self(Arc::new(Inner {
            scenario,
            cases,
            events: load_events()?,
            bus: Bus::default(),
        })))
    }

    pub fn scenario(&self) -> Scenario {
        self.0.scenario
    }

    fn pick(&self, cmd: &str, args: &Value) -> Option<&Case> {
        let s = self.0.scenario;
        let all = self.0.cases.get(cmd)?;
        let exact: Vec<&Case> = all.iter().filter(|c| c.args == *args).collect();
        let names = NAMED.iter().any(|(sc, c, _)| *sc == s && *c == cmd);
        if s == Scenario::Failures
            && !names
            && let Some(c) = exact.iter().copied().chain(all).find(|c| !c.ok())
        {
            return Some(c);
        }
        let h_tier = contracts().command(cmd).is_some_and(|c| c.tier == Tier::H);
        let pool = match (exact.is_empty(), h_tier) {
            (false, _) => exact,
            // run.show answers about the run asked for, by short id or uuid; none is `not_found` (reply_for).
            (true, false) if cmd == RUN_SHOW => all
                .iter()
                .filter(|c| {
                    let run = &c.envelope["data"]["run"];
                    c.ok() && (run["short_id"] == args["run"] || run["run_id"] == args["run"])
                })
                .collect(),
            (true, false) => all.iter().collect(),
            (true, true) => return hash_changed(all, args),
        };
        let named = NAMED
            .iter()
            .find(|(sc, c, _)| *sc == s && *c == cmd)
            .and_then(|(_, _, name)| pool.iter().find(|c| c.name == *name));
        named
            .or_else(|| pool.iter().find(|c| c.ok()))
            .or(pool.first())
            .copied()
    }

    fn reply_for(&self, cmd: &str, args: &Value) -> Result<Value, NewsError> {
        if let Some(case) = self.pick(cmd, args) {
            return to_result(&case.envelope);
        }
        if cmd == RUN_SHOW {
            return Err(NewsError::not_found(format!(
                "no run {}",
                args["run"].as_str().unwrap_or_default()
            )));
        }
        let mut details = json!({"fake_bureau": true});
        // A secret command's fixture args hold a (sentinel) value: never quote them back (ADR 0019 §9.3).
        if !contracts().command(cmd).is_some_and(|c| c.secret) {
            let known: Vec<&Value> = self
                .0
                .cases
                .get(cmd)
                .into_iter()
                .flatten()
                .map(|c| &c.args)
                .collect();
            details["fixture_args"] = json!(known);
        }
        Err(NewsError::usage(format!(
            "the fake Bureau has no fixture for {cmd} with these args"
        ))
        .with_details(details))
    }
}

impl Service for FixtureService {
    fn handle<'a>(
        &'a self,
        cmd: &'a str,
        args: Value,
        _peer: &'a Peer,
    ) -> BoxFut<'a, Result<Value, NewsError>> {
        Box::pin(async move { self.reply_for(cmd, &args) })
    }

    fn ready(&self) -> bool {
        self.0.scenario != Scenario::ServiceDown
    }

    fn refused<'a>(&'a self, _cmd: &'a str, _peer: &'a Peer, _why: Refusal) -> BoxFut<'a, ()> {
        Box::pin(async {})
    }

    /// `serve_conn` asks for the bus once per `subscribe`, right before it subscribes: `needs-you` then
    /// replays `events.json` (each after [`EVENT_GAP`]) to every subscriber.
    fn bus(&self) -> &Bus {
        if self.0.scenario == Scenario::NeedsYou {
            let i = self.0.clone();
            tokio::spawn(async move {
                for (topic, data) in &i.events {
                    tokio::time::sleep(EVENT_GAP).await;
                    i.bus.emit(topic, data.clone());
                }
            });
        }
        &self.0.bus
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn pipe_names_are_board_fixture_names_only() {
        assert_eq!(
            pipe_path("news-hotline-test-ab-12").unwrap(),
            r"\\.\pipe\news-hotline-test-ab-12"
        );
        assert!(pipe_path(r"\\.\pipe\news-hotline-test-x").is_ok());
        for bad in [
            "news-hotline",
            "news-hotline-test-",
            "news-hotline-test-a_b",
            r"news-hotline-test-..\news-hotline",
            "news-hotline-fake-x",
        ] {
            assert!(pipe_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn args_default_to_needs_you_on_a_test_pipe() {
        let a = Args::parse([]).unwrap();
        assert_eq!(a.scenario, Scenario::NeedsYou);
        assert!(a.pipe.starts_with(r"\\.\pipe\news-hotline-test-"));
        assert!(!a.exit_with_stdin);
        let a = Args::parse([
            "--exit-with-stdin".into(),
            "--scenario".into(),
            "quiet".into(),
        ])
        .unwrap();
        assert_eq!(a.scenario, Scenario::Quiet);
        assert!(a.exit_with_stdin);
        assert!(Args::parse(["--scenario".into(), "nope".into()]).is_err());
        assert!(Args::parse(["--pipe".into()]).is_err());
    }

    #[test]
    fn run_show_answers_about_the_run_asked_for() {
        let short = |s: &FixtureService, run: &str| {
            s.reply_for("run.show", &json!({ "run": run }))
                .map(|d| d["run"]["short_id"].as_str().unwrap_or_default().to_owned())
        };
        let needs = FixtureService::new(Scenario::NeedsYou).unwrap();
        assert_eq!(short(&needs, "r_f4v8").unwrap(), "r_f4v8");
        assert_eq!(
            short(&needs, "c20ad4d7-6fe9-4b2d-8a0e-7f1b3d5c9e42").unwrap(),
            "r_f4v8"
        );
        assert_eq!(short(&needs, "r_a7k2").unwrap(), "r_a7k2");
        assert_eq!(short(&needs, "r_h5n3").unwrap(), "r_h5n3");
        assert_eq!(
            short(&needs, "r_q8d1").unwrap_err().code,
            ErrorCode::NotFound
        );
        let failures = FixtureService::new(Scenario::Failures).unwrap();
        assert_eq!(short(&failures, "r_z3t6").unwrap(), "r_z3t6");
        assert_eq!(short(&failures, "r_f4v8").unwrap(), "r_f4v8");
    }

    #[test]
    fn every_named_case_exists() {
        let cases = load_cases().unwrap();
        for (s, cmd, name) in NAMED {
            assert!(
                cases[*cmd].iter().any(|c| c.name == *name),
                "{s:?}: no {cmd}/{name}"
            );
        }
    }
}
