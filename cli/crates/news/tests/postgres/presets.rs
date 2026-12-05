//! The preset step bodies (#20) on a fixture database, with a fake `claude` and a fake write API:
//! Edition's `review_plan` stop (a scheduled Edition runs with no gate, and stops at `plan` when the
//! schedule asks), Frontpage end to end (a failed check and a fix round, Request changes with a note,
//! Approve, Reject, all answered as Board answers them: through `Chief::answer`), and Followup's find,
//! classify, bulk stop and A1 update jobs.

use super::fixture::Fixture;
use chrono::{DateTime, Utc};
use news::steps::{Ctx, HomePublisher};
use news_chief::driver::{Handlers, StepCx, StepError, StepHandler, StepOutcome};
use news_chief::gates::{self, Answer, Decision, GRequest};
use news_chief::presets::GCommand;
use news_chief::{BoxFut, Chief, IfBusy, Origin, StartReq};
use news_core::clock::ManualClock;
use news_core::job::{Handler, JobFuture, JobInput};
use news_dispatch::worker::{self, ActiveJobs, Resolver, WorkOptions};
use news_home::api::{ApiError, CurationReply, Retry, WriteApi};
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use uuid::Uuid;

fn t0() -> DateTime<Utc> {
    super::home::now()
}

pub(super) fn chief(f: &Fixture, handlers: Handlers) -> Chief {
    Chief::builder(f.pool.clone(), Arc::new(ManualClock::new(t0())))
        .handlers(handlers)
        .build()
}

async fn status(f: &Fixture, id: Uuid) -> String {
    f.scalar_str(&format!("select status from runs where run_id = '{id}'"))
        .await
}

// Polls every 50 ms for up to 60 s: fast machines return at once, slow shared CI runners still get there.
pub(super) async fn wait_status(f: &Fixture, id: Uuid, want: &str) {
    for _ in 0..1200 {
        let st = status(f, id).await;
        if st == want {
            return;
        }
        assert!(
            !matches!(st.as_str(), "failed" | "cancelled") || st == want,
            "run {id} is {st}, not {want}: {}",
            f.scalar_str(&format!(
                "select coalesce(string_agg(step || ': ' || coalesce(error::text, ''), '; '), '') from run_steps where run_id = '{id}' and status = 'failed'"
            ))
            .await
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "run {id} never became {want}; it is {}",
        status(f, id).await
    );
}

/// The one open gate of a run: (name, round, subject hash).
pub(super) async fn open_gate(f: &Fixture, id: Uuid) -> (String, i16, String) {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select gate, round, encode(subject_sha, 'hex') from gates where run_id = '{id}' and answered_at is null"
    )))
    .fetch_one(&f.pool)
    .await
    .unwrap()
}

pub(super) async fn answer(
    ch: &Chief,
    short: &str,
    g: &(String, i16, String),
    d: Decision,
    note: Option<&str>,
) {
    ch.answer(Answer {
        run: short,
        gate: &g.0,
        round: g.1,
        subject_sha: &g.2,
        decision: d,
        note,
    })
    .await
    .unwrap();
    ch.ensure_drivers().await.unwrap();
}

struct Done;
impl StepHandler for Done {
    fn run<'a>(&'a self, _: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async { Ok(StepOutcome::Done(json!({}))) })
    }
}

/// Edition's publish step as far as the G-tier rule goes: a step-wide request is authorised by the
/// start when the plan stop was skipped, and refused under the plan approval, which lists its items.
struct Authorised;
impl StepHandler for Authorised {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let gated: bool =
                sqlx::query_scalar("select exists (select 1 from gates where run_id = $1)")
                    .bind(cx.run_id)
                    .fetch_one(&cx.db)
                    .await
                    .unwrap();
            let mut conn = cx.db.acquire().await.unwrap();
            let r = gates::authorize(
                &mut conn,
                GRequest {
                    run_id: cx.run_id,
                    step_seq: cx.seq,
                    command: GCommand::Publish,
                    item: None,
                },
            )
            .await
            .map(|_| ());
            match (gated, r) {
                (false, Ok(())) => {}
                (true, Err(e)) if e.code == news_core::ErrorCode::Gated => {}
                (_, r) => {
                    return Err(StepError::Fail {
                        class: news_core::job::ErrorClass::Bug,
                        message: format!("gate {gated}: {:?}", r.err().map(|e| e.message)),
                    });
                }
            }
            Ok(StepOutcome::Done(json!({"wrap": {"published": 1}})))
        })
    }
}

fn scheduled_edition(key: &str, review_plan: bool) -> StartReq<'_> {
    let mut args = Map::new();
    args.insert("review_plan".into(), json!(review_plan));
    StartReq {
        preset: "edition",
        args,
        origin: Origin::Schedule,
        schedule: Some((key, t0())),
        if_busy: IfBusy::Queue,
        missed_before: 0,
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn a_scheduled_edition_runs_without_a_gate_and_stops_at_plan_with_review_plan_on() {
    let f = Fixture::migrated().await;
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
    .fold(
        news::steps::register_unset(Handlers::default(), "no root".into()),
        |h, s| h.with(&format!("edition.{s}"), Arc::new(Done)),
    )
    .with("edition.publish", Arc::new(Authorised));
    let ch = chief(&f, handlers);

    // review_plan off: no gate; the schedule's start authorises the publish.
    let run = ch
        .start(scheduled_edition("edition-am", false))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "succeeded").await;
    assert_eq!(
        f.scalar_str(&format!(
            "select status from run_steps where run_id = '{}' and step = 'review'",
            run.run_id
        ))
        .await,
        "skipped"
    );
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from gates where run_id = '{}'",
            run.run_id
        ))
        .await,
        0
    );

    // review_plan on: the run stops at `plan` and publishes nothing until Board approves.
    let run = ch
        .start(scheduled_edition("edition-pm", true))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g = open_gate(&f, run.run_id).await;
    assert_eq!(g.0, "plan");
    assert_eq!(
        f.scalar_str(&format!(
            "select status from run_steps where run_id = '{}' and step = 'publish'",
            run.run_id
        ))
        .await,
        "pending"
    );
    answer(&ch, &run.short_id, &g, Decision::Approved, None).await;
    wait_status(&f, run.run_id, "succeeded").await;
}

// ---- Frontpage ------------------------------------------------------------------------------------

/// The repository root of these tests' fake `claude` (one Frontpage test uses it).
static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The curator as a fake `claude` that Ghost would run: its answer depends only on its input file. With
/// no errors in the input it answers a draft with a page that does not exist; with errors, the good
/// draft; and with a note from Karthik, the good draft with the side stories swapped.
fn fake_curator(input: JobInput) -> JobFuture {
    Box::pin(async move {
        let root = ROOT.lock().unwrap().clone().unwrap();
        let rel = input.args["input"].as_str().unwrap().to_owned();
        let from: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join(&rel)).unwrap()).unwrap();
        assert_eq!(input.args["step"], "A8");
        // The skill is the call's prefix, not part of its input.
        let prefix = input.args["prefix"].as_str().unwrap();
        assert!(
            prefix.starts_with("work/prefix/news-home-curation.") && root.join(prefix).is_file()
        );
        assert!(from["skill"].is_null());
        assert!(from["candidates"].as_array().is_some_and(|c| !c.is_empty()));
        let mut draft = super::home::draft();
        let round = &from["round"];
        if round["kind"] == "changes" {
            // The curator sees the draft Karthik reviewed, so "keep the rest" can be followed.
            assert_eq!(round["previous_draft"]["slots"], draft["slots"]);
        }
        if round["kind"] == "fix" {
            let e = &round["errors"][0];
            assert!(e["rule"].is_string() && e["detail"].is_string() && e["code"].is_null());
        }
        if round["kind"] != "fix" {
            draft["slots"]["side"][0] = json!({"page_id": "home-nope"});
        } else if !round["note"].is_null() {
            let side = draft["slots"]["side"].as_array_mut().unwrap();
            side.reverse();
        }
        let out = root.join(format!("work/home/out-{}.json", input.job_id));
        std::fs::write(&out, draft.to_string()).unwrap();
        Ok(
            json!({"step": "A8", "valid": true, "stored": false, "output": out.to_string_lossy(),
                         "model": "claude-ghost-ran"}),
        )
    })
}

fn resolve_fake_curator() -> Resolver {
    |kind| (kind == "ai.write").then_some(fake_curator as Handler)
}

/// A write API that makes every curation live as the next version.
struct Api(Mutex<i32>);
impl WriteApi for Api {
    async fn put_curation(&self, _: &str, _: &str, _: Vec<u8>) -> Result<CurationReply, ApiError> {
        let mut v = self.0.lock().unwrap();
        *v += 1;
        Ok(CurationReply {
            version: *v,
            live_version: *v,
            purged: vec![],
        })
    }
    async fn post_rollback(&self, _: &str, _: &str, _: Vec<u8>) -> Result<CurationReply, ApiError> {
        unreachable!("no rollback here")
    }
}

#[derive(Default)]
struct FakeHome {
    api: Option<Api>,
    sent: Mutex<Vec<i64>>,
}

impl HomePublisher for FakeHome {
    fn publish<'a>(
        &'a self,
        db: &'a news_store::PgPool,
        draft_id: i64,
        now: DateTime<Utc>,
    ) -> BoxFut<'a, news_core::NewsResult<Value>> {
        Box::pin(async move {
            self.sent.lock().unwrap().push(draft_id);
            let api = self.api.as_ref().unwrap();
            news_home::api::publish(
                db,
                draft_id,
                now,
                api,
                || Ok("test-key".into()),
                Retry {
                    attempts: 1,
                    pause: Duration::ZERO,
                },
            )
            .await
        })
    }
}

/// A loopback preview server: it keeps the draft it was sent and shows its hash on every page.
fn preview_server() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut held = String::new();
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            let (end, len) = loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break (0, 0);
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
                    let len = head
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse().ok())
                        })
                        .unwrap_or(0usize);
                    if buf.len() >= end + 4 + len {
                        break (end, len);
                    }
                }
            };
            if end == 0 {
                continue;
            }
            let put = buf.starts_with(b"PUT ");
            let reply = if put {
                held = news_home::preview::sha256_hex(&buf[end + 4..end + 4 + len]);
                "HTTP/1.1 204 No Content\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    .to_owned()
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nx-news-preview: {held}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                )
            };
            let _ = s.write_all(reply.as_bytes());
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn frontpage_runs_end_to_end_with_a_fix_round_changes_approval_and_rejection() {
    let f = Fixture::migrated().await;
    super::home::seed(&f).await;
    let root = std::env::temp_dir().join(format!("news-presets-{}", f.schema));
    std::fs::create_dir_all(root.join("work/home")).unwrap();
    *ROOT.lock().unwrap() = Some(root.clone());
    let home = Arc::new(FakeHome {
        api: Some(Api(Mutex::new(0))),
        ..FakeHome::default()
    });
    let ctx = Ctx {
        root: root.clone(),
        preview_base: preview_server(),
        home: home.clone(),
        ..super::pages::ctx(&root, super::pages::tools(), super::pages::api())
    };
    let ch = chief(&f, news::steps::register(Handlers::default(), ctx));
    // The `ai` pool, run by a worker whose handler is the fake curator.
    let (stop, rx) = tokio::sync::oneshot::channel::<()>();
    let mut opts = WorkOptions::new(vec!["ai".into()], "presets-w");
    opts.poll = Duration::from_millis(100);
    opts.maintenance = false;
    opts.active = ActiveJobs::default();
    let pool = f.pool.clone();
    let work = tokio::spawn(worker::run(
        pool,
        opts,
        resolve_fake_curator(),
        async move {
            let _ = rx.await;
        },
    ));

    // Run 1: the first draft fails the check, the fix round fixes it; Request changes with a note
    // brings a new draft and a new hash; Approve publishes it.
    let run = ch
        .start(StartReq::board("frontpage", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g1 = open_gate(&f, run.run_id).await;
    assert_eq!((g1.0.as_str(), g1.1), ("publish", 1));
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
            run.run_id
        ))
        .await,
        2,
        "one call, then one fix round"
    );
    // Both drafts are kept; only the fixed one passed.
    assert_eq!(
        f.scalar_str("select string_agg(status, ',' order by draft_id) from home_curations")
            .await,
        "draft,checked"
    );
    answer(
        &ch,
        &run.short_id,
        &g1,
        Decision::Changes,
        Some("swap the side stories"),
    )
    .await;
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g2 = open_gate(&f, run.run_id).await;
    assert_eq!(g2.1, 2);
    assert_ne!(g1.2, g2.2, "a new draft is a new hash");
    // The note went into the curator's next input.
    let notes = f
        .scalar_i64(&format!(
            "select count(*) from jobs where run_id = '{}' and unique_key like 'curator:1:%'",
            run.run_id
        ))
        .await;
    assert!(notes >= 1);
    assert!(
        home.sent.lock().unwrap().is_empty(),
        "nothing is sent before the approval"
    );
    answer(&ch, &run.short_id, &g2, Decision::Approved, None).await;
    wait_status(&f, run.run_id, "succeeded").await;
    assert_eq!(home.sent.lock().unwrap().len(), 1);
    assert_eq!(
        f.scalar_str(
            "select status || ':' || version::text from home_curations where status = 'published'"
        )
        .await,
        "published:1"
    );
    // The provenance is the model Ghost called, not the one the curator named in its draft.
    assert_eq!(
        f.scalar_str("select curator_model from home_curations where status = 'published'")
            .await,
        "claude-ghost-ran"
    );

    // Run 2: rejected in Board. Nothing is published and the live curation stays.
    let run = ch
        .start(StartReq::board("frontpage", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g = open_gate(&f, run.run_id).await;
    answer(&ch, &run.short_id, &g, Decision::Rejected, None).await;
    wait_status(&f, run.run_id, "succeeded").await;
    assert_eq!(
        home.sent.lock().unwrap().len(),
        1,
        "a rejected curation is never sent"
    );
    assert_eq!(
        f.scalar_str(&format!(
            "select status from run_steps where run_id = '{}' and step = 'publish'",
            run.run_id
        ))
        .await,
        "skipped"
    );
    assert_eq!(
        f.scalar_i64("select count(*) from home_curations where status = 'published'")
            .await,
        1
    );

    let _ = stop.send(());
    let _ = work.await;
    let _ = std::fs::remove_dir_all(&root);
}

// ---- Followup -------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn followup_finds_classifies_and_queues_the_a1_update_for_the_direction_flip() {
    let f = Fixture::migrated().await;
    super::rewrite::seed(&f).await;
    // The flip page needs a story for its update job.
    let story: i64 = sqlx::query_scalar(
        "insert into stories (event_key, first_seen, last_seen) values ('e-flip', now(), now()) returning story_id",
    )
    .fetch_one(&f.pool)
    .await
    .unwrap();
    sqlx::query("update pages set story_id = $1 where page_id = 'p-flip'")
        .bind(story)
        .execute(&f.pool)
        .await
        .unwrap();
    // The update's input is composed from the story's brief and stored Copy, under the root.
    let root = super::pages::root_for(&f);
    super::pages::published_story(&root, &story.to_string());
    // `rerender` and `publish` are stood in for here so the run stops at `update`.
    let ctx = super::pages::ctx(&root, super::pages::tools(), super::pages::api());
    let handlers = news::steps::register(Handlers::default(), ctx)
        .with("followup.rerender", Arc::new(Done))
        .with("followup.publish", Arc::new(Done));
    let ch = chief(&f, handlers);
    let run = ch
        .start(StartReq::board("followup", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    // The flip waits for its A1 update job (no worker runs the `ai` pool here). Chief marks the run
    // `waiting_ai` on entering `update`, before its handler queues the job, so wait for the job too.
    wait_status(&f, run.run_id, "waiting_ai").await;
    let jobs = format!(
        "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
        run.run_id
    );
    for _ in 0..400 {
        if f.scalar_i64(&jobs).await > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let find: Value = sqlx::query_scalar::<_, Value>(sqlx::AssertSqlSafe(format!(
        "select output from run_steps where run_id = '{}' and step = 'classify'",
        run.run_id
    )))
    .fetch_one(&f.pool)
    .await
    .unwrap();
    let kinds: Vec<(String, String)> = find["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["page_id"].as_str().unwrap().into(),
                p["kind"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("p-chain".to_owned(), "value_only".to_owned()),
            ("p-fact".into(), "restatement".into()),
            ("p-flip".into(), "direction_flip".into()),
            ("p-value".into(), "value_only".into()),
        ]
    );
    // The derived point the value-only page re-keys to was stored (once, by the Ledger's arithmetic).
    assert_eq!(
        f.scalar_i64("select count(*) from derived_points where value = 0.2")
            .await,
        1
    );
    // One A1 update job, for the flip, keyed by page, next version and diff.
    assert_eq!(
        f.scalar_str(&format!(
            "select string_agg(unique_key, ',') from jobs where run_id = '{}' and kind = 'ai.write'",
            run.run_id
        ))
        .await
        .split(':')
        .take(3)
        .collect::<Vec<_>>(),
        ["update", "p-flip", "2"]
    );
    // It carries what Ghost needs: the composed input (a file under work/), the schema and A1's prefix.
    let args: Value = sqlx::query_scalar::<_, Value>(sqlx::AssertSqlSafe(format!(
        "select args from jobs where run_id = '{}' and kind = 'ai.write'",
        run.run_id
    )))
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert_eq!(args["schema"], news::steps::pipeline::PAGE_SCHEMA, "{args}");
    assert!(
        args["prefix"]
            .as_str()
            .is_some_and(|p| p.starts_with("work/prefix/macro-release.")),
        "{args}"
    );
    let input = news_proof::work::read_json(&root.join(args["input"].as_str().unwrap())).unwrap();
    assert_eq!(input["mode"], "update");
    assert_eq!(input["previous_copy"]["headline"], "Written");
    // Four pages: within the bulk limit, so no gate.
    assert_eq!(
        f.scalar_str(&format!(
            "select status from run_steps where run_id = '{}' and step = 'bulk_review'",
            run.run_id
        ))
        .await,
        "skipped"
    );

    // Chief cancels the `ai` jobs at the token cap: the update is dead, not waited on or queued again.
    let mut conn = f.pool.acquire().await.unwrap();
    news_dispatch::queue::cancel_run_jobs(&mut conn, run.run_id, None, Some("ai"))
        .await
        .unwrap();
    drop(conn);
    wait_status(&f, run.run_id, "succeeded").await;
    let update: Value = sqlx::query_scalar::<_, Value>(sqlx::AssertSqlSafe(format!(
        "select output from run_steps where run_id = '{}' and step = 'update'",
        run.run_id
    )))
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert_eq!(update["dead"], 1, "a cancelled update counts as dead");
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
            run.run_id
        ))
        .await,
        1,
        "the cancelled update is not queued again"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn followup_counts_a_flip_with_no_stored_copy_as_dead_and_still_reaches_publish() {
    let f = Fixture::migrated().await;
    super::rewrite::seed(&f).await;
    let story: i64 = sqlx::query_scalar(
        "insert into stories (event_key, first_seen, last_seen) values ('e-flip', now(), now()) returning story_id",
    )
    .fetch_one(&f.pool)
    .await
    .unwrap();
    sqlx::query("update pages set story_id = $1 where page_id = 'p-flip'")
        .bind(story)
        .execute(&f.pool)
        .await
        .unwrap();
    // A root, but no brief or copy.json for the flip's story: its update input cannot be composed.
    let root = super::pages::root_for(&f);
    let ctx = super::pages::ctx(&root, super::pages::tools(), super::pages::api());
    let handlers = news::steps::register(Handlers::default(), ctx)
        .with("followup.rerender", Arc::new(Done))
        .with("followup.publish", Arc::new(Done));
    let ch = chief(&f, handlers);
    let run = ch
        .start(StartReq::board("followup", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "succeeded").await;
    let update: Value = sqlx::query_scalar::<_, Value>(sqlx::AssertSqlSafe(format!(
        "select output from run_steps where run_id = '{}' and step = 'update'",
        run.run_id
    )))
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert_eq!(update["dead"], 1, "{update}");
    assert_eq!(update["failed"][0]["page_id"], "p-flip", "{update}");
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
            run.run_id
        ))
        .await,
        0
    );
    assert_eq!(
        f.scalar_str(&format!(
            "select status from run_steps where run_id = '{}' and step = 'publish'",
            run.run_id
        ))
        .await,
        "done",
        "the dead flip does not stop the run before publish"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Opens the `bulk` gate whatever the page count, so a test needs no 101 pages.
struct BulkGate;
impl StepHandler for BulkGate {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let c = cx.outputs.get("classify").cloned().unwrap_or_default();
            Ok(StepOutcome::OpenGates(vec![
                news::steps::followup::bulk_gate(&c["pages"], &c["counts"]),
            ]))
        })
    }
}

/// The real `bulk_review` step at the boundary: 100 changed pages are within the limit (no gate), 101
/// stop at `bulk` with every page listed, and the approval lets the rest of the run go on.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn followup_opens_the_bulk_gate_only_above_one_hundred_pages() {
    use news_rewrite::plan::BULK;
    assert_eq!(BULK, 100);
    let f = Fixture::migrated().await;
    // Four changed pages (a value-only change, a flip, a restatement, a chain), then value-only
    // pages on the revised point up to the limit.
    super::rewrite::seed(&f).await;
    for i in 0..(BULK - 4) {
        super::rewrite::page(&f.pool, &format!("p-bulk-{i:03}"), "published", &["dp_old"]).await;
    }
    let handlers = news::steps::register_unset(Handlers::default(), "no root".into())
        .with("followup.rerender", Arc::new(Done))
        .with("followup.update", Arc::new(Done))
        .with("followup.publish", Arc::new(Done));
    let ch = chief(&f, handlers);
    let start = || async {
        let run = ch
            .start(StartReq::board("followup", Map::new(), IfBusy::Offer))
            .await
            .unwrap()
            .run()
            .clone();
        ch.ensure_drivers().await.unwrap();
        run
    };
    let step_status = |run: Uuid, step: &'static str| {
        let f = &f;
        async move {
            f.scalar_str(&format!(
                "select status from run_steps where run_id = '{run}' and step = '{step}'"
            ))
            .await
        }
    };

    let at_limit = start().await;
    wait_status(&f, at_limit.run_id, "succeeded").await;
    assert_eq!(step_status(at_limit.run_id, "bulk_review").await, "skipped");
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from gates where run_id = '{}'",
            at_limit.run_id
        ))
        .await,
        0,
        "{BULK} pages need no approval"
    );

    // One page more: the gate opens and lists all 101.
    super::rewrite::page(&f.pool, "p-bulk-extra", "published", &["dp_old"]).await;
    let over = start().await;
    wait_status(&f, over.run_id, "waiting_approval").await;
    let g = open_gate(&f, over.run_id).await;
    assert_eq!(g.0, "bulk");
    let summary: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "select summary from gates where run_id = '{}'",
        over.run_id
    )))
    .fetch_one(&f.pool)
    .await
    .unwrap();
    let items = summary["subject_items"].as_array().unwrap();
    assert_eq!(items.len(), BULK + 1, "{summary}");
    assert!(items.contains(&json!("p-bulk-extra")) && items.contains(&json!("p-flip")));
    assert_eq!(step_status(over.run_id, "rerender").await, "pending");
    answer(&ch, &over.short_id, &g, Decision::Approved, None).await;
    wait_status(&f, over.run_id, "succeeded").await;
    for step in ["rerender", "update", "publish"] {
        assert_eq!(step_status(over.run_id, step).await, "done", "{step}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn followup_rejected_at_the_bulk_gate_queues_no_a1_update() {
    let f = Fixture::migrated().await;
    super::rewrite::seed(&f).await;
    let story: i64 = sqlx::query_scalar(
        "insert into stories (event_key, first_seen, last_seen) values ('e-flip', now(), now()) returning story_id",
    )
    .fetch_one(&f.pool)
    .await
    .unwrap();
    sqlx::query("update pages set story_id = $1 where page_id = 'p-flip'")
        .bind(story)
        .execute(&f.pool)
        .await
        .unwrap();
    let handlers = news::steps::register_unset(Handlers::default(), "no root".into())
        .with("followup.bulk_review", Arc::new(BulkGate))
        .with("followup.rerender", Arc::new(Done))
        .with("followup.publish", Arc::new(Done));
    let ch = chief(&f, handlers);
    let run = ch
        .start(StartReq::board("followup", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g = open_gate(&f, run.run_id).await;
    assert_eq!(g.0, "bulk");
    answer(&ch, &run.short_id, &g, Decision::Rejected, None).await;
    wait_status(&f, run.run_id, "succeeded").await;
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
            run.run_id
        ))
        .await,
        0,
        "a rejected bulk change queues no A1 update"
    );
    assert_eq!(
        f.scalar_str(&format!(
            "select status from run_steps where run_id = '{}' and step = 'update'",
            run.run_id
        ))
        .await,
        "skipped"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn frontpage_fails_when_the_curator_call_is_cancelled_at_the_cap() {
    let f = Fixture::migrated().await;
    super::home::seed(&f).await;
    let root = std::env::temp_dir().join(format!("news-presets-{}", f.schema));
    std::fs::create_dir_all(root.join("work/home")).unwrap();
    let ctx = Ctx {
        root: root.clone(),
        preview_base: "http://127.0.0.1:9".into(),
        home: Arc::new(FakeHome::default()),
        ..super::pages::ctx(&root, super::pages::tools(), super::pages::api())
    };
    let ch = chief(&f, news::steps::register(Handlers::default(), ctx));
    // No worker runs the `ai` pool: the curator call stays queued until Chief cancels it.
    let run = ch
        .start(StartReq::board("frontpage", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "waiting_ai").await;
    // Chief marks the run waiting_ai before the step queues its job; cancel only once the job exists.
    for _ in 0..400 {
        let n = f
            .scalar_i64(&format!(
                "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
                run.run_id
            ))
            .await;
        if n > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let mut conn = f.pool.acquire().await.unwrap();
    news_dispatch::queue::cancel_run_jobs(&mut conn, run.run_id, None, Some("ai"))
        .await
        .unwrap();
    drop(conn);
    wait_status(&f, run.run_id, "failed").await;
    assert_eq!(
        f.scalar_str(&format!(
            "select status from run_steps where run_id = '{}' and step = 'draft'",
            run.run_id
        ))
        .await,
        "failed"
    );
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
            run.run_id
        ))
        .await,
        1,
        "the cancelled call is not queued again"
    );
    assert_eq!(
        f.scalar_i64("select count(*) from home_curations").await,
        0,
        "no draft was saved"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn followup_rejected_at_the_bulk_gate_skips_rerender_update_and_publish() {
    let f = Fixture::migrated().await;
    super::rewrite::seed(&f).await;
    let root = std::env::temp_dir().join(format!("news-presets-{}", f.schema));
    std::fs::create_dir_all(root.join("work")).unwrap();
    // The real steps, with the bulk gate forced open: a rejection must stop all three.
    let ctx = super::pages::ctx(&root, super::pages::tools(), super::pages::api());
    let handlers = news::steps::register(Handlers::default(), ctx)
        .with("followup.bulk_review", Arc::new(BulkGate));
    let ch = chief(&f, handlers);
    let run = ch
        .start(StartReq::board("followup", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g = open_gate(&f, run.run_id).await;
    answer(&ch, &run.short_id, &g, Decision::Rejected, None).await;
    wait_status(&f, run.run_id, "succeeded").await;
    for step in ["rerender", "update", "publish"] {
        assert_eq!(
            f.scalar_str(&format!(
                "select status from run_steps where run_id = '{}' and step = '{step}'",
                run.run_id
            ))
            .await,
            "skipped",
            "{step}"
        );
    }
    assert_eq!(f.scalar_i64("select count(*) from publish_outbox").await, 0);
    let _ = std::fs::remove_dir_all(&root);
}

// ---- Rollcall's proposals (A11) -------------------------------------------------------------------

/// A step that finishes with a fixed output: stands in for Rollcall's `health` and `probe` steps (#16).
struct Out(Value);
impl StepHandler for Out {
    fn run<'a>(&'a self, _: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        let out = self.0.clone();
        Box::pin(async move { Ok(StepOutcome::Done(out)) })
    }
}

/// Stands in for Rollcall's `review` step (#16): opens the `actions` gate over the proposals draft.
struct OpenActions;
impl StepHandler for OpenActions {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let proposals = cx.outputs["proposals"]["proposals"].clone();
            Ok(StepOutcome::OpenGates(vec![gates::GateOpen {
                gate: "actions".into(),
                subject: json!({"proposals": proposals}),
                summary: json!({"text": "Rollcall proposals"}),
                preview: None,
                whole_subject: true,
            }]))
        })
    }
}

/// Rollcall's own fake-`claude` root: tests run in parallel, so it must not share Frontpage's `ROOT`.
static ROLLCALL_ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// A11 as a fake `claude` Ghost would run: the skill is the call's prefix, the input is only data (red
/// and amber sources with their probes), and the reply is one proposal.
fn fake_rollcall(input: JobInput) -> JobFuture {
    Box::pin(async move {
        let root = ROLLCALL_ROOT.lock().unwrap().clone().unwrap();
        assert_eq!(input.args["step"], "A11");
        let prefix = input.args["prefix"].as_str().unwrap();
        assert!(prefix.starts_with("work/prefix/news-rollcall.") && root.join(prefix).is_file());
        let rel = input.args["input"].as_str().unwrap();
        let from: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join(rel)).unwrap()).unwrap();
        let ids: Vec<&str> = from["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["source_id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["ons", "bls"], "red and amber only");
        assert_eq!(from["sources"][0]["probe"]["error_class"], "http_404");
        assert_eq!(from["sources"][0]["error_classes"][0]["count"], 2);
        assert!(from["skill"].is_null());
        let reply = json!({"proposals": [{"source_id": "ons", "action": "dev_task",
            "reason": "The parser no longer reads the new table layout",
            "evidence": ["http_status: 404"]}]});
        let out = root.join(format!("work/rollcall/out-{}.json", input.job_id));
        std::fs::write(&out, reply.to_string()).unwrap();
        Ok(json!({"step": "A11", "valid": true, "stored": false,
                  "output": out.to_string_lossy(), "model": "claude-ghost-ran"}))
    })
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres"]
async fn rollcall_proposals_run_with_their_prefix_and_reach_the_actions_gate() {
    let f = Fixture::migrated().await;
    let root = std::env::temp_dir().join(format!("news-presets-{}", f.schema));
    std::fs::create_dir_all(root.join("work/rollcall")).unwrap();
    *ROLLCALL_ROOT.lock().unwrap() = Some(root.clone());
    let ctx = super::pages::ctx(&root, super::pages::tools(), super::pages::api());
    // The data of `news sources health`.
    let item = |id: &str, health: &str| {
        json!({"source_id": id, "health": health, "reasons": [], "ratio_304": 0.0,
               "error_classes": {"http_404": 2}, "last_success": null, "quota_used": null})
    };
    let health = json!({"items": [
        item("ons", "red"),
        item("fred", "green"),
        item("bls", "amber"),
    ]});
    let probe = json!({"probes": {"ons": {"ok": false, "refs": null, "error_class": "http_404"}}});
    let h = Handlers::default()
        .with("rollcall.health", Arc::new(Out(health)))
        .with("rollcall.probe", Arc::new(Out(probe)))
        .with("rollcall.review", Arc::new(OpenActions));
    let ch = chief(&f, news::steps::register(h, ctx));
    let (stop, rx) = tokio::sync::oneshot::channel::<()>();
    let mut opts = WorkOptions::new(vec!["ai".into()], "rollcall-w");
    opts.poll = Duration::from_millis(100);
    opts.maintenance = false;
    opts.active = ActiveJobs::default();
    let work = tokio::spawn(worker::run(
        f.pool.clone(),
        opts,
        |kind| (kind == "ai.write").then_some(fake_rollcall as Handler),
        async move {
            let _ = rx.await;
        },
    ));
    let run = ch
        .start(StartReq::board("rollcall", Map::new(), IfBusy::Offer))
        .await
        .unwrap()
        .run()
        .clone();
    ch.ensure_drivers().await.unwrap();
    wait_status(&f, run.run_id, "waiting_approval").await;
    assert_eq!(open_gate(&f, run.run_id).await.0, "actions");
    assert_eq!(
        f.scalar_str(&format!(
            "select output->'proposals'->0->>'source_id' || ':' || (output->>'model') from run_steps
              where run_id = '{}' and step = 'proposals'",
            run.run_id
        ))
        .await,
        "ons:claude-ghost-ran"
    );
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from jobs where run_id = '{}' and kind = 'ai.write'",
            run.run_id
        ))
        .await,
        1
    );
    let _ = stop.send(());
    let _ = work.await;
    let _ = std::fs::remove_dir_all(&root);
}
