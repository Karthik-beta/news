//! The fake Bureau through the real `serve_conn`: every command in `contracts/hotline/index.json` gets a
//! reply that fits its schema in every scenario, and the scenarios pick the cases they promise.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use news_fake_bureau::{FIXTURES, FixtureService, SCENARIOS, Scenario};
use news_hotline::{CONTRACTS, Peer, contracts, read_frame, serve_conn, write_frame};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

/// One request on a fresh in-memory connection; the whole reply frame.
async fn ask(svc: &FixtureService, cmd: &str, args: Value) -> Value {
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    tokio::spawn(serve_conn(server, Peer::board(), Arc::new(svc.clone())));
    write_frame(
        &mut client,
        &json!({"v": 1, "id": "t-1", "cmd": cmd, "args": args}),
    )
    .await
    .unwrap();
    serde_json::from_slice(&read_frame(&mut client).await.unwrap()).unwrap()
}

fn index_commands() -> Vec<String> {
    let (_, text) = CONTRACTS
        .iter()
        .find(|(p, _)| *p == "hotline/index.json")
        .unwrap();
    let index: Value = serde_json::from_str(text).unwrap();
    index["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["cmd"].as_str().unwrap().to_owned())
        .collect()
}

/// The args of every valid request in `cmd`'s fixtures, each once.
fn fixture_args(cmd: &str) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (_, text) in FIXTURES {
        let doc: Value = serde_json::from_str(text).unwrap();
        if doc["cmd"] != cmd {
            continue;
        }
        for c in doc["cases"].as_array().unwrap() {
            let args = c["request"].get("args").cloned().unwrap_or(json!({}));
            if c["request_invalid"] != true && seen.insert(args.to_string()) {
                out.push(args);
            }
        }
    }
    out
}

fn ok(reply: &Value) -> bool {
    reply["envelope"]["ok"] == true
}

#[tokio::test]
async fn every_index_command_gets_a_reply_that_fits_its_schema() {
    let cmds = index_commands();
    assert_eq!(cmds.len(), contracts().commands().count());
    for (name, scenario) in SCENARIOS {
        let svc = FixtureService::new(scenario).unwrap();
        for cmd in &cmds {
            let all_args = fixture_args(cmd);
            assert!(!all_args.is_empty(), "{cmd}: no fixture requests");
            let mut any_ok = false;
            for args in all_args {
                let what = format!("{name}: {cmd} {args}");
                let reply = ask(&svc, cmd, args).await;
                contracts()
                    .check_frame("reply", &reply)
                    .unwrap_or_else(|e| panic!("{what}: reply: {e}"));
                assert_eq!(reply["id"], "t-1", "{what}: echoes the id");
                if ok(&reply) {
                    any_ok = true;
                    contracts()
                        .check_output(cmd, &reply["envelope"]["data"])
                        .unwrap_or_else(|e| panic!("{what}: data: {e}"));
                }
            }
            if scenario == Scenario::NeedsYou {
                assert!(any_ok, "needs-you: {cmd} never succeeds");
            }
        }
    }
}

#[tokio::test]
async fn scenarios_pick_their_cases() {
    let needs = FixtureService::new(Scenario::NeedsYou).unwrap();
    let quiet = FixtureService::new(Scenario::Quiet).unwrap();
    let failures = FixtureService::new(Scenario::Failures).unwrap();
    let down = FixtureService::new(Scenario::ServiceDown).unwrap();

    let waiting = |r: &Value| r["envelope"]["data"]["waiting"].as_array().unwrap().len();
    assert!(waiting(&ask(&needs, "status", json!({})).await) > 0);
    assert_eq!(waiting(&ask(&quiet, "status", json!({})).await), 0);
    let empty = FixtureService::new(Scenario::EmptyPlan).unwrap();
    let r = ask(&empty, "status", json!({})).await;
    assert_eq!(waiting(&r), 1);
    let summary = &r["envelope"]["data"]["waiting"][0]["gate"]["summary"];
    assert_eq!(
        (&summary["items"], &summary["estimated_tokens"]),
        (&json!(0), &json!(null)),
        "{r}"
    );
    let home = FixtureService::new(Scenario::HomePreview).unwrap();
    let r = ask(&home, "status", json!({})).await;
    assert_eq!(waiting(&r), 1);
    let preview = &r["envelope"]["data"]["waiting"][0]["gate"]["preview"];
    assert_eq!(preview["views"].as_array().map(Vec::len), Some(4), "{r}");
    assert_eq!(preview["sha256"].as_str().map(str::len), Some(64), "{r}");

    // A read with args no fixture has still renders (Board picks its own page size).
    let r = ask(&needs, "run.list", json!({"limit": 50})).await;
    assert!(ok(&r), "{r}");

    // H-tier: the fixture reply, and nothing changes afterwards.
    let start = json!({"preset": "frontpage", "args": {}});
    let r = ask(&needs, "run.start", start.clone()).await;
    assert!(ok(&r), "{r}");
    assert!(ok(&ask(&needs, "run.start", start.clone()).await));
    let r = ask(&failures, "run.start", start).await;
    assert_eq!(r["envelope"]["error"]["code"], "conflict", "{r}");
    // ...but Runs shows the Desk's failed run: the scenario names its run.list and run.show cases.
    let r = ask(&failures, "run.list", json!({"limit": 100})).await;
    let items = r["envelope"]["data"]["items"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|i| i["short_id"] == "r_z3t6" && i["status"] == "failed"),
        "{r}"
    );
    let r = ask(&failures, "run.show", json!({"run": "r_z3t6"})).await;
    assert_eq!(r["envelope"]["data"]["wrap"]["status"], "failed", "{r}");

    // A gate hash Board got wrong is not approved: the real service's `gated` (subject_changed).
    let gate =
        |sha: &str| json!({"run": "r_f4v8", "gate": "publish", "round": 1, "subject_sha": sha});
    let golden = "de786c5e9f49c26edac9ad697c11dc0e9965a58aa4619974c7cf6f74d6d7b941";
    let r = ask(&needs, "gate.approve", gate(golden)).await;
    assert_eq!(r["envelope"]["data"]["decision"], "approved", "{r}");
    let r = ask(&needs, "gate.approve", gate(&"0".repeat(64))).await;
    assert_eq!(r["envelope"]["error"]["code"], "gated", "{r}");
    assert_eq!(
        r["envelope"]["error"]["details"]["reason"],
        "subject_changed"
    );
    assert_eq!(r["envelope"]["error"]["details"]["subject_sha"], golden);
    // Same for a form: everything but form_sha is the fixture's.
    let mut form = fixture_args("form.submit")[0].clone();
    form["form_sha"] = json!("0".repeat(64));
    let r = ask(&needs, "form.submit", form).await;
    assert_eq!(r["envelope"]["error"]["code"], "gated", "{r}");
    assert!(
        r["envelope"]["error"]["details"]["form_sha"].is_string(),
        "{r}"
    );
    // Any other H-tier mismatch is the fake's own `usage`.
    let r = ask(
        &needs,
        "gate.approve",
        json!({"run": "r_f4v8", "gate": "publish", "round": 3, "subject_sha": golden}),
    )
    .await;
    assert_eq!(r["envelope"]["error"]["code"], "usage", "{r}");
    assert_eq!(r["envelope"]["error"]["details"]["fake_bureau"], true);
    assert!(r["envelope"]["error"]["details"]["fixture_args"].is_array());

    // A secret command's fixture args are never quoted back.
    let r = ask(
        &needs,
        "credential.set",
        json!({"name": "fred-api-key", "value": "another-sentinel"}),
    )
    .await;
    assert_eq!(r["envelope"]["error"]["code"], "usage", "{r}");
    assert!(!r.to_string().contains("sentinel"), "{r}");

    // service-down: the real loop refuses everything but the ping.
    let r = ask(&down, "service.ping", json!({})).await;
    assert_eq!(
        r["envelope"]["data"]["state"], "waiting_for_database",
        "{r}"
    );
    let r = ask(&down, "status", json!({})).await;
    assert_eq!(
        r["envelope"]["error"]["code"], "upstream_unavailable",
        "{r}"
    );
}

#[tokio::test]
async fn needs_you_replays_the_fixture_events_to_a_subscriber() {
    let svc = FixtureService::new(Scenario::NeedsYou).unwrap();
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    tokio::spawn(serve_conn(server, Peer::board(), Arc::new(svc)));
    let topics = json!([
        "run", "gate", "lineup", "schedule", "usage", "standing", "service", "source", "huddle"
    ]);
    write_frame(
        &mut client,
        &json!({"v": 1, "id": "s-1", "cmd": "subscribe", "args": {"topics": topics}}),
    )
    .await
    .unwrap();
    let reply: Value = serde_json::from_slice(&read_frame(&mut client).await.unwrap()).unwrap();
    assert!(ok(&reply), "{reply}");
    let mut seen = BTreeSet::new();
    for _ in 0..11 {
        let body = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut client))
            .await
            .expect("an event within 10 s")
            .unwrap();
        let frame: Value = serde_json::from_slice(&body).unwrap();
        contracts().check_frame("event", &frame).unwrap();
        let topic = frame["event"].as_str().unwrap();
        contracts().check_event(topic, &frame["data"]).unwrap();
        seen.insert(topic.to_owned());
    }
    assert_eq!(seen.len(), 9, "{seen:?}");
}

/// The binary on a real pipe, as Board's CI starts it; closing its stdin stops it.
#[cfg(windows)]
#[tokio::test]
async fn the_binary_serves_a_test_pipe() {
    use std::io::BufRead;
    use tokio::net::windows::named_pipe::ClientOptions;

    let name = format!("news-hotline-test-fb{}", std::process::id());
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_news-fake-bureau"))
        .args(["--pipe", &name, "--scenario", "quiet", "--exit-with-stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let env = async {
        let mut pipe = ClientOptions::new().open(format!(r"\\.\pipe\{name}"))?;
        news_hotline::call(&mut pipe, "w-1", "status", json!({}))
            .await
            .map_err(std::io::Error::other)
    }
    .await;
    drop(child.stdin.take());
    let mut exited = false;
    for _ in 0..100 {
        if child.try_wait().unwrap().is_some() {
            exited = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !exited {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    assert!(
        exited,
        "--exit-with-stdin: still running 10 s after stdin closed"
    );
    assert!(
        line.starts_with(&format!(r"listening \\.\pipe\{name} quiet")),
        "{line}"
    );
    let env = env.unwrap();
    assert_eq!(env["ok"], true, "{env}");
    assert_eq!(env["data"]["waiting"], json!([]), "{env}");
}
