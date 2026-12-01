//! The service's real output against the frozen Hotline contract (`contracts/hotline/`).
//!
//! The handlers that read PostgreSQL are checked by the `--ignored` PostgreSQL tests
//! (`check_output` in `crates/news/tests/postgres/`). These tests cover what needs no database, and
//! `recorded` turns two of those outputs into fixtures: `fixtures/recorded/<cmd>.json` is what the
//! code produces now, so a change to `presets.rs` or Standing's registry fails here until the contract
//! and the fixture are updated (README, "Updating the contract").
//!
//! `NEWS_HOTLINE_RECORD=1 cargo test -p news-service contract::` rewrites the recorded fixtures.

use crate::State;
use crate::handlers::Bureau;
use crate::log::LogRing;
use chrono::{TimeZone, Utc};
use news_chief::board::ServiceState;
use news_hotline::{Bus, Peer, Service, contracts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

fn recorded(cmd: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/hotline/fixtures/recorded")
        .join(format!("{cmd}.json"))
}

/// The request and reply frames for one successful call, checked against the contract, then compared
/// with (or, when recording, written to) `fixtures/recorded/<cmd>.json`.
fn check_recorded(cmd: &str, name: &str, note: &str, args: Value, data: Value) {
    let c = contracts();
    c.check_args(cmd, &args).unwrap();
    c.check_output(cmd, &data).unwrap();
    let request = json!({"v": 1, "id": "b-1", "cmd": cmd, "args": args});
    let reply = json!({"v": 1, "id": "b-1",
        "envelope": {"ok": true, "data": data, "warnings": [], "truncated": false}});
    c.check_frame("request", &request).unwrap();
    c.check_frame("reply", &reply).unwrap();
    let doc = json!({"cmd": cmd, "cases": [{"name": name, "note": note, "request": request, "reply": reply}]});
    let path = recorded(cmd);
    if std::env::var_os("NEWS_HOTLINE_RECORD").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = serde_json::to_string_pretty(&doc).unwrap();
        std::fs::write(&path, text + "\n").unwrap();
        return;
    }
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "{}: {e}; record it with NEWS_HOTLINE_RECORD=1",
                path.display()
            )
        }))
        .unwrap();
    assert_eq!(
        on_disk, doc,
        "{cmd}: the service no longer produces fixtures/recorded/{cmd}.json; update the contract if the change is intended, then re-record with NEWS_HOTLINE_RECORD=1"
    );
}

#[test]
fn recorded_run_presets_is_the_catalogue() {
    check_recorded(
        "run.presets",
        "the_eleven_presets",
        "Recorded from news_chief::presets::catalogue_json(): every preset with its arguments, steps and gates.",
        json!({}),
        news_chief::presets::catalogue_json(),
    );
}

#[test]
fn recorded_standing_get_is_standings_registry() {
    let at = Utc.with_ymd_and_hms(2026, 11, 30, 21, 5, 12).unwrap();
    let settings = json!({"quiet_hours.enabled": true, "quiet_hours.start": "22:30"});
    let standing = news_standing::Standing {
        version: 7,
        created_at: at,
        settings: settings.as_object().cloned().unwrap_or_default(),
    };
    check_recorded(
        "standing.get",
        "quiet_hours_keys",
        "Recorded from Standing::items: two keys set, the rest at their defaults.",
        json!({"prefix": "quiet_hours."}),
        standing.items(Some("quiet_hours.")),
    );
}

fn bureau(state: ServiceState, reason: Option<&str>) -> Bureau {
    let b = Bureau::new(
        Arc::new(State::default()),
        Arc::new(Bus::default()),
        Arc::new(LogRing::default()),
    );
    b.state.set(state);
    b.set_reason(reason.map(str::to_owned));
    b
}

#[tokio::test]
async fn service_ping_answers_the_contract_in_every_state() {
    for state in [
        ServiceState::Starting,
        ServiceState::WaitingForDatabase,
        ServiceState::Recovering,
        ServiceState::Up,
        ServiceState::Stopping,
    ] {
        let b = bureau(state, Some("a reason"));
        let data = b.handle("service.ping", json!({}), &Peer::board()).await;
        let data = data.unwrap();
        contracts().check_output("service.ping", &data).unwrap();
        assert_eq!(data["state"], state.as_str());
        // Every contracted command, sorted, in every state (Board gates features on it).
        let mut all: Vec<String> = contracts().commands().map(|c| c.name.clone()).collect();
        all.sort();
        assert_eq!(data["commands"], json!(all));
        assert!(all.iter().any(|c| c == "sources.probe"));
    }
}

#[tokio::test]
async fn service_log_pages_are_within_the_contract() {
    let b = bureau(ServiceState::Up, None);
    for i in 0..2100 {
        let level = ["info", "warn", "error"][i % 3];
        b.log.push(level, "chief", &format!("line {i}"), None);
    }
    for args in [
        json!({}),
        json!({"limit": 500}),
        json!({"after_seq": 2000, "limit": 500}),
        json!({"level": "warn", "limit": 5}),
    ] {
        contracts().check_args("service.log", &args).unwrap();
        let data = b.handle("service.log", args, &Peer::board()).await;
        let data = data.unwrap();
        contracts().check_output("service.log", &data).unwrap();
        // Every line is also an event on the `service` topic.
        for line in data["items"].as_array().unwrap() {
            contracts().check_event("service", line).unwrap();
        }
    }
    // The ring keeps 2,000 lines, and a page is at most the contract's 500.
    let all = b.log.read(0, 500, None);
    assert_eq!(all["last_seq"], 2100);
    assert_eq!(all["items"][0]["seq"], 101);
}
