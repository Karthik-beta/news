//! `sources.list` and `usage.history` through the Hotline handlers against a real database, called as
//! a terminal would (they are R-tier). Time is a `ManualClock`; the Rota time zone is set so the day
//! boundaries are not the laptop's.

use super::fixture::Fixture;
use chrono::{DateTime, Utc};
use news_chief::{Chief, IfBusy, StartReq};
use news_core::clock::ManualClock;
use news_hotline::{Bus, Peer, Service};
use serde_json::{Map, Value, json};
use std::sync::Arc;

fn t(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

/// The service with an up state and a core on `f`'s database, and a terminal-side call to it.
async fn call(f: &Fixture, clock: &ManualClock, cmd: &'static str, args: Value) -> Value {
    let state = Arc::new(news_service::State::default());
    state.set(news_chief::board::ServiceState::Up);
    let bureau = Arc::new(news_service::handlers::Bureau::new(
        state,
        Arc::new(Bus::default()),
        Arc::new(news_service::log::LogRing::default()),
    ));
    bureau.set_core(Some(Arc::new(news_service::handlers::Core {
        db: f.pool.clone(),
        chief: Chief::new(f.pool.clone(), Arc::new(clock.clone())),
        policy: Arc::new(news_chief::AllowAll),
        stopper: Arc::new(news_chief::NoStopper),
    })));
    let terminal = Peer {
        client: news_hotline::Client::Other(news_hotline::Refusal::NotBoard),
        ..Peer::board()
    };
    let svc: Arc<dyn Service> = bureau;
    let (mut client, server) = tokio::io::duplex(1 << 20);
    let h = tokio::spawn(news_hotline::serve_conn(server, terminal, svc));
    let env = news_hotline::call(&mut client, "t-1", cmd, args)
        .await
        .unwrap();
    drop(client);
    let _ = h.await;
    env
}

fn vault(target: &str) -> Option<String> {
    (target == "news/fred-api-key").then(|| "S3CRET-KEY-VALUE".to_owned())
}

async fn source(f: &Fixture, id: &str, auth_env: Option<&str>, contact: bool, enabled: bool) {
    sqlx::query(
        "insert into sources (source_id, name, publisher, connector, base_url, source_tier, licence, attribution,
                              redistribution, image_policy, auth_env, rate_per_sec, regions, categories,
                              enabled, requires_contact_email)
         values ($1, $2, 'Publisher', $1, 'https://example.org/', 2, 'custom', 'Source: ' || $2, false, 'none',
                 $3, 0.5, '{us}', '{economy}', $4, $5)",
    )
    .bind(id)
    .bind(format!("Source {id}"))
    .bind(auth_env)
    .bind(enabled)
    .bind(contact)
    .execute(&f.pool)
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn sources_list_says_what_is_set_but_never_the_value() {
    news_core::secrets::set_credential_reader(vault);
    let f = Fixture::migrated().await;
    let clock = ManualClock::new(t("2026-12-01T10:00:00Z"));
    source(&f, "a-keyed", Some("FRED_API_KEY"), false, true).await;
    // A variable no registry entry names can never resolve, whatever the environment holds.
    source(&f, "b-missing", Some("NEWS_TEST_NOT_A_SECRET"), false, true).await;
    source(&f, "c-contact", None, true, false).await;
    source(&f, "d-plain", None, false, true).await;
    for (id, last) in [
        ("a-keyed", "2026-12-01T09:00:00Z"),
        ("d-plain", "2026-12-01T08:00:00Z"),
    ] {
        sqlx::query(
            "insert into fetch_state (url_hash, url, source_id, last_status, last_fetched)
             values (sha256(convert_to($1::text, 'UTF8')), 'https://example.org/x', $1, 200, $2)",
        )
        .bind(id)
        .bind(t(last))
        .execute(&f.pool)
        .await
        .unwrap();
    }
    // a-keyed failed after its last success, and the error text holds the key and a URL password;
    // d-plain failed before its last success; the older error of a-keyed must not win.
    for (id, at, message) in [
        ("a-keyed", "2026-12-01T05:00:00+00:00", "old failure"),
        (
            "a-keyed",
            "2026-12-01T09:30:00+00:00",
            "GET https://bot:hunter2@example.org/x?api_key=S3CRET-KEY-VALUE returned 503",
        ),
        ("d-plain", "2026-12-01T07:00:00+00:00", "timed out"),
    ] {
        sqlx::query(
            "insert into jobs (kind, pool, args, state, error_class, errors, finished_at)
             values ('source.discover', 'net', jsonb_build_object('source_id', $1::text), 'discarded', 'transient',
                     jsonb_build_array(jsonb_build_object('class', 'transient', 'message', $3::text, 'at', $2::text, 'attempt', 1)),
                     now())",
        )
        .bind(id)
        .bind(at)
        .bind(message)
        .execute(&f.pool)
        .await
        .unwrap();
    }
    news_standing::set(
        &f.pool,
        1,
        &[("wire.contact_email".into(), json!("editor@example.org"))],
        None,
        &|_: &news_standing::Schedule| Ok(()),
    )
    .await
    .unwrap();

    let env = call(&f, &clock, "sources.list", json!({})).await;
    assert_eq!(env["ok"], true, "{env}");
    news_hotline::contracts()
        .check_output("sources.list", &env["data"])
        .unwrap_or_else(|e| panic!("{e}\n{env}"));
    let text = env.to_string();
    for secret in ["S3CRET-KEY-VALUE", "hunter2", "editor@example.org"] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    let items = env["data"]["items"].as_array().unwrap();
    let ids: Vec<_> = items
        .iter()
        .map(|i| i["source_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["a-keyed", "b-missing", "c-contact", "d-plain"]);
    let [a, b, c, d] = [&items[0], &items[1], &items[2], &items[3]];

    assert_eq!(
        (&a["needs_key"], &a["key_set"], &a["key_secret"]),
        (&json!(true), &json!(true), &json!("fred-api-key"))
    );
    assert_eq!(
        (&b["needs_key"], &b["key_set"], &b["key_secret"]),
        (&json!(true), &json!(false), &Value::Null)
    );
    assert_eq!(
        (&c["needs_contact"], &c["contact_set"], &c["enabled"]),
        (&json!(true), &json!(true), &json!(false))
    );
    assert_eq!(
        (
            &d["needs_key"],
            &d["key_set"],
            &d["needs_contact"],
            &d["contact_set"]
        ),
        (&json!(false), &Value::Null, &json!(false), &Value::Null)
    );
    assert_eq!(a["licence"], "custom");
    assert_eq!(a["attribution"], "Source: Source a-keyed");

    assert_eq!(a["last_outcome"], "failed");
    assert_eq!(a["last_success_at"], "2026-12-01T09:00:00Z");
    assert_eq!(a["last_fetch_at"], "2026-12-01T09:30:00Z");
    let message = a["last_error"]["message"].as_str().unwrap();
    assert!(
        message.contains("returned 503") && message.contains("***"),
        "{message}"
    );
    assert_eq!(a["last_error"]["class"], "transient");
    assert_eq!(d["last_outcome"], "ok");
    assert_eq!(d["last_error"]["message"], "timed out");
    assert_eq!(
        (&b["last_outcome"], &b["last_error"], &b["last_fetch_at"]),
        (&json!("never"), &Value::Null, &Value::Null)
    );
}

async fn ai_call(f: &Fixture, at: &str, run: Option<uuid::Uuid>, io: (i64, i64, i64), cost: f64) {
    sqlx::query(
        "insert into ai_calls (at, run_id, job_id, step, model, tokens_in, tokens_out, cache_read, tokens, est_cost_usd, input_file)
         values ($1, $2, 1, 'A1', 'sonnet', $3, $4, $5, $3 + $4, $6, 'in.md')",
    )
    .bind(t(at))
    .bind(run)
    .bind(io.0)
    .bind(io.1)
    .bind(io.2)
    .bind(cost)
    .execute(&f.pool)
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn usage_history_sums_ai_calls_per_local_day_and_preset() {
    let f = Fixture::migrated().await;
    // 2026-12-02 01:00 UTC is 14:00 on 2 December in Auckland: the days are the Rota zone's, not UTC's.
    let clock = ManualClock::new(t("2026-12-02T01:00:00Z"));
    news_standing::set(
        &f.pool,
        1,
        &[
            ("rota.time_zone".into(), json!("Pacific/Auckland")),
            ("quota.bureau_daily_tokens".into(), json!(2_000_000)),
        ],
        None,
        &|_: &news_standing::Schedule| Ok(()),
    )
    .await
    .unwrap();
    let run = Chief::new(f.pool.clone(), Arc::new(clock.clone()))
        .start(StartReq::board("frontpage", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .run_id;
    // 1 Dec 23:30 and 2 Dec 00:30 in Auckland; the third is 2 Dec; the last is out of a two-day window.
    ai_call(&f, "2026-12-01T10:30:00Z", Some(run), (100, 50, 1000), 0.25).await;
    ai_call(&f, "2026-12-01T11:30:00Z", None, (10, 5, 0), 0.05).await;
    ai_call(&f, "2026-12-02T00:30:00Z", Some(run), (20, 10, 0), 0.10).await;
    ai_call(&f, "2026-11-20T00:30:00Z", Some(run), (999, 999, 999), 9.0).await;

    let env = call(&f, &clock, "usage.history", json!({"days": 2})).await;
    assert_eq!(env["ok"], true, "{env}");
    let data = &env["data"];
    news_hotline::contracts()
        .check_output("usage.history", data)
        .unwrap_or_else(|e| panic!("{e}\n{env}"));
    assert_eq!(data["time_zone"], "Pacific/Auckland");
    assert_eq!(data["cap_daily_tokens"], 2_000_000);
    assert_eq!(data["reserve_daily_tokens"], Value::Null);
    assert!(
        data["cost_note"]
            .as_str()
            .unwrap()
            .contains("API-equivalent estimate")
    );
    let items = data["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let (d1, d2) = (&items[0], &items[1]);
    assert_eq!(
        (
            &d1["day"],
            &d1["calls"],
            &d1["tokens_in"],
            &d1["tokens_out"],
            &d1["cache_read"]
        ),
        (
            &json!("2026-12-01"),
            &json!(1),
            &json!(100),
            &json!(50),
            &json!(1000)
        )
    );
    assert_eq!(d1["tokens_counted"], 150);
    assert_eq!(
        d1["by_preset"],
        json!([{"preset": "frontpage", "calls": 1, "tokens_in": 100, "tokens_out": 50,
        "cache_read": 1000, "tokens_counted": 150, "est_cost_usd": 0.25}])
    );
    assert_eq!(
        (&d2["day"], &d2["calls"], &d2["tokens_in"]),
        (&json!("2026-12-02"), &json!(2), &json!(30))
    );
    let presets: Vec<_> = d2["by_preset"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["preset"].clone())
        .collect();
    assert_eq!(presets, [Value::Null, json!("frontpage")]);
    assert!((d2["est_cost_usd"].as_f64().unwrap() - 0.15).abs() < 1e-9);
    assert_eq!(data["totals"]["calls"], 3);
    assert!((data["totals"]["est_cost_usd"].as_f64().unwrap() - 0.40).abs() < 1e-9);

    // The default window is seven days, zero-filled, and the range is checked.
    let env = call(&f, &clock, "usage.history", json!({})).await;
    assert_eq!(env["data"]["items"].as_array().unwrap().len(), 7);
    assert_eq!(env["data"]["items"][0]["calls"], 0);
    assert_eq!(env["data"]["items"][5]["calls"], 1);
    for bad in [0, 91] {
        let env = call(&f, &clock, "usage.history", json!({"days": bad})).await;
        assert_eq!(env["error"]["code"], "usage", "{env}");
    }
}
