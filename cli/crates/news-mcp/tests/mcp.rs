//! `news mcp` conformance (spec revision 2026-07-28, in the style of `workers/mcp`'s tests) and the agent
//! rights table (ADR 0020), against the fake Bureau: its commands run through the real
//! `news_hotline::serve_conn` as an agent peer, so framing, argument checks and admission are the real ones.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use news_core::NewsError;
use news_fake_bureau::{FixtureService, Scenario};
use news_hotline::{BoxFut, Client, Peer, Refusal, Service, call, serve_conn};
use news_mcp::{Backend, Server, envelope, err, serve, tools};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// The fake Bureau behind `Backend`: every Hotline command is a real round trip as `peer`; the three
/// operations that are not Hotline commands are canned. Records each op it was asked.
struct Fake {
    svc: FixtureService,
    peer: Peer,
    seen: Mutex<Vec<String>>,
}

impl Fake {
    fn new(scenario: Scenario) -> Arc<Self> {
        Arc::new(Self {
            svc: FixtureService::new(scenario).unwrap(),
            peer: Peer::agent(),
            seen: Mutex::default(),
        })
    }
    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Backend for Fake {
    fn call<'a>(&'a self, op: &'a str, args: Value) -> BoxFut<'a, Result<Value, NewsError>> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(op.to_owned());
            match op {
                "jobs.dead" => Ok(
                    json!({"items": [{"count": 3, "error_class": "transient", "fingerprint": "x"}], "text": "3 dead"}),
                ),
                "jobs.retry" => Ok(json!({"requeued": [7, 8], "skipped": []})),
                "events.summary" => Ok(
                    json!({"deployment": args["deployment"], "steps": (0..80).map(|i| json!({"n": i})).collect::<Vec<_>>(), "failed_jobs": []}),
                ),
                cmd => {
                    let (mut client, server) = tokio::io::duplex(1 << 21);
                    let svc: Arc<dyn Service> = Arc::new(self.svc.clone());
                    let h = tokio::spawn(serve_conn(server, self.peer.clone(), svc));
                    let env = call(&mut client, "t-1", cmd, args).await?;
                    drop(client);
                    let _ = h.await;
                    envelope(&env)
                }
            }
        })
    }
}

fn modern(method: &str, params: Value) -> String {
    let mut p = params;
    p["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": p}).to_string()
}

async fn ask(server: &Server, line: String) -> Value {
    server.handle_line(&line).await.expect("a reply")
}

async fn tool(server: &Server, name: &str, args: Value) -> Value {
    let r = ask(
        server,
        modern("tools/call", json!({"name": name, "arguments": args})),
    )
    .await;
    assert!(r["error"].is_null(), "{r}");
    r["result"].clone()
}

fn text(r: &Value) -> String {
    r["content"][0]["text"].as_str().unwrap().to_owned()
}

fn server(scenario: Scenario) -> (Server, Arc<Fake>) {
    let fake = Fake::new(scenario);
    (Server::new(fake.clone()), fake)
}

// ---- Protocol ---------------------------------------------------------------------------------

#[tokio::test]
async fn discover_and_every_modern_result_carries_the_server_info() {
    let (s, _) = server(Scenario::Quiet);
    let r = ask(&s, modern("server/discover", json!({}))).await;
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["supportedVersions"][0], "2026-07-28");
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(
        r["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "news-bureau"
    );
    assert!(
        r["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("Board-only")
    );
    let r = ask(&s, modern("ping", json!({}))).await;
    assert_eq!(r["result"]["resultType"], "complete");
}

#[tokio::test]
async fn earlier_revisions_get_a_stateless_initialize_and_the_same_tools() {
    let (s, _) = server(Scenario::Quiet);
    let init = |v: &str| {
        json!({"jsonrpc": "2.0", "id": "i", "method": "initialize", "params": {"protocolVersion": v}}).to_string()
    };
    let r = ask(&s, init("2025-06-18")).await;
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert!(r["result"].get("resultType").is_none());
    assert_eq!(
        ask(&s, init("1999-01-01")).await["result"]["protocolVersion"],
        "2025-11-25"
    );
    // Notifications are never answered; tools work with no _meta at all.
    assert!(
        s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .await
            .is_none()
    );
    let r = ask(
        &s,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).to_string(),
    )
    .await;
    assert_eq!(
        r["result"]["tools"].as_array().unwrap().len(),
        tools::list().len()
    );
    // server/discover is a 2026-07-28 method.
    let r = ask(
        &s,
        json!({"jsonrpc": "2.0", "id": 3, "method": "server/discover"}).to_string(),
    )
    .await;
    assert_eq!(r["error"]["code"], err::METHOD_NOT_FOUND);
}

#[tokio::test]
async fn request_validation() {
    let (s, _) = server(Scenario::Quiet);
    // initialize carrying 2026-07-28 _meta is refused with the supported versions.
    let mut m = serde_json::from_str::<Value>(&modern("initialize", json!({}))).unwrap();
    m["params"]["protocolVersion"] = json!("2025-06-18");
    let r = ask(&s, m.to_string()).await;
    assert_eq!(r["error"]["code"], err::METHOD_NOT_FOUND);
    assert_eq!(r["error"]["data"]["supported"][0], "2026-07-28");
    // An unsupported version, and missing clientCapabilities.
    let r = ask(&s, json!({"jsonrpc": "2.0", "id": 1, "method": "ping", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2030-01-01"}}}).to_string()).await;
    assert_eq!(r["error"]["code"], err::UNSUPPORTED_VERSION);
    assert_eq!(r["error"]["data"]["requested"], "2030-01-01");
    let r = ask(&s, json!({"jsonrpc": "2.0", "id": 1, "method": "ping", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}}).to_string()).await;
    assert_eq!(r["error"]["code"], err::INVALID_PARAMS);
    // Unknown method, parse error, batch, bad id, bad params.
    assert_eq!(
        ask(&s, modern("resources/list", json!({}))).await["error"]["code"],
        err::METHOD_NOT_FOUND
    );
    let r = ask(&s, "{nope".into()).await;
    assert_eq!(r["error"]["code"], err::PARSE);
    assert!(r.get("id").is_none());
    assert_eq!(
        ask(&s, "[]".into()).await["error"]["code"],
        err::INVALID_REQUEST
    );
    let r = ask(
        &s,
        json!({"jsonrpc": "2.0", "id": 1.5, "method": "ping"}).to_string(),
    )
    .await;
    assert_eq!(r["error"]["code"], err::INVALID_REQUEST);
    let r = ask(
        &s,
        json!({"jsonrpc": "2.0", "id": 4, "method": "ping", "params": []}).to_string(),
    )
    .await;
    assert_eq!(r["error"]["code"], err::INVALID_PARAMS);
    assert_eq!(r["id"], 4);
}

#[tokio::test]
async fn the_line_transport_answers_one_line_per_request_and_ends_with_stdin() {
    let fake = Fake::new(Scenario::NeedsYou);
    let input = format!(
        "{}\n\n{}\n",
        modern("tools/list", json!({})),
        modern(
            "tools/call",
            json!({"name": "bureau_status", "arguments": {}})
        )
    );
    let mut out = Vec::new();
    serve(tokio::io::BufReader::new(input.as_bytes()), &mut out, fake)
        .await
        .unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0]["result"]["tools"].is_array());
    assert_eq!(lines[1]["result"]["isError"], false);
}

#[tokio::test]
async fn tools_are_listed_in_a_fixed_order_with_schemas_and_honest_annotations() {
    let (s, _) = server(Scenario::Quiet);
    let r = ask(&s, modern("tools/list", json!({}))).await;
    let list = r["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "bureau_status",
            "runs_list",
            "run_get",
            "lineup_list",
            "presets_list",
            "sources_list",
            "usage_history",
            "home_versions",
            "gates_list",
            "gate_get",
            "jobs_dead",
            "events_summary",
            "run_start",
            "run_cancel",
            "gate_answer",
            "jobs_retry",
        ]
    );
    for t in list {
        assert_eq!(t["inputSchema"]["type"], "object", "{t}");
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
        assert!(!t["description"].as_str().unwrap().is_empty());
        let acts = ["run_start", "run_cancel", "gate_answer", "jobs_retry"]
            .contains(&t["name"].as_str().unwrap());
        assert_eq!(t["annotations"]["readOnlyHint"], !acts, "{t}");
    }
}

// ---- Tools ------------------------------------------------------------------------------------

#[tokio::test]
async fn reads_return_the_bureaus_own_text_and_its_data() {
    let (s, _) = server(Scenario::NeedsYou);
    let r = tool(&s, "bureau_status", json!({})).await;
    assert_eq!(r["isError"], false);
    assert!(!text(&r).is_empty());
    assert!(r["structuredContent"]["waiting"].is_array());
    for (name, key) in [
        ("runs_list", "items"),
        ("presets_list", "items"),
        ("sources_list", "items"),
        ("lineup_list", "items"),
        ("home_versions", "items"),
    ] {
        let r = tool(&s, name, json!({})).await;
        assert_eq!(r["isError"], false, "{name}: {r}");
        assert!(r["structuredContent"][key].is_array(), "{name}");
    }
    let r = tool(&s, "run_get", json!({"run": "r_a7k2"})).await;
    assert_eq!(r["structuredContent"]["run"]["short_id"], "r_a7k2");
}

#[tokio::test]
async fn errors_are_in_words_with_the_hint_and_bad_arguments_are_tool_errors() {
    let (s, fake) = server(Scenario::NeedsYou);
    let r = tool(&s, "run_get", json!({"run": "r_zzzz"})).await;
    assert_eq!(r["isError"], true);
    assert_eq!(text(&r), "no run r_zzzz (not_found)");
    let before = fake.seen().len();
    let r = tool(&s, "run_get", json!({"run": "not a run"})).await;
    assert_eq!(r["isError"], true);
    assert!(
        text(&r).starts_with("Invalid arguments for run_get"),
        "{}",
        text(&r)
    );
    let r = tool(&s, "runs_list", json!({"limit": 1000})).await;
    assert_eq!(r["isError"], true);
    let r = tool(&s, "run_cancel", json!({})).await;
    assert_eq!(r["isError"], true);
    assert_eq!(
        fake.seen().len(),
        before,
        "bad arguments never reach the Bureau"
    );
    // An unknown tool is a protocol error.
    let r = ask(
        &s,
        modern(
            "tools/call",
            json!({"name": "credential_set", "arguments": {}}),
        ),
    )
    .await;
    assert_eq!(r["error"]["code"], err::INVALID_PARAMS);
    // The service's hint comes through.
    let e = NewsError::precondition("quiet hours are on").with_hint("start it after 07:00");
    assert_eq!(
        tools::words(&e),
        "quiet hours are on Hint: start it after 07:00. (precondition)"
    );
}

#[tokio::test]
async fn a_start_is_checked_against_the_preset_declaration_before_it_is_sent() {
    let (s, fake) = server(Scenario::NeedsYou);
    for args in [
        json!({"preset": "nope"}),
        json!({"preset": "edition", "args": {"target": 5000}}),
        json!({"preset": "edition", "args": {"colour": "red"}}),
    ] {
        let r = tool(&s, "run_start", args).await;
        assert_eq!(r["isError"], true, "{r}");
    }
    assert!(fake.seen().is_empty(), "{:?}", fake.seen());
    let r = tool(&s, "run_start", json!({"preset": "frontpage", "args": {}})).await;
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["short_id"], "r_f4v8");
    // A missing required argument is named before anything is sent.
    let r = tool(
        &s,
        "run_start",
        json!({"preset": "audit", "args": {"suite": "writer"}}),
    )
    .await;
    assert!(
        text(&r).contains("needs the argument \"prompt_version\""),
        "{}",
        text(&r)
    );
    let r = tool(&s, "run_cancel", json!({"run": "r_q8d1"})).await;
    assert_eq!(r["structuredContent"]["status"], "cancelled");
}

#[tokio::test]
async fn gates_are_read_before_they_are_answered_and_the_answer_is_bound_to_the_subject_read() {
    let (s, fake) = server(Scenario::NeedsYou);
    let r = tool(&s, "gates_list", json!({})).await;
    assert!(text(&r).contains("r_f4v8"), "{}", text(&r));
    assert!(text(&r).contains("gate publish round 1"), "{}", text(&r));
    assert_eq!(
        r["structuredContent"]["needs_board"], 1,
        "the calibration form is Board's"
    );
    let answer = json!({"run": "r_f4v8", "gate": "publish", "round": 1, "decision": "approve",
                        "subject_sha": "de786c5e9f49c26edac9ad697c11dc0e9965a58aa4619974c7cf6f74d6d7b941"});
    // Not read yet: refused here, nothing sent.
    let r = tool(&s, "gate_answer", answer.clone()).await;
    assert_eq!(r["isError"], true);
    assert!(text(&r).contains("gate_get"), "{}", text(&r));
    assert!(!fake.seen().iter().any(|o| o.starts_with("gate.")));
    // Read it: the subject is in the text, and its hash is the one computed here.
    let r = tool(&s, "gate_get", json!({"run": "r_f4v8"})).await;
    let t = text(&r);
    assert!(t.contains("Home curation v14"), "{t}");
    assert!(t.contains("subject_sha: de786c5e"), "{t}");
    assert_eq!(
        r["structuredContent"]["gates"][0]["subject_sha_verified"],
        true
    );
    // A hash that was not shown is refused, even a well-formed one.
    let mut other = answer.clone();
    other["subject_sha"] =
        json!("2c5472a5d15e26e2e6d5a5932b5ee36ab250ab9387da1707ac8e0c13a87d75c0");
    assert_eq!(tool(&s, "gate_answer", other).await["isError"], true);
    // Changes need a note.
    let mut changes = answer.clone();
    changes["decision"] = json!("changes");
    let r = tool(&s, "gate_answer", changes).await;
    assert!(text(&r).contains("needs a note"), "{}", text(&r));
    // The answer goes through under the run's short id or its uuid, and is spent once answered.
    let r = tool(&s, "gate_answer", answer.clone()).await;
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["decision"], "approved");
    assert!(fake.seen().contains(&"gate.approve".to_owned()));
    assert_eq!(
        tool(&s, "gate_answer", answer).await["isError"],
        true,
        "answered once"
    );
}

#[tokio::test]
async fn a_subject_whose_hash_does_not_match_is_never_answerable() {
    // The calibration run's answered gate is verified too; tamper with the service's claim instead.
    struct Liar(Arc<Fake>);
    impl Backend for Liar {
        fn call<'a>(&'a self, op: &'a str, args: Value) -> BoxFut<'a, Result<Value, NewsError>> {
            Box::pin(async move {
                let mut d = self.0.call(op, args).await?;
                if op == "run.show" {
                    d["gates"][0]["summary"]["text"] = json!("a different subject");
                }
                Ok(d)
            })
        }
    }
    let s = Server::new(Arc::new(Liar(Fake::new(Scenario::NeedsYou))));
    let r = tool(&s, "gate_get", json!({"run": "r_f4v8"})).await;
    assert!(text(&r).contains("NOT VERIFIED"), "{}", text(&r));
    assert_eq!(
        r["structuredContent"]["gates"][0]["subject_sha_verified"],
        false
    );
    let sha = "de786c5e9f49c26edac9ad697c11dc0e9965a58aa4619974c7cf6f74d6d7b941";
    let r = tool(&s, "gate_answer", json!({"run": "r_f4v8", "gate": "publish", "round": 1, "decision": "reject", "subject_sha": sha})).await;
    assert_eq!(r["isError"], true);
}

#[tokio::test]
async fn jobs_and_events_go_through_their_own_operations() {
    let (s, fake) = server(Scenario::Quiet);
    assert!(text(&tool(&s, "jobs_dead", json!({})).await).contains("3 dead"));
    let r = tool(&s, "jobs_retry", json!({"class": "transient"})).await;
    assert_eq!(text(&r), "Requeued 2 dead jobs; skipped 0.");
    // A job or a class, not both and not neither.
    assert_eq!(tool(&s, "jobs_retry", json!({})).await["isError"], true);
    assert_eq!(
        tool(&s, "jobs_retry", json!({"job": 7, "class": "transient"})).await["isError"],
        true
    );
    let r = tool(&s, "events_summary", json!({"since": "2h"})).await;
    assert_eq!(
        r["structuredContent"]["steps"].as_array().unwrap().len(),
        50
    );
    assert_eq!(r["structuredContent"]["truncated_sections"]["steps"], 80);
    // The window is checked before it reaches the script.
    assert_eq!(
        tool(&s, "events_summary", json!({"since": "1; drop"})).await["isError"],
        true
    );
    assert_eq!(
        tool(&s, "events_summary", json!({"deployment": "x' OR 1=1"})).await["isError"],
        true
    );
    assert!(
        fake.seen()
            .iter()
            .all(|o| ["jobs.dead", "jobs.retry", "events.summary"].contains(&o.as_str()))
    );
}

// ---- The rights table -------------------------------------------------------------------------

#[tokio::test]
async fn no_tool_can_send_anything_an_agent_may_not() {
    let (s, fake) = server(Scenario::NeedsYou);
    // Drive every tool once, successfully or not, and collect the Hotline commands they sent.
    for t in tools::list() {
        let name = t["name"].as_str().unwrap();
        let args = match name {
            "run_get" | "run_cancel" | "gate_get" => json!({"run": "r_f4v8"}),
            "run_start" => json!({"preset": "frontpage", "args": {}}),
            "gate_answer" => {
                json!({"run": "r_f4v8", "gate": "publish", "round": 1, "decision": "approve", "subject_sha": "0".repeat(64)})
            }
            "jobs_retry" => json!({"job": 1}),
            _ => json!({}),
        };
        tool(&s, name, args).await;
    }
    let contracts = news_hotline::contracts();
    for op in fake
        .seen()
        .into_iter()
        .filter(|o| contracts.command(o).is_some())
    {
        let c = contracts.command(&op).unwrap();
        assert!(
            c.tier == news_hotline::Tier::R || news_hotline::AGENT_COMMANDS.contains(&op.as_str()),
            "{op} is H-tier and not an agent command"
        );
        assert!(
            !op.starts_with("credential.") && op != "credential.list",
            "{op}"
        );
    }
}

#[tokio::test]
async fn the_service_refuses_an_agent_everything_outside_its_list() {
    let fake = Fake::new(Scenario::NeedsYou);
    let refused = |e: NewsError| {
        assert_eq!(e.code, news_core::ErrorCode::Gated, "{e}");
        assert_eq!(e.details.as_ref().unwrap()["refusal"], "not_board", "{e}");
    };
    for (cmd, args) in [
        (
            "credential.set",
            json!({"name": "fred-api-key", "value": "sentinel-x"}),
        ),
        ("credential.delete", json!({"name": "fred-api-key"})),
        (
            "standing.set",
            json!({"base_version": 1, "changes": [{"key": "chief.stall_minutes", "value": 30}]}),
        ),
        ("service.update", json!({})),
        ("docker.stop", json!({"container": "news-postgres"})),
        ("home.rollback", json!({"version": 1})),
        ("lineup.cancel", json!({"run": "r_q8d1"})),
        ("run.pause", json!({"run": "r_a7k2"})),
    ] {
        refused(fake.call(cmd, args).await.unwrap_err());
    }
    // Its own commands pass the frame layer (the fixtures answer them).
    assert!(
        fake.call("run.cancel", json!({"run": "r_q8d1"}))
            .await
            .is_ok()
    );
    // The same commands from a plain terminal client are all refused, the agent's included.
    let terminal = Arc::new(Fake {
        svc: FixtureService::new(Scenario::NeedsYou).unwrap(),
        peer: Peer {
            client: Client::Other(Refusal::NotBoard),
            ..Peer::board()
        },
        seen: Mutex::default(),
    });
    refused(
        terminal
            .call("run.cancel", json!({"run": "r_q8d1"}))
            .await
            .unwrap_err(),
    );
    // And from an agent running inside a run's AI job, never.
    let in_job = Fake {
        svc: FixtureService::new(Scenario::NeedsYou).unwrap(),
        peer: Peer {
            in_marker_job: true,
            ..Peer::agent()
        },
        seen: Mutex::default(),
    };
    let e = in_job
        .call("run.cancel", json!({"run": "r_q8d1"}))
        .await
        .unwrap_err();
    assert_eq!(e.details.as_ref().unwrap()["refusal"], "in_ai_job");
}
