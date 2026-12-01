//! The other direction of the Hotline contract (`contracts/hotline/`): every command it freezes has a
//! handler in the service, and what the handlers answer fits the schemas.
//!
//! The command table the server uses comes from `commands/*.schema.json`, not from the handlers, so a
//! schema with no handler would pass every schema-only test while the service answers
//! `usage: unknown command`. This test sends every fixture request (all 30 commands) through
//! `news_hotline::serve_conn` to a test Bureau on a real database, as Board (`Peer::board()`), and checks
//! that no reply is `unknown command`, that every `ok` reply passes `check_output` and that every error
//! code is one the command declares (`x-news-errors`, or the frame layer's own).
//!
//! The fixtures' ids do not exist in the test database, so most replies are `not_found` or
//! `precondition`: that is enough to show that a handler ran and that its error is a declared one.
//! `docker.*` runs against a stub `docker` command line. `service.update` needs no stub: the test binary
//! is not the installed `news.exe`, so it answers `precondition` before touching anything.
//! `home.rollback` reads the write API's origin from the environment and would reach the live API if it
//! were set, so the test refuses to run then.

use super::fixture::Fixture;
use news_chief::board::ServiceState;
use news_chief::{AllowAll, Chief, NoStopper};
use news_core::clock::ManualClock;
use news_hotline::{Bus, CONTRACTS, Peer, Service, contracts};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PS: &str = r#"{"Names":"news-postgres","Image":"pgvector/pgvector:0.8.1-pg17","State":"running","Status":"Up 2 hours (healthy)"}
{"Names":"news-otel","Image":"otel/opentelemetry-collector-contrib:0.139.0","State":"exited","Status":"Exited (0) 3 minutes ago"}"#;

/// `docker` as the Docker handlers see it: `ps` lists two containers, everything else succeeds.
struct StubDocker;

impl news_service::docker::Runner for StubDocker {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        if args.first() == Some(&"ps") {
            Ok(PS.to_owned())
        } else {
            Ok(String::new())
        }
    }
}

fn read_cases(dir: &Path, out: &mut Vec<(String, Value)>) {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for f in files {
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        for c in doc["cases"].as_array().into_iter().flatten() {
            out.push((format!("{}: {}", f.display(), c["name"]), c.clone()));
        }
    }
}

fn declared_codes(cmd: &str) -> BTreeSet<String> {
    let text = CONTRACTS
        .iter()
        .find(|(p, _)| *p == format!("hotline/commands/{cmd}.schema.json"))
        .unwrap()
        .1;
    let schema: Value = serde_json::from_str(text).unwrap();
    let mut codes: BTreeSet<String> = schema["x-news-errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    // The frame layer's own codes (contracts/hotline/README.md, "Wire format").
    codes.extend(["usage", "internal", "gated", "upstream_unavailable"].map(String::from));
    codes
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn every_contracted_command_has_a_handler_and_answers_within_the_contract() {
    assert!(
        std::env::var_os(news_press::api::ORIGIN_VAR).is_none(),
        "unset {}: home.rollback would reach the live write API",
        news_press::api::ORIGIN_VAR
    );
    let f = Fixture::migrated().await;
    let clock = ManualClock::new("2026-12-01T09:00:00Z".parse().unwrap());
    let state = Arc::new(news_service::State::default());
    state.set(ServiceState::Up);
    let bureau = Arc::new(
        news_service::handlers::Bureau::new(
            state,
            Arc::new(Bus::default()),
            Arc::new(news_service::log::LogRing::default()),
        )
        .with_docker(Arc::new(StubDocker)),
    );
    bureau.set_core(Some(Arc::new(news_service::handlers::Core {
        db: f.pool.clone(),
        chief: Chief::new(f.pool.clone(), Arc::new(clock)),
        policy: Arc::new(AllowAll),
        stopper: Arc::new(NoStopper),
    })));
    let svc: Arc<dyn Service> = bureau;

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/hotline/fixtures");
    let mut cases = Vec::new();
    read_cases(&dir, &mut cases);
    read_cases(&dir.join("recorded"), &mut cases);

    let mut sent = BTreeSet::new();
    let mut handled = BTreeSet::new();
    for (what, c) in &cases {
        if c["request_invalid"] == true {
            continue; // the frame layer rejects these before any handler (tests/fixtures.rs)
        }
        let cmd = c["request"]["cmd"].as_str().unwrap();
        sent.insert(cmd.to_owned());
        let (mut client, server) = tokio::io::duplex(1 << 20);
        let conn = tokio::spawn(news_hotline::serve_conn(server, Peer::board(), svc.clone()));
        let env = news_hotline::call(&mut client, "t-1", cmd, c["request"]["args"].clone())
            .await
            .unwrap();
        drop(client);
        let _ = conn.await;

        if env["ok"] == true {
            contracts()
                .check_output(cmd, &env["data"])
                .unwrap_or_else(|e| panic!("{what}: {cmd}'s reply breaks its contract: {e}"));
            handled.insert(cmd.to_owned());
            continue;
        }
        let code = env["error"]["code"].as_str().unwrap();
        let message = env["error"]["message"].as_str().unwrap_or_default();
        assert!(
            !(code == "usage" && message.starts_with("unknown command")),
            "{what}: the contract has {cmd}, but the service has no handler for it: {message}"
        );
        assert!(
            declared_codes(cmd).contains(code),
            "{what}: {cmd} answered {code} ({message}), which its x-news-errors does not declare"
        );
        handled.insert(cmd.to_owned());
    }
    let all: BTreeSet<String> = contracts().commands().map(|c| c.name.clone()).collect();
    assert_eq!(sent, all, "every command has a fixture request");
    assert_eq!(handled, all, "every command was answered by a handler");
}
