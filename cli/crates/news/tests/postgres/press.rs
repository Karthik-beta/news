//! Press against a real database and the scripted fake write API (no network): staging inside the
//! G-tier check, the drain, resends under the same key, dead rows, and the index budget.

use super::fixture::Fixture;
use chrono::{DateTime, TimeZone, Utc};
use news_chief::driver::{Handlers, StepCx, StepError, StepHandler, StepOutcome};
use news_chief::gates::{self, GRequest};
use news_chief::presets::GCommand;
use news_chief::{BoxFut, Chief, IfBusy, StartReq};
use news_core::ErrorCode;
use news_core::clock::ManualClock;
use news_press::api::{Client, page_key};
use news_press::fake::{FakeApi, Fault};
use news_press::{bundle, store};
use news_wire::pace::VirtualClock;
use serde_json::{Map, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 23, 9, 0, 0).unwrap()
}

fn work(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("news-press-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

const FILES: [(&str, &str); 2] = [("index.html", "<!doctype html>"), ("data.json", "{}")];

#[allow(clippy::too_many_arguments)]
/// A page row at version `v` with the bundle `sha`.
async fn page(
    f: &Fixture,
    id: &str,
    status: &str,
    index: &str,
    tier: i16,
    flags: &[&str],
    sha: &[u8],
    story: Option<i64>,
) {
    sqlx::query(
        "insert into pages (page_id, slug, story_id, tier, version, status, index_status, bundle_sha, flags, published_at)
         values ($1, $1, $2, $3, 1, $4, $5, $6, $7, now())",
    )
    .bind(id)
    .bind(story)
    .bind(tier)
    .bind(status)
    .bind(index)
    .bind(sha)
    .bind(flags.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    .execute(&f.pool)
    .await
    .unwrap();
}

async fn story(f: &Fixture, key: &str, score: f64) -> i64 {
    let id: i64 = sqlx::query_scalar(
        "insert into stories (event_key, first_seen, last_seen) values ($1, now(), now()) returning story_id",
    )
    .bind(key)
    .fetch_one(&f.pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into scores (story_id, computed_at, scorer_version, components, total, explain)
         values ($1, now(), 'v1', '{}', $2::numeric, 'x')",
    )
    .bind(id)
    .bind(score)
    .execute(&f.pool)
    .await
    .unwrap();
    id
}

fn client(api: &Arc<FakeApi>) -> (Client, Arc<VirtualClock>) {
    let clock = Arc::new(VirtualClock::new(t0()));
    (Client::new(api.clone(), clock.clone()), clock)
}

/// The Edition's publish step: authorise, stage a page and the index budget, in one transaction.
struct Publish {
    work: PathBuf,
}

impl StepHandler for Publish {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let mut tx = cx.db.begin().await.unwrap();
            // The Budget (set by Nose's plan in a real run) names the pages this step may publish.
            sqlx::query(
                r#"update runs set budget = '{"items": ["a-page", "d-page"]}' where run_id = $1"#,
            )
            .bind(cx.run_id)
            .execute(&mut *tx)
            .await
            .unwrap();
            let mut auth = gates::authorize(
                &mut tx,
                GRequest {
                    run_id: cx.run_id,
                    step_seq: cx.seq,
                    command: GCommand::Publish,
                    item: Some("a-page"),
                },
            )
            .await
            .unwrap();
            let sha = bundle::load(&self.work, "a-page", 1).unwrap().bundle_sha;
            // The authorisation covers a-page only.
            let other = store::stage_put(&mut auth, "b1", 1, &[7u8; 32], cx.now).await;
            assert_eq!(other.unwrap_err().code, ErrorCode::Gated);
            let other = store::stage_withdraw(&mut auth, "b1", "not allowed here", cx.now).await;
            assert_eq!(other.unwrap_err().code, ErrorCode::Gated);
            let first = store::stage_put(&mut auth, "a-page", 1, &sha, cx.now)
                .await
                .unwrap();
            // Staging again is the same row (a re-entered step).
            assert_eq!(
                store::stage_put(&mut auth, "a-page", 1, &sha, cx.now)
                    .await
                    .unwrap(),
                first
            );
            // A dead row for d-page, staged again, is back on the list to send.
            let d_sha = bundle::load(&self.work, "d-page", 1).unwrap().bundle_sha;
            sqlx::query(
                "insert into publish_outbox (page_id, version, bundle_sha, idempotency_key, op, run_id, dead_at, last_error)
                 values ('d-page', 1, $1, $2, 'put_page', $3, now(), 'old 400')",
            )
            .bind(&d_sha[..])
            .bind(page_key("d-page", 1, &gates::hex(&d_sha), "put_page").unwrap())
            .bind(cx.run_id)
            .execute(&mut *tx)
            .await
            .unwrap();
            let mut auth = gates::authorize(
                &mut tx,
                GRequest {
                    run_id: cx.run_id,
                    step_seq: cx.seq,
                    command: GCommand::Publish,
                    item: Some("d-page"),
                },
            )
            .await
            .unwrap();
            store::stage_put(&mut auth, "d-page", 1, &d_sha, cx.now)
                .await
                .unwrap();
            // The budget pick is step-wide: no item.
            let mut auth = gates::authorize(
                &mut tx,
                GRequest {
                    run_id: cx.run_id,
                    step_seq: cx.seq,
                    command: GCommand::Publish,
                    item: None,
                },
            )
            .await
            .unwrap();
            let picks = store::stage_index_promotions(&mut auth, 2, cx.now)
                .await
                .unwrap();
            let again = store::stage_index_promotions(&mut auth, 2, cx.now)
                .await
                .unwrap();
            assert!(again.is_empty(), "the day's cap is used up");
            tx.commit().await.unwrap();
            let ids: Vec<_> = picks.iter().map(|p| p.page_id.clone()).collect();
            Ok(StepOutcome::Done(json!({"picked": ids})))
        })
    }
}

struct Done;
impl StepHandler for Done {
    fn run<'a>(&'a self, _: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async { Ok(StepOutcome::Done(json!({}))) })
    }
}

struct Skip;
impl StepHandler for Skip {
    fn run<'a>(&'a self, _: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async { Ok(StepOutcome::Skip("review_plan is off".into())) })
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn an_authorised_step_stages_and_the_drain_publishes_and_promotes_within_the_budget() {
    let f = Fixture::migrated().await;
    let dir = work("edition");
    let sha = bundle::write(&dir, "a-page", 1, &FILES);
    page(&f, "a-page", "draft", "noindex", 2, &[], &sha, None).await;
    let d_sha = bundle::write(&dir, "d-page", 1, &FILES);
    page(&f, "d-page", "ready", "noindex", 2, &[], &d_sha, None).await;
    // Four published, not indexed: b2 is Tier 1 with a new series, b3 is templated, b1 and b4 plain.
    let (s1, s2, s3, s4) = (
        story(&f, "e1", 60.0).await,
        story(&f, "e2", 55.0).await,
        story(&f, "e3", 99.0).await,
        story(&f, "e4", 40.0).await,
    );
    for (id, tier, flags, s) in [
        ("b1", 2, vec![], s1),
        ("b2", 1, vec![], s2),
        ("b3", 1, vec!["templated"], s3),
        ("b4", 2, vec![], s4),
    ] {
        page(
            &f,
            id,
            "published",
            "noindex",
            tier,
            &flags,
            &[7u8; 32],
            Some(s),
        )
        .await;
    }
    sqlx::query("insert into page_refs (page_id, version, ref) values ('b2', 1, 'sr_gdp_growth')")
        .execute(&f.pool)
        .await
        .unwrap();

    let handlers = [
        "preflight",
        "discover",
        "stories",
        "plan",
        "brief",
        "write",
        "render",
        "spotcheck",
        "promote",
    ]
    .into_iter()
    .fold(Handlers::default(), |h, s| {
        h.with(&format!("edition.{s}"), Arc::new(Done))
    })
    .with("edition.review", Arc::new(Skip))
    .with("edition.publish", Arc::new(Publish { work: dir.clone() }));
    let clock = ManualClock::new(t0());
    let ch = Chief::builder(f.pool.clone(), Arc::new(clock))
        .handlers(handlers)
        .build();
    let run = ch
        .start(StartReq::board("edition", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    for _ in 0..100 {
        let st = f
            .scalar_str(&format!(
                "select status from runs where run_id = '{}'",
                run.run_id
            ))
            .await;
        if st == "succeeded" {
            break;
        }
        assert!(st != "failed", "the run failed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Staged in the step's transaction: the page is ready, with its row and the two promotions.
    assert_eq!(
        f.scalar_str("select status from pages where page_id = 'a-page'")
            .await,
        "ready"
    );
    // a-page has one put; d-page's dead row was revived, not duplicated; nothing else was staged
    // (b1, which the authorisation did not cover, has none).
    assert_eq!(
        f.scalar_str("select string_agg(page_id, ',' order by page_id) from publish_outbox where op = 'put_page'")
            .await,
        "a-page,d-page"
    );
    assert_eq!(
        f.scalar_str("select string_agg(page_id, ',' order by outbox_id) from publish_outbox where op = 'index_promote'").await,
        "b2,b1",
        "Tier 1 and a new series first; the templated page is skipped; the cap is 2"
    );

    let api = Arc::new(FakeApi::new());
    let (c, _) = client(&api);
    let out = store::drain(&f.pool, &c, &dir, Some(run.run_id))
        .await
        .unwrap();
    assert_eq!((out.sent, out.dead, out.unknown), (4, 0, 0));
    assert_eq!(
        f.scalar_i64("select count(*) from publish_outbox where dead_at is not null")
            .await,
        0,
        "the dead row was revived and sent"
    );
    assert_eq!(
        f.scalar_str("select status from pages where page_id = 'a-page'")
            .await,
        "published"
    );
    assert_eq!(f.scalar_str("select string_agg(page_id, ',' order by page_id) from pages where index_status = 'index'").await, "b1,b2");
    // The first request is the page's put under page:version:sha, then the promotions.
    let reqs = api.requests();
    assert_eq!(
        reqs[0].idempotency_key,
        page_key("a-page", 1, &gates::hex(&sha), "put_page").unwrap()
    );
    assert_eq!(reqs.len(), 4);
    // A second drain sends nothing; prune then removes the page's working files.
    assert_eq!(store::drain(&f.pool, &c, &dir, None).await.unwrap().sent, 0);
    let (files, _) = news_press::prune::prune(&f.pool, &dir).await.unwrap();
    assert_eq!(
        files, 6,
        "manifest, index.html and data.json of a-page and d-page"
    );
    let stats = store::stats(&f.pool, 2, t0()).await.unwrap();
    assert!(
        stats["text"]
            .as_str()
            .unwrap()
            .contains("Index promotions today: 2 of 2")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An outbox row as an earlier process left it, never sent.
async fn staged(f: &Fixture, id: &str, sha: &[u8; 32]) {
    page(f, id, "ready", "noindex", 2, &[], sha, None).await;
    sqlx::query(
        "insert into publish_outbox (page_id, version, bundle_sha, idempotency_key, op) values ($1, 1, $2, $3, 'put_page')",
    )
    .bind(id)
    .bind(&sha[..])
    .bind(page_key(id, 1, &gates::hex(sha), "put_page").unwrap())
    .execute(&f.pool)
    .await
    .unwrap();
}

/// A run that staged nothing needs neither the write API's origin nor its key: the live publisher
/// sends nothing and says so. With a row waiting it asks for the origin, as it always did.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn the_live_drain_needs_the_origin_only_when_a_row_is_waiting() {
    use news::steps::tools::{HttpPress, PagePublisher};
    if std::env::var(news_press::api::ORIGIN_VAR).is_ok() {
        eprintln!("skipped: NEWS_API_ORIGIN is set in this environment");
        return;
    }
    let f = Fixture::migrated().await;
    let dir = work("no-origin");
    let run = Uuid::new_v4();
    let none = HttpPress.drain(&f.pool, &dir, run).await.unwrap();
    assert_eq!(none, store::Drained::default());

    // A row of no run is waiting for any run's drain (an earlier process left it).
    let sha = bundle::write(&dir, "p-wait", 1, &FILES);
    staged(&f, "p-wait", &sha).await;
    let err = HttpPress.drain(&f.pool, &dir, run).await.unwrap_err();
    assert!(err.message.contains("NEWS_API_ORIGIN"), "{}", err.message);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_crash_between_ready_and_sent_resends_the_same_key_once() {
    let f = Fixture::migrated().await;
    let dir = work("crash");
    let sha = bundle::write(&dir, "p-one", 1, &FILES);
    staged(&f, "p-one", &sha).await;
    let key = page_key("p-one", 1, &gates::hex(&sha), "put_page").unwrap();

    // The API is down for the whole first drain: the row stays unsent, marked no-answer, and the page
    // is still ready, so nothing is half-published.
    let api = Arc::new(FakeApi::new());
    api.script((0..5).map(|_| Fault::Unreachable));
    let (c, _) = client(&api);
    let out = store::drain(&f.pool, &c, &dir, None).await.unwrap();
    assert_eq!((out.sent, out.unknown), (0, 1));
    assert_eq!(
        f.scalar_str("select status from pages where page_id = 'p-one'")
            .await,
        "ready"
    );
    assert_eq!(
        f.scalar_i64("select attempts::bigint from publish_outbox")
            .await,
        5
    );
    assert_eq!(f.scalar_i64("select count(*) from publish_outbox where unknown_since is not null and sent_at is null").await, 1);

    // The next drain (a new process) sends the same key; the API applies it once.
    let out = store::drain(&f.pool, &c, &dir, None).await.unwrap();
    assert_eq!(out.sent, 1);
    assert_eq!(api.applied(), std::slice::from_ref(&key));
    assert!(api.requests().iter().all(|r| r.idempotency_key == key));
    assert_eq!(
        f.scalar_str("select status from pages where page_id = 'p-one'")
            .await,
        "published"
    );

    // Sent but never recorded (the answer was lost, then the process died): the row is unsent, the API
    // replays its stored answer, and nothing is written twice.
    sqlx::query("update publish_outbox set sent_at = null, response = null")
        .execute(&f.pool)
        .await
        .unwrap();
    assert_eq!(store::drain(&f.pool, &c, &dir, None).await.unwrap().sent, 1);
    assert_eq!(api.applied().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_4xx_or_a_bad_bundle_goes_on_the_dead_list_and_the_next_row_still_goes() {
    let f = Fixture::migrated().await;
    let dir = work("dead");
    let a = bundle::write(&dir, "p-a", 1, &FILES);
    let c_sha = bundle::write(&dir, "p-c", 1, &FILES);
    staged(&f, "p-a", &a).await;
    staged(&f, "p-b", &[9u8; 32]).await; // no bundle on disk
    staged(&f, "p-c", &c_sha).await;
    let api = Arc::new(FakeApi::new());
    api.script([Fault::Status(400, "invalid_bundle", None)]);
    let (c, _) = client(&api);
    let out = store::drain(&f.pool, &c, &dir, None).await.unwrap();
    assert_eq!((out.sent, out.dead, out.unknown), (1, 2, 0));
    let err = f
        .scalar_str("select last_error from publish_outbox where page_id = 'p-a'")
        .await;
    assert!(err.contains("invalid_bundle"), "{err}");
    assert!(
        f.scalar_str("select last_error from publish_outbox where page_id = 'p-b'")
            .await
            .contains("cannot read")
    );
    assert_eq!(
        f.scalar_str("select status from pages where page_id = 'p-c'")
            .await,
        "published"
    );
    // Dead rows are not retried.
    assert_eq!(
        store::drain(&f.pool, &c, &dir, None).await.unwrap(),
        Default::default()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn staging_outside_an_authorised_step_is_gated() {
    let f = Fixture::migrated().await;
    // No run: authorize() itself refuses, so no Authorized exists to stage with.
    let mut tx = f.pool.begin().await.unwrap();
    let e = gates::authorize(
        &mut tx,
        GRequest {
            run_id: Uuid::new_v4(),
            step_seq: 1,
            command: GCommand::Publish,
            item: None,
        },
    )
    .await
    .err()
    .unwrap();
    assert_eq!(e.code, ErrorCode::Gated);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_refused_key_stops_the_drain_and_leaves_the_row_to_send() {
    let f = Fixture::migrated().await;
    let dir = work("auth");
    let a = bundle::write(&dir, "p-a", 1, &FILES);
    let b = bundle::write(&dir, "p-b", 1, &FILES);
    staged(&f, "p-a", &a).await;
    staged(&f, "p-b", &b).await;
    let api = Arc::new(FakeApi::new());
    api.script([Fault::Status(401, "unauthorized", None)]);
    let (c, _) = client(&api);
    let out = store::drain(&f.pool, &c, &dir, None).await.unwrap();
    assert_eq!((out.sent, out.dead, out.unknown, out.refused), (0, 0, 0, 1));
    assert_eq!(
        api.requests().len(),
        1,
        "the drain stopped on the first row"
    );
    assert_eq!(
        f.scalar_i64(
            "select count(*) from publish_outbox where dead_at is null and sent_at is null"
        )
        .await,
        2,
        "nothing is dead"
    );
    assert!(
        f.scalar_str("select last_error from publish_outbox where page_id = 'p-a'")
            .await
            .contains("unauthorized")
    );
    // With the key fixed, both go.
    assert_eq!(store::drain(&f.pool, &c, &dir, None).await.unwrap().sent, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- unsent rows of a run that ended -----------------------------------------------------------------

/// Edition's publish step in two runs. The first stages p-one and p-two, gets no answer for p-one and
/// fails. The second stages p-one again (the same key moves to it) and drains: p-two, left by the
/// failed run, goes too.
struct Outbox {
    work: PathBuf,
    api: Arc<FakeApi>,
}

impl StepHandler for Outbox {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let fail = |message: String| StepError::Fail {
                class: news_core::job::ErrorClass::Bug,
                message,
            };
            let first: bool = sqlx::query_scalar(
                "select not exists (select 1 from publish_outbox where op = 'put_page')",
            )
            .fetch_one(&cx.db)
            .await
            .unwrap();
            let mut tx = cx.db.begin().await.unwrap();
            sqlx::query(
                r#"update runs set budget = '{"items": ["p-one", "p-two"]}' where run_id = $1"#,
            )
            .bind(cx.run_id)
            .execute(&mut *tx)
            .await
            .unwrap();
            let pages: &[&str] = if first {
                &["p-one", "p-two"]
            } else {
                &["p-one"]
            };
            let mut ids = Vec::new();
            for id in pages {
                let mut auth = gates::authorize(
                    &mut tx,
                    GRequest {
                        run_id: cx.run_id,
                        step_seq: cx.seq,
                        command: GCommand::Publish,
                        item: Some(id),
                    },
                )
                .await
                .unwrap();
                let sha = bundle::load(&self.work, id, 1).unwrap().bundle_sha;
                ids.push(
                    store::stage_put(&mut auth, id, 1, &sha, cx.now)
                        .await
                        .unwrap(),
                );
            }
            tx.commit().await.unwrap();
            if !first {
                let owner: Uuid =
                    sqlx::query_scalar("select run_id from publish_outbox where outbox_id = $1")
                        .bind(ids[0])
                        .fetch_one(&cx.db)
                        .await
                        .unwrap();
                if owner != cx.run_id {
                    return Err(fail("the row staged again did not move to this run".into()));
                }
            }
            let (c, _) = client(&self.api);
            let out = store::drain(&cx.db, &c, &self.work, Some(cx.run_id))
                .await
                .unwrap();
            if first {
                // The send's outcome is unknown and the run ends (a timeout, then a cancel or a failure).
                return Err(fail(format!("no answer: {out:?}")));
            }
            if out.sent != 2 {
                return Err(fail(format!("the later run sent {out:?}")));
            }
            Ok(StepOutcome::Done(json!({"sent": out.sent})))
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_later_run_resends_a_failed_runs_rows_under_the_same_keys() {
    let f = Fixture::migrated().await;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("press-orphan-{}", f.schema));
    let _ = std::fs::remove_dir_all(&dir);
    let one = bundle::write(&dir, "p-one", 1, &FILES);
    let two = bundle::write(&dir, "p-two", 1, &FILES);
    page(&f, "p-one", "draft", "noindex", 2, &[], &one, None).await;
    page(&f, "p-two", "draft", "noindex", 2, &[], &two, None).await;
    let api = Arc::new(FakeApi::new());
    // p-one is applied, but its answer never comes back, every time the client tries.
    api.script((0..5).map(|_| Fault::LoseAnswer));
    let handlers = [
        "preflight",
        "discover",
        "stories",
        "plan",
        "brief",
        "write",
        "render",
        "spotcheck",
        "promote",
    ]
    .into_iter()
    .fold(Handlers::default(), |h, s| {
        h.with(&format!("edition.{s}"), Arc::new(Done))
    })
    .with("edition.review", Arc::new(Skip))
    .with(
        "edition.publish",
        Arc::new(Outbox {
            work: dir.clone(),
            api: api.clone(),
        }),
    );
    let ch = Chief::builder(f.pool.clone(), Arc::new(ManualClock::new(t0())))
        .handlers(handlers)
        .build();
    let status = |id: Uuid| {
        let f = &f;
        async move {
            f.scalar_str(&format!("select status from runs where run_id = '{id}'"))
                .await
        }
    };
    let mut runs = Vec::new();
    for want in ["failed", "succeeded"] {
        let run = ch
            .start(StartReq::board("edition", Map::new(), IfBusy::Offer))
            .await
            .unwrap()
            .run()
            .clone();
        ch.ensure_drivers().await.unwrap();
        for _ in 0..200 {
            if status(run.run_id).await == want {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(status(run.run_id).await, want);
        runs.push(run.run_id);
    }

    // Each page went once, under its own key; the lost answer was replayed, not written twice.
    let key = |id: &str, sha: &[u8; 32]| page_key(id, 1, &gates::hex(sha), "put_page").unwrap();
    assert_eq!(api.applied(), vec![key("p-one", &one), key("p-two", &two)]);
    assert!(
        api.requests()
            .iter()
            .all(|r| [key("p-one", &one), key("p-two", &two)].contains(&r.idempotency_key))
    );
    assert_eq!(
        f.scalar_str("select string_agg(status, ',' order by page_id) from pages")
            .await,
        "published,published"
    );
    assert_eq!(
        f.scalar_i64("select count(*) from publish_outbox where sent_at is null")
            .await,
        0
    );
    // p-one's row moved to the later run; p-two's stays the failed run's, sent by the later drain.
    assert_eq!(
        f.scalar_str(&format!(
            "select string_agg(case run_id when '{}' then 'later' when '{}' then 'failed' end, ',' order by page_id)
               from publish_outbox",
            runs[1], runs[0]
        ))
        .await,
        "later,failed"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- a cancelled run's unsent rows -------------------------------------------------------------------

/// Edition's review as a gate that waits for Board.
struct Gate;
impl StepHandler for Gate {
    fn run<'a>(&'a self, _: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async {
            Ok(StepOutcome::OpenGates(vec![gates::GateOpen {
                gate: "plan".into(),
                subject: json!({"items": ["p-new", "p-unk", "p-rev"]}),
                summary: json!({"text": "Plan"}),
                preview: None,
                whole_subject: false,
            }]))
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_cancel_drops_the_runs_unsent_rows_and_reconciles_only_a_send_that_may_have_landed() {
    let f = Fixture::migrated().await;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("press-cancel-{}", f.schema));
    let _ = std::fs::remove_dir_all(&dir);
    let handlers = [
        "preflight",
        "discover",
        "stories",
        "plan",
        "brief",
        "write",
        "render",
        "spotcheck",
        "publish",
        "promote",
    ]
    .into_iter()
    .fold(Handlers::default(), |h, s| {
        h.with(&format!("edition.{s}"), Arc::new(Done))
    })
    .with("edition.review", Arc::new(Gate));
    let ch = Chief::builder(f.pool.clone(), Arc::new(ManualClock::new(t0())))
        .handlers(handlers)
        .build();
    let run = ch
        .start(StartReq::board("edition", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    let status = || async {
        f.scalar_str(&format!(
            "select status from runs where run_id = '{}'",
            run.run_id
        ))
        .await
    };
    for _ in 0..200 {
        if status().await == "waiting_approval" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(status().await, "waiting_approval");

    // What the run staged: a new page never sent, a new page whose send got no answer, and a revision
    // never sent.
    let unk = bundle::write(&dir, "p-unk", 1, &FILES);
    page(&f, "p-new", "ready", "noindex", 2, &[], &[1u8; 32], None).await;
    page(&f, "p-unk", "ready", "noindex", 2, &[], &unk, None).await;
    page(
        &f,
        "p-rev",
        "published",
        "noindex",
        2,
        &[],
        &[7u8; 32],
        None,
    )
    .await;
    sqlx::query(
        "insert into page_drafts (page_id, version, bundle_sha, state, run_id) values ('p-rev', 2, $1, 'ready', $2)",
    )
    .bind(&[2u8; 32][..])
    .bind(run.run_id)
    .execute(&f.pool)
    .await
    .unwrap();
    for (id, v, sha, attempts, unknown) in [
        ("p-new", 1, [1u8; 32], 0, false),
        ("p-unk", 1, unk, 2, true),
        ("p-rev", 2, [2u8; 32], 0, false),
    ] {
        sqlx::query(
            "insert into publish_outbox (page_id, version, bundle_sha, idempotency_key, op, run_id, attempts, unknown_since)
             values ($1, $2, $3, $4, 'put_page', $5, $6, case when $7 then now() end)",
        )
        .bind(id)
        .bind(v)
        .bind(&sha[..])
        .bind(page_key(id, v, &gates::hex(&sha), "put_page").unwrap())
        .bind(run.run_id)
        .bind(attempts)
        .bind(unknown)
        .execute(&f.pool)
        .await
        .unwrap();
    }

    ch.cancel(&run.short_id).await.unwrap();
    assert_eq!(status().await, "cancelled");
    assert_eq!(
        f.scalar_str(
            "select string_agg(page_id || ':' || coalesce(last_error, '-'), ',' order by page_id)
               from publish_outbox where dead_at is not null"
        )
        .await,
        "p-new:cancelled,p-rev:cancelled"
    );
    assert_eq!(
        f.scalar_str(
            "select string_agg(page_id || ':' || status, ',' order by page_id) from pages"
        )
        .await,
        "p-new:draft,p-rev:published,p-unk:ready"
    );
    assert_eq!(f.scalar_i64("select count(*) from page_drafts").await, 0);

    // The next run's drain reconciles the send that may have landed, and sends nothing else of it.
    let api = Arc::new(FakeApi::new());
    let (c, _) = client(&api);
    let out = store::drain(&f.pool, &c, &dir, Some(Uuid::new_v4()))
        .await
        .unwrap();
    assert_eq!((out.sent, out.dead), (1, 0));
    assert_eq!(
        api.applied(),
        vec![page_key("p-unk", 1, &gates::hex(&unk), "put_page").unwrap()]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Press's sender is killed after the API accepted a write and before the row was marked sent. ----
// `drain` marks a row in one transaction, so "the process died there" is a failure of that transaction. A trigger
// makes it fail the way a crash would: the drain returns at once, nothing after the send runs, and what the
// database kept is what a restarted Press would find.

/// Make every update that `when` matches fail on `table`, like a process killed in that statement.
async fn kill_when(f: &Fixture, table: &str, when: &str) {
    sqlx::query(sqlx::AssertSqlSafe(
        "create or replace function kill_press() returns trigger language plpgsql as $$ begin raise exception 'killed (test)'; end $$"
            .to_owned(),
    ))
    .execute(&f.pool)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "create trigger kill_press before update on {table} for each row when ({when}) execute function kill_press()"
    )))
    .execute(&f.pool)
    .await
    .unwrap();
}

async fn revive(f: &Fixture, table: &str) {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "drop trigger kill_press on {table}"
    )))
    .execute(&f.pool)
    .await
    .unwrap();
}

async fn row_state(f: &Fixture, page: &str) -> String {
    f.scalar_str(&format!(
        "select case when sent_at is not null then 'sent' when dead_at is not null then 'dead'
                     when unknown_since is not null then 'no_answer' else 'to_send' end
           from publish_outbox where page_id = '{page}' order by outbox_id limit 1"
    ))
    .await
}

async fn page_status(f: &Fixture, page: &str) -> String {
    f.scalar_str(&format!(
        "select status from pages where page_id = '{page}'"
    ))
    .await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_kill_after_the_2xx_leaves_the_rows_ready_and_the_resend_in_order_is_a_replay() {
    let f = Fixture::migrated().await;
    let dir = work("kill-2xx");
    let a = bundle::write(&dir, "p-a", 1, &FILES);
    let b = bundle::write(&dir, "p-b", 1, &FILES);
    staged(&f, "p-a", &a).await;
    staged(&f, "p-b", &b).await;
    let (ka, kb) = (
        page_key("p-a", 1, &gates::hex(&a), "put_page").unwrap(),
        page_key("p-b", 1, &gates::hex(&b), "put_page").unwrap(),
    );
    let api = Arc::new(FakeApi::new());
    let (c, _) = client(&api);

    kill_when(&f, "publish_outbox", "new.sent_at is not null").await;
    let died = store::drain(&f.pool, &c, &dir, None).await;
    assert!(died.is_err(), "the kill must surface, not be swallowed");
    // The API accepted p-a; Press never recorded it, and never went on to p-b.
    assert_eq!(api.applied(), std::slice::from_ref(&ka));
    assert_eq!(api.requests().len(), 1);
    assert_eq!(row_state(&f, "p-a").await, "to_send");
    assert_eq!(row_state(&f, "p-b").await, "to_send");
    for p in ["p-a", "p-b"] {
        assert_eq!(
            page_status(&f, p).await,
            "ready",
            "{p}: a page is published only once its row is sent"
        );
    }
    assert_eq!(
        f.scalar_i64("select count(*) from publish_outbox where response is not null")
            .await,
        0
    );

    // A restarted Press drains again: the same key in the same order. The API replays p-a, applies p-b.
    revive(&f, "publish_outbox").await;
    let out = store::drain(&f.pool, &c, &dir, None).await.unwrap();
    assert_eq!((out.sent, out.dead, out.unknown), (2, 0, 0));
    assert_eq!(
        api.applied(),
        [ka.clone(), kb.clone()],
        "each key applied once"
    );
    let reqs = api.requests();
    let sent: Vec<_> = reqs.iter().map(|r| r.idempotency_key.clone()).collect();
    assert_eq!(sent, [ka.clone(), ka, kb], "p-a again, then p-b");
    assert_eq!(reqs[0].body, reqs[1].body, "the same bytes");
    for p in ["p-a", "p-b"] {
        assert_eq!(row_state(&f, p).await, "sent");
        assert_eq!(page_status(&f, p).await, "published");
    }
    assert_eq!(
        f.scalar_str("select response->>'status' from publish_outbox where page_id = 'p-a'")
            .await,
        "published"
    );
    // Nothing is left to send, and a further drain makes no request.
    assert_eq!(
        store::drain(&f.pool, &c, &dir, None).await.unwrap(),
        Default::default()
    );
    assert_eq!(api.requests().len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_kill_between_the_row_update_and_the_page_update_rolls_both_back() {
    let f = Fixture::migrated().await;
    let dir = work("kill-half");
    let sha = bundle::write(&dir, "p-one", 1, &FILES);
    staged(&f, "p-one", &sha).await;
    let key = page_key("p-one", 1, &gates::hex(&sha), "put_page").unwrap();
    let api = Arc::new(FakeApi::new());
    let (c, _) = client(&api);

    // The outbox update goes first inside the transaction; the page update then fails.
    kill_when(&f, "pages", "new.status = 'published'").await;
    assert!(store::drain(&f.pool, &c, &dir, None).await.is_err());
    assert_eq!(
        row_state(&f, "p-one").await,
        "to_send",
        "the row must not be sent while its page is still ready"
    );
    assert_eq!(page_status(&f, "p-one").await, "ready");
    assert_eq!(api.applied(), std::slice::from_ref(&key));

    revive(&f, "pages").await;
    assert_eq!(store::drain(&f.pool, &c, &dir, None).await.unwrap().sent, 1);
    assert_eq!(api.applied(), [key], "the API still wrote it once");
    assert_eq!(api.requests().len(), 2);
    assert_eq!(row_state(&f, "p-one").await, "sent");
    assert_eq!(page_status(&f, "p-one").await, "published");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_kill_while_a_revision_is_being_sent_keeps_the_live_version_until_the_resend() {
    let f = Fixture::migrated().await;
    let dir = work("kill-v2");
    let v1 = bundle::write(&dir, "p-rev", 1, &FILES);
    let v2 = bundle::write(
        &dir,
        "p-rev",
        2,
        &[("index.html", "<!doctype html>v2"), ("data.json", "{}")],
    );
    assert_ne!(v1, v2);
    page(&f, "p-rev", "published", "noindex", 2, &[], &v1, None).await;
    sqlx::query("insert into page_drafts (page_id, version, bundle_sha, state) values ('p-rev', 2, $1, 'ready')")
        .bind(&v2[..])
        .execute(&f.pool)
        .await
        .unwrap();
    let key = page_key("p-rev", 2, &gates::hex(&v2), "put_page").unwrap();
    sqlx::query(
        "insert into publish_outbox (page_id, version, bundle_sha, idempotency_key, op) values ('p-rev', 2, $1, $2, 'put_page')",
    )
    .bind(&v2[..])
    .bind(&key)
    .execute(&f.pool)
    .await
    .unwrap();
    let api = Arc::new(FakeApi::new());
    let (c, _) = client(&api);

    kill_when(&f, "pages", "new.version = 2").await;
    assert!(store::drain(&f.pool, &c, &dir, None).await.is_err());
    // v1 is still what the pages table says is live, and v2 is still a draft waiting for its row.
    assert_eq!(
        f.scalar_i64("select version::bigint from pages where page_id = 'p-rev'")
            .await,
        1
    );
    assert_eq!(page_status(&f, "p-rev").await, "published");
    assert_eq!(f.scalar_i64("select count(*) from page_drafts").await, 1);
    assert_eq!(row_state(&f, "p-rev").await, "to_send");
    assert_eq!(api.applied(), std::slice::from_ref(&key));

    revive(&f, "pages").await;
    assert_eq!(store::drain(&f.pool, &c, &dir, None).await.unwrap().sent, 1);
    assert_eq!(api.applied(), [key], "v2 written once");
    assert_eq!(
        f.scalar_i64("select version::bigint from pages where page_id = 'p-rev'")
            .await,
        2
    );
    assert_eq!(
        f.scalar_str("select encode(bundle_sha, 'hex') from pages where page_id = 'p-rev'")
            .await,
        gates::hex(&v2)
    );
    assert_eq!(f.scalar_i64("select count(*) from page_drafts").await, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_kill_after_a_withdrawal_or_an_index_promotion_was_accepted_resends_it_once() {
    for (op, payload, after) in [
        (
            "withdraw",
            Some(json!({"reason": "wrong figure"})),
            "withdrawn/noindex",
        ),
        ("index_promote", None, "published/index"),
    ] {
        let f = Fixture::migrated().await;
        let dir = work(&format!("kill-{op}"));
        let sha = [7u8; 32];
        page(&f, "p-live", "published", "noindex", 2, &[], &sha, None).await;
        let key = page_key("p-live", 1, &gates::hex(&sha), op).unwrap();
        sqlx::query(
            "insert into publish_outbox (page_id, version, bundle_sha, idempotency_key, op, payload) values ('p-live', 1, $1, $2, $3, $4)",
        )
        .bind(&sha[..])
        .bind(&key)
        .bind(op)
        .bind(payload)
        .execute(&f.pool)
        .await
        .unwrap();
        let api = Arc::new(FakeApi::new());
        let (c, _) = client(&api);
        let both = "select status || '/' || index_status from pages where page_id = 'p-live'";

        kill_when(&f, "publish_outbox", "new.sent_at is not null").await;
        assert!(store::drain(&f.pool, &c, &dir, None).await.is_err(), "{op}");
        assert_eq!(api.applied(), std::slice::from_ref(&key), "{op}");
        assert_eq!(
            f.scalar_str(both).await,
            "published/noindex",
            "{op}: the page waits for its row"
        );

        revive(&f, "publish_outbox").await;
        assert_eq!(
            store::drain(&f.pool, &c, &dir, None).await.unwrap().sent,
            1,
            "{op}"
        );
        assert_eq!(api.applied(), [key], "{op}: written once");
        let reqs = api.requests();
        assert_eq!(reqs.len(), 2, "{op}");
        assert_eq!(reqs[0].body, reqs[1].body, "{op}");
        assert_eq!(f.scalar_str(both).await, after, "{op}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn answers_lost_on_every_attempt_leave_the_row_unknown_and_the_next_drain_is_a_replay() {
    let f = Fixture::migrated().await;
    let dir = work("kill-lost");
    let sha = bundle::write(&dir, "p-one", 1, &FILES);
    staged(&f, "p-one", &sha).await;
    let key = page_key("p-one", 1, &gates::hex(&sha), "put_page").unwrap();
    let api = Arc::new(FakeApi::new());
    // Unlike `Unreachable`, the API applied the first send; every answer was lost on the way back.
    api.script((0..5).map(|_| Fault::LoseAnswer));
    let (c, _) = client(&api);

    let out = store::drain(&f.pool, &c, &dir, None).await.unwrap();
    assert_eq!((out.sent, out.unknown, out.dead), (0, 1, 0));
    assert_eq!(
        api.applied(),
        std::slice::from_ref(&key),
        "applied by the first send, not five times"
    );
    assert_eq!(row_state(&f, "p-one").await, "no_answer");
    assert_eq!(page_status(&f, "p-one").await, "ready");

    assert_eq!(store::drain(&f.pool, &c, &dir, None).await.unwrap().sent, 1);
    assert_eq!(api.applied(), [key]);
    assert_eq!(row_state(&f, "p-one").await, "sent");
    assert_eq!(
        f.scalar_i64("select count(*) from publish_outbox where unknown_since is not null")
            .await,
        0,
        "marking it sent clears the no-answer mark"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- stage_put_approved: only the page that the approved report gate names --------------------------

const REPORT: &str = "r_0123456789abcdef0123456789abcdef";

/// Errata's review: the report's gate names a-page, as its summary (which the approval's hash binds).
struct ReportGate;
impl StepHandler for ReportGate {
    fn run<'a>(&'a self, _: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async {
            Ok(StepOutcome::OpenGates(vec![gates::GateOpen {
                gate: format!("report:{REPORT}"),
                whole_subject: true,
                subject: json!({"report_id": REPORT, "page_id": "a-page"}),
                summary: json!({"text": "A report on a-page", "page_id": "a-page"}),
                preview: None,
            }]))
        })
    }
}

/// Errata's publish under the approval of the report: every other shape is `gated`, a-page stages.
struct StageApproved(Arc<std::sync::Mutex<Vec<String>>>, [u8; 32]);
impl StepHandler for StageApproved {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let req = || GRequest {
                run_id: cx.run_id,
                step_seq: cx.seq,
                command: GCommand::Publish,
                item: Some(REPORT),
            };
            let mut out = Vec::new();
            let mut tx = cx.db.begin().await.unwrap();
            let mut auth = gates::authorize(&mut tx, req()).await.unwrap();
            let approved = auth.approved.unwrap();
            let mut try_stage = async |auth: &mut gates::Authorized<'_>, page: &str, why: &str| {
                let r = store::stage_put_approved(auth, page, 1, &self.1, cx.now).await;
                out.push(format!("{why}: {:?}", r.map(|_| ()).map_err(|e| e.code)));
            };
            try_stage(&mut auth, "b-page", "another page").await;
            auth.approved = None;
            try_stage(&mut auth, "a-page", "no approval").await;
            // Approvals of gates that are not this report's, each naming a-page.
            for gate in ["plan".to_owned(), format!("review:{REPORT}")] {
                sqlx::query(
                    r#"insert into gates (run_id, gate, round, step_seq, subject_sha, summary, opened_at)
                       values ($1, $2, 1, $3, $4, '{"page_id": "a-page"}', now())"#,
                )
                .bind(cx.run_id)
                .bind(&gate)
                .bind(cx.seq)
                .bind(&[9u8; 32][..])
                .execute(auth.conn())
                .await
                .unwrap();
                auth.approved = Some(gates::Approved {
                    round: 1,
                    gate_sha: [9; 32],
                    subject_sha: approved.subject_sha,
                });
                try_stage(&mut auth, "a-page", &gate).await;
            }
            drop(tx);
            // The page the approved report's gate names stages.
            let mut tx = cx.db.begin().await.unwrap();
            let mut auth = gates::authorize(&mut tx, req()).await.unwrap();
            try_stage(&mut auth, "a-page", "the named page").await;
            tx.commit().await.unwrap();
            *self.0.lock().unwrap() = out;
            Ok(StepOutcome::Done(json!({})))
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_report_approval_stages_only_the_page_its_gate_names() {
    let f = Fixture::migrated().await;
    let dir = work("report-approval");
    let sha = bundle::write(&dir, "a-page", 1, &FILES);
    page(&f, "a-page", "draft", "noindex", 2, &[], &sha, None).await;
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let handlers = ["pull", "triage", "verify", "fix"]
        .into_iter()
        .fold(Handlers::default(), |h, s| {
            h.with(&format!("errata.{s}"), Arc::new(Done))
        })
        .with("errata.review", Arc::new(ReportGate))
        .with("errata.publish", Arc::new(StageApproved(seen.clone(), sha)));
    let ch = Chief::builder(f.pool.clone(), Arc::new(ManualClock::new(t0())))
        .handlers(handlers)
        .build();
    let run = ch
        .start(StartReq::board("errata", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    super::presets::wait_status(&f, run.run_id, "waiting_approval").await;
    let gate = super::presets::open_gate(&f, run.run_id).await;
    super::presets::answer(&ch, &run.short_id, &gate, gates::Decision::Approved, None).await;
    super::presets::wait_status(&f, run.run_id, "succeeded").await;
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        [
            "another page: Err(Gated)".to_owned(),
            "no approval: Err(Gated)".to_owned(),
            "plan: Err(Gated)".to_owned(),
            format!("review:{REPORT}: Err(Gated)"),
            "the named page: Ok(())".to_owned(),
        ]
    );
    assert_eq!(
        f.scalar_str("select string_agg(page_id, ',') from publish_outbox")
            .await,
        "a-page"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
