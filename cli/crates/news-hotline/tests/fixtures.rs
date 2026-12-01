//! The frozen Hotline contract (`contracts/hotline/`): its index, its fixtures and its framing.
//!
//! Every recorded request and reply in `contracts/hotline/fixtures/` is validated against the schemas
//! the service itself enforces (`news_hotline::contracts()`), so the fake Bureau service that serves
//! these fixtures to the C# Board in CI can only ever answer what the real service may answer. The real
//! handlers' output is checked against the same schemas in `news-service` (`contract.rs`) and in the
//! PostgreSQL tests; together they fail CI when the service and the contract drift apart.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use news_core::ErrorCode;
use news_core::tier::{gate_sha, hex};
use news_hotline::{CONTRACTS, MAX_FRAME, Tier, contracts, encode};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn contract_json(rel: &str) -> Value {
    let (_, text) = CONTRACTS
        .iter()
        .find(|(p, _)| *p == rel)
        .unwrap_or_else(|| panic!("no embedded contract {rel}"));
    serde_json::from_str(text).unwrap()
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/hotline/fixtures")
}

fn read_json(path: &std::path::Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every `{"cmd", "cases": [...]}` file in `dir`, as (file name, case).
fn cases_in(dir: &std::path::Path) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for f in files {
        let doc = read_json(&f);
        let Some(cases) = doc["cases"].as_array() else {
            continue; // events.json and framing.json have their own tests
        };
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            doc["cmd"].is_string() && !cases.is_empty(),
            "{name}: needs cmd and cases"
        );
        for c in cases {
            assert_eq!(c["request"]["cmd"], doc["cmd"], "{name}: {}", c["name"]);
            out.push((name.clone(), c.clone()));
        }
    }
    out
}

fn committed_cases() -> Vec<(String, Value)> {
    let dir = fixtures_dir();
    let mut v = cases_in(&dir);
    v.extend(cases_in(&dir.join("recorded")));
    v
}

fn command_names() -> BTreeSet<String> {
    contracts().commands().map(|c| c.name.clone()).collect()
}

// ---- the index ----------------------------------------------------------------------------------

#[test]
fn the_index_lists_every_command_and_event_with_the_tier_the_service_enforces() {
    let index = contract_json("hotline/index.json");
    let listed: Vec<&Value> = index["commands"].as_array().unwrap().iter().collect();
    let names: BTreeSet<String> = listed
        .iter()
        .map(|c| c["cmd"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        command_names(),
        "index.json is stale: run `node contracts/hotline/generate.mjs index`"
    );
    for c in listed {
        let cmd = c["cmd"].as_str().unwrap();
        let schema = contract_json(&format!("hotline/commands/{cmd}.schema.json"));
        let tier = contracts().command(cmd).unwrap().tier;
        assert_eq!(c["tier_code"], schema["x-news-tier"], "{cmd}");
        assert_eq!(
            c["tier"],
            if tier == Tier::H { "high" } else { "read" },
            "{cmd}"
        );
        for (ours, theirs) in [
            ("from", "x-hotline-from"),
            ("issue", "x-news-status"),
            ("cli", "x-news-cli"),
            ("errors", "x-news-errors"),
        ] {
            assert_eq!(c[ours], schema[theirs], "{cmd}: {ours}");
        }
        if tier == Tier::H {
            assert_eq!(
                schema["x-hotline-from"],
                serde_json::json!(["board"]),
                "{cmd}"
            );
        }
        for f in c["fixtures"].as_array().unwrap() {
            let p = fixtures_dir().join(f.as_str().unwrap().trim_start_matches("fixtures/"));
            assert!(p.exists(), "{cmd}: index lists {f}, which is missing");
        }
    }
    let topics: BTreeSet<String> = index["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["topic"].as_str().unwrap().to_owned())
        .collect();
    let enum_of = |v: &Value| -> BTreeSet<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_owned())
            .collect()
    };
    let frame_events =
        enum_of(&contract_json("hotline/event.schema.json")["properties"]["event"]["enum"]);
    assert_eq!(
        frame_events,
        &topics | &BTreeSet::from(["lagged".to_owned()])
    );
    let subscribable =
        enum_of(&contract_json("hotline/common.schema.json")["$defs"]["topic"]["enum"]);
    assert_eq!(
        subscribable,
        &topics - &BTreeSet::from(["lagged".to_owned()])
    );
}

#[test]
fn the_request_frame_names_every_command_and_checks_its_args() {
    let request = contract_json("hotline/request.schema.json");
    let names: BTreeSet<String> = request["properties"]["cmd"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, command_names(), "request.schema.json's cmd enum");
    for cmd in &names {
        let wants = format!("commands/{cmd}.schema.json#/$defs/input");
        assert!(
            request["allOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|b| b["if"]["properties"]["cmd"]["const"] == *cmd
                    && b["then"]["properties"]["args"]["$ref"] == wants),
            "request.schema.json does not check {cmd}'s args against {wants}"
        );
    }
}

// ---- cases --------------------------------------------------------------------------------------

/// Validate one request/reply case against the contract.
fn check_case(file: &str, c: &Value) {
    let what = format!("{file}: {}", c["name"]);
    let cts = contracts();
    let (req, reply) = (&c["request"], &c["reply"]);
    let cmd = req["cmd"].as_str().unwrap();
    let env = &reply["envelope"];
    if c["request_invalid"] == true {
        assert!(
            cts.check_args(cmd, &req["args"]).is_err(),
            "{what}: marked request_invalid, but the args are valid"
        );
        assert_eq!(
            env["error"]["code"], "usage",
            "{what}: a bad request is `usage`"
        );
    } else {
        cts.check_frame("request", req)
            .unwrap_or_else(|e| panic!("{what}: request: {e}"));
        cts.check_args(cmd, &req["args"])
            .unwrap_or_else(|e| panic!("{what}: args: {e:?}"));
    }
    cts.check_frame("reply", reply)
        .unwrap_or_else(|e| panic!("{what}: reply: {e}"));
    assert_eq!(
        reply["id"], req["id"],
        "{what}: the reply echoes the request id"
    );
    for (label, v) in [("request", req), ("reply", reply)] {
        let n = serde_json::to_vec(v).unwrap().len();
        assert!(
            n <= MAX_FRAME,
            "{what}: the {label} is {n} bytes, over one frame"
        );
    }
    if env["ok"] == true {
        cts.check_output(cmd, &env["data"])
            .unwrap_or_else(|e| panic!("{what}: data: {e}"));
        gate_hashes_are_real(&what, &env["data"]);
    } else {
        let code: ErrorCode = serde_json::from_value(env["error"]["code"].clone()).unwrap();
        assert_eq!(
            env["error"]["retryable"],
            code.retryable(),
            "{what}: retryable"
        );
        let schema = contract_json(&format!("hotline/commands/{cmd}.schema.json"));
        let mut allowed: BTreeSet<&str> = schema["x-news-errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        // The frame layer's own codes (README, "Wire format").
        allowed.extend(["usage", "internal", "gated", "upstream_unavailable"]);
        assert!(
            allowed.contains(code.as_str()),
            "{what}: {} is not in {cmd}'s x-news-errors",
            code.as_str()
        );
        if code == ErrorCode::Gated && env["error"]["details"]["refusal"].is_string() {
            assert!(
                ["in_ai_job", "not_our_image", "not_board"]
                    .contains(&env["error"]["details"]["refusal"].as_str().unwrap()),
                "{what}"
            );
        }
    }
}

/// Every gate the reply shows carries the hash Board recomputes from `{preview, summary}`: the golden
/// the C# Board's approval hashing must match (`news_core::tier::gate_sha`).
fn gate_hashes_are_real(what: &str, v: &Value) {
    match v {
        Value::Object(m) => {
            if let (Some(sha), Some(summary), true) = (
                m.get("subject_sha").and_then(Value::as_str),
                m.get("summary"),
                m.contains_key("preview"),
            ) {
                let want = hex(&gate_sha(summary, m.get("preview")));
                assert_eq!(
                    sha, want,
                    "{what}: subject_sha is not the hash of what is shown"
                );
            }
            m.values().for_each(|x| gate_hashes_are_real(what, x));
        }
        Value::Array(a) => a.iter().for_each(|x| gate_hashes_are_real(what, x)),
        _ => {}
    }
}

#[test]
fn every_recorded_fixture_is_a_valid_request_and_reply() {
    let cases = committed_cases();
    assert!(cases.len() > 150, "only {} cases", cases.len());
    let mut seen = BTreeSet::new();
    for (file, c) in &cases {
        assert!(
            seen.insert((
                c["request"]["cmd"].as_str().unwrap().to_owned(),
                c["name"].to_string()
            )),
            "{file}: case name {} is used twice for one command",
            c["name"]
        );
        check_case(file, c);
    }
}

#[test]
fn every_command_has_a_success_and_each_failing_one_a_failure_and_h_tier_a_refusal() {
    let cases = committed_cases();
    for cmd in command_names() {
        let mine: Vec<&Value> = cases
            .iter()
            .map(|(_, c)| c)
            .filter(|c| c["request"]["cmd"] == cmd.as_str())
            .collect();
        let ok = |c: &&Value| c["reply"]["envelope"]["ok"] == true;
        assert!(mine.iter().any(ok), "{cmd}: no success fixture");
        let schema = contract_json(&format!("hotline/commands/{cmd}.schema.json"));
        if !schema["x-news-errors"].as_array().unwrap().is_empty() {
            assert!(mine.iter().any(|c| !ok(c)), "{cmd}: no error fixture");
        }
        if contracts().command(&cmd).unwrap().tier == Tier::H {
            assert!(
                mine.iter()
                    .any(|c| c["reply"]["envelope"]["error"]["details"]["refusal"] == "not_board"),
                "{cmd}: no fixture for a terminal client being refused"
            );
        }
    }
}

#[test]
fn the_fixtures_include_a_stalled_run_a_gate_with_a_preview_and_the_errors_board_handles() {
    let cases = committed_cases();
    let data = |cmd: &str, name: &str| -> Value {
        let c = cases
            .iter()
            .map(|(_, c)| c)
            .find(|c| c["request"]["cmd"] == cmd && c["name"] == name)
            .unwrap_or_else(|| panic!("no fixture {cmd}/{name}"));
        c["reply"]["envelope"]["data"].clone()
    };
    assert_eq!(data("run.show", "stalled_edition")["run"]["stalled"], true);
    let gate = &data("run.show", "waiting_at_a_gate_with_a_preview")["gates"][0];
    assert!(gate["preview"].is_object() && gate["decision"].is_null());
    let error_codes: BTreeSet<String> = cases
        .iter()
        .filter_map(|(_, c)| {
            c["reply"]["envelope"]["error"]["code"]
                .as_str()
                .map(str::to_owned)
        })
        .collect();
    for code in [
        "usage",
        "not_found",
        "conflict",
        "precondition",
        "gated",
        "validation_failed",
        "upstream_unavailable",
    ] {
        assert!(error_codes.contains(code), "no fixture returns {code}");
    }
}

/// `generate.mjs` makes the fixtures that are too large to commit (a Lineup of 2,000 jobs); they
/// are checked here exactly like the committed ones.
#[test]
fn the_generated_large_fixtures_fit_the_contract_and_one_frame() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hotline-large");
    let script = fixtures_dir().join("../generate.mjs");
    let ran = ["node", "bun"].iter().any(|runner| {
        std::process::Command::new(runner)
            .arg(&script)
            .args(["large"])
            .arg(&out)
            .status()
            .is_ok_and(|s| s.success())
    });
    assert!(
        ran,
        "needs node or bun on PATH to run contracts/hotline/generate.mjs"
    );
    let cases = cases_in(&out);
    assert_eq!(cases.len(), 3);
    for (file, c) in &cases {
        check_case(file, c);
    }
    let lineup = cases
        .iter()
        .find(|(f, _)| f.starts_with("lineup.list"))
        .unwrap();
    let items = lineup.1["reply"]["envelope"]["data"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(items.len(), 2000);
}

// ---- events and framing -------------------------------------------------------------------------

#[test]
fn every_event_topic_has_a_valid_frame() {
    let doc = read_json(&fixtures_dir().join("events.json"));
    let mut topics = BTreeSet::new();
    for e in doc["events"].as_array().unwrap() {
        let frame = &e["frame"];
        contracts()
            .check_frame("event", frame)
            .unwrap_or_else(|err| panic!("{}: {err}", e["name"]));
        let topic = frame["event"].as_str().unwrap();
        if topic != "lagged" {
            contracts().check_event(topic, &frame["data"]).unwrap();
        }
        topics.insert(topic.to_owned());
    }
    let listed: BTreeSet<String> = contract_json("hotline/index.json")["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["topic"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(topics, listed, "events.json covers every topic");
}

#[test]
fn frames_are_length_prefixed_and_bad_frames_get_a_usage_reply() {
    let doc = read_json(&fixtures_dir().join("framing.json"));
    assert_eq!(doc["max_frame"], MAX_FRAME);
    for f in doc["frames"].as_array().unwrap() {
        let body = serde_json::to_vec(&f["json"]).unwrap();
        assert_eq!(
            body,
            f["body"].as_str().unwrap().as_bytes(),
            "{}",
            f["name"]
        );
        assert_eq!(hex(&encode(&body)), f["frame_hex"], "{}", f["name"]);
    }
    for b in doc["bad_frames"].as_array().unwrap() {
        contracts().check_frame("reply", &b["reply"]).unwrap();
        assert!(
            b["reply"]["id"].is_null(),
            "{}: id is null when the request was unreadable",
            b["name"]
        );
        assert_eq!(b["reply"]["envelope"]["error"]["code"], "usage");
        assert_eq!(b["then"], "closed");
    }
    // The length header alone is enough to refuse zero and anything over 1 MiB.
    let header = |s: &str| u32::from_le_bytes(hex_bytes(s)[..4].try_into().unwrap());
    let bad = doc["bad_frames"].as_array().unwrap();
    assert_eq!(header(bad[0]["bytes_hex"].as_str().unwrap()), 0);
    assert!(header(bad[1]["bytes_hex"].as_str().unwrap()) as usize > MAX_FRAME);
    for r in doc["bad_requests"].as_array().unwrap() {
        assert!(
            contracts().check_frame("request", &r["request"]).is_err(),
            "{}",
            r["name"]
        );
        contracts().check_frame("reply", &r["reply"]).unwrap();
        assert_eq!(r["reply"]["id"], r["request"]["id"]);
        assert_eq!(r["then"], "open");
    }
}

fn hex_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}
