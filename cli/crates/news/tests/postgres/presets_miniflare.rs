//! Every page-producing preset end to end on a fixture database, with the fake `claude` and the real
//! write API: `workers/api` on Miniflare (#20). The runs are the ones in `pages.rs` and `presets.rs`;
//! only the transport changes. Press's client (`news_press::api::Client`: keys, pacing, retries) and the
//! home page's `HttpWriteApi` send over loopback HTTP to the api, which validates every bundle and
//! curation again, stores it, and is asked afterwards what it holds.
//!
//! The gate limits (Followup's `bulk` above 100 pages, Salvage's `requeue` above 50 jobs) are proven in
//! those files with the publish step stubbed: a limit is decided before anything reaches the api.
//!
//! Needs Node and the repository's `bun install`, as well as Postgres (as `press_miniflare.rs`).

use super::fixture::Fixture;
use super::pages::{self, PAGE, World};
use super::presets::{answer, chief, open_gate, wait_status};
use super::press_miniflare::{KEY, MiniflareApi, http, write_page_with};
use chrono::{DateTime, TimeDelta, Utc};
use news::steps::{Ctx, HomePublisher};
use news_chief::driver::Handlers;
use news_chief::gates::Decision;
use news_chief::{BoxFut, IfBusy, StartReq};
use news_core::job::{Handler, JobFuture, JobInput};
use news_dispatch::worker::{self, ActiveJobs, Resolver, WorkOptions};
use news_press::api::{Api, ApiError, ApiRequest, ApiResponse, Method, page_key};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One api at a time: each test starts its own workerd, and several at once are heavy on a laptop.
static ONE_API: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Press's transport to the api on Miniflare, with the test Worker's throwaway key.
struct Loopback(String);

impl Api for Loopback {
    fn send(&self, req: ApiRequest) -> BoxFut<'_, Result<ApiResponse, ApiError>> {
        let origin = self.0.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let method = match req.method {
                    Method::Put => "PUT",
                    Method::Post => "POST",
                };
                let bearer = format!("Bearer {KEY}");
                let headers = [
                    ("Authorization", bearer.as_str()),
                    ("Idempotency-Key", req.idempotency_key.as_str()),
                    ("Content-Type", "application/json"),
                ];
                http(&origin, method, &req.path, &headers, &req.body)
                    .map(|(status, retry_after, body)| ApiResponse {
                        status,
                        retry_after,
                        body,
                    })
                    .map_err(|e| ApiError(e.to_string()))
            })
            .await
            .map_err(|e| ApiError(e.to_string()))?
        })
    }
}

/// Every `/v1` request the api answered, as `METHOD path status`; none may have failed.
fn answered(state: &Value) -> Vec<String> {
    let all: Vec<String> = state["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| format!("{} {} {}", r["method"], r["path"], r["status"]))
        .collect();
    assert!(
        state["requests"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"]
                .as_i64()
                .is_some_and(|s| (200..300).contains(&s))),
        "the api refused a request: {all:?}"
    );
    all
}

/// The version the api serves for `page` (its `LATEST` record).
fn live_version(state: &Value, page: &str) -> i64 {
    let latest: Vec<&Value> = state["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["PK"] == format!("PAGE#{page}") && i["SK"] == "LATEST")
        .collect();
    assert_eq!(latest.len(), 1, "no live record of {page}: {state}");
    latest[0]["version"].as_i64().unwrap()
}

/// Run `body` in a fresh world whose Press sends to a fresh api; return what the api holds then.
async fn on_the_api<F>(body: F) -> Value
where
    F: for<'a> FnOnce(&'a World) -> BoxFut<'a, ()>,
{
    let _one = ONE_API.lock().await;
    let api = MiniflareApi::start();
    let w = pages::world_on_api(Arc::new(Loopback(api.origin.clone()))).await;
    body(&w).await;
    // Every page Postgres calls published went out and was acknowledged.
    assert_eq!(
        w.f.scalar_i64(
            "select count(*) from publish_outbox where sent_at is null or dead_at is not null"
        )
        .await,
        0
    );
    w.finish().await;
    api.state().await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn edition_publishes_its_page_and_index_promotion_to_the_api() {
    let state = on_the_api(|w| Box::pin(pages::edition(w))).await;
    let sent = answered(&state);
    assert_eq!(live_version(&state, PAGE), 1);
    assert_eq!(
        sent.len(),
        2,
        "the page, then its index promotion: {sent:?}"
    );
    assert!(
        sent[0].starts_with(&format!("\"PUT\" \"/v1/pages/{PAGE}\"")),
        "{sent:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn flash_publishes_its_page_to_the_api() {
    let state = on_the_api(|w| Box::pin(pages::flash(w))).await;
    assert_eq!(answered(&state).len(), 1);
    assert_eq!(live_version(&state, PAGE), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn catchup_publishes_its_chunk_to_the_api_after_the_plan_gate() {
    let state = on_the_api(|w| Box::pin(pages::catchup(w))).await;
    answered(&state);
    assert_eq!(live_version(&state, PAGE), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn reprint_publishes_version_two_to_the_api_after_the_sample_gate() {
    let state = on_the_api(|w| Box::pin(pages::reprint(w))).await;
    answered(&state);
    assert_eq!(live_version(&state, PAGE), 2);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn followup_publishes_the_a1_update_of_a_direction_flip_to_the_api() {
    let state = on_the_api(|w| Box::pin(pages::followup_flip(w))).await;
    answered(&state);
    assert_eq!(live_version(&state, PAGE), 2);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn salvage_publishes_the_reexecuted_page_to_the_api() {
    let state = on_the_api(|w| Box::pin(pages::salvage(w))).await;
    answered(&state);
    assert_eq!(live_version(&state, PAGE), 1);
}

// ---- Frontpage ------------------------------------------------------------------------------------

/// The fake curator's repository root for this file's Frontpage test (tests run in parallel).
static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);

fn curator(input: JobInput) -> JobFuture {
    super::presets::curate(ROOT.lock().unwrap().clone().unwrap(), input)
}

fn resolve_curator() -> Resolver {
    |kind| (kind == "ai.write").then_some(curator as Handler)
}

/// `news home publish` as the service runs it, with the api's origin and the test Worker's key.
struct HomeOnApi(String);

impl HomePublisher for HomeOnApi {
    fn publish<'a>(
        &'a self,
        db: &'a news_store::PgPool,
        draft_id: i64,
        now: DateTime<Utc>,
    ) -> BoxFut<'a, news_core::NewsResult<Value>> {
        Box::pin(async move {
            let api = news_home::api::HttpWriteApi::new(&self.0)?;
            news_home::api::publish(
                db,
                draft_id,
                now,
                &api,
                || Ok(KEY.into()),
                news_home::api::Retry::default(),
            )
            .await
        })
    }
}

/// The twelve pages `home::seed` puts in Postgres, live on the api with the same categories, regions,
/// entities, tier and figure, published six hours ago by the api's clock (it checks the lead's age).
async fn pages_live_on(api: &MiniflareApi, work: &std::path::Path) {
    let at = (Utc::now() - TimeDelta::hours(6))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let press = Loopback(api.origin.clone());
    for k in 0..12 {
        let id = format!("home-p{k}");
        let sha = write_page_with(
            work,
            &id,
            json!({
                "tier": if k == 0 { 1 } else { 2 },
                "categories": [super::home::CATS[k]],
                "region": super::home::REGIONS[k],
                "entities": [{"id": format!("e-{k}"), "name": format!("Entity {k}"), "kind": "topic"}],
                "data_ids": if k == 0 { json!(["dp:cpi-yoy", "dp_p0_rate"]) } else { json!(["dp:cpi-yoy"]) },
                "published_at": at, "updated_at": at,
            }),
        );
        let body = news_press::bundle::load(work, &id, 1).unwrap().body;
        let key = page_key(&id, 1, &news_chief::gates::hex(&sha), "put_page").unwrap();
        let r = press
            .send(ApiRequest {
                method: Method::Put,
                path: format!("/v1/pages/{id}"),
                idempotency_key: key,
                body,
            })
            .await
            .unwrap();
        assert_eq!(r.status, 200, "{id}: {}", String::from_utf8_lossy(&r.body));
    }
}

/// Frontpage with the api: a failed check and a fix round, Request changes with a note, Approve; the
/// api checks the curation again against its own page records and makes it live as version 1. A second
/// run rejected in Board sends nothing.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn frontpage_publishes_the_approved_curation_to_the_api() {
    let _one = ONE_API.lock().await;
    let api = MiniflareApi::start();
    let f = Fixture::migrated().await;
    super::home::seed(&f).await;
    let root = std::env::temp_dir().join(format!("news-presets-mf-{}", f.schema));
    std::fs::create_dir_all(root.join("work/home")).unwrap();
    pages_live_on(&api, &root.join("api-pages")).await;
    *ROOT.lock().unwrap() = Some(root.clone());
    let ctx = Ctx {
        root: root.clone(),
        preview_base: super::presets::preview_server(),
        home: Arc::new(HomeOnApi(api.origin.clone())),
        ..pages::ctx(&root, pages::tools(), pages::api())
    };
    let ch = chief(&f, news::steps::register(Handlers::default(), ctx));
    let (stop, rx) = tokio::sync::oneshot::channel::<()>();
    let mut opts = WorkOptions::new(vec!["ai".into()], "presets-mf-w");
    opts.poll = Duration::from_millis(100);
    opts.maintenance = false;
    opts.active = ActiveJobs::default();
    let work = tokio::spawn(worker::run(
        f.pool.clone(),
        opts,
        resolve_curator(),
        async move {
            let _ = rx.await;
        },
    ));
    let start = || async {
        let run = ch
            .start(StartReq::board("frontpage", Map::new(), IfBusy::Offer))
            .await
            .unwrap()
            .run()
            .clone();
        ch.ensure_drivers().await.unwrap();
        run
    };
    let curations = |state: &Value| -> Vec<Value> {
        state["requests"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["path"] == "/v1/home/curation")
            .cloned()
            .collect()
    };

    let run = start().await;
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g1 = open_gate(&f, run.run_id).await;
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
    assert!(
        curations(&api.state().await).is_empty(),
        "nothing before the approval"
    );
    answer(&ch, &run.short_id, &g2, Decision::Approved, None).await;
    wait_status(&f, run.run_id, "succeeded").await;

    let state = api.state().await;
    let sent = curations(&state);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["status"], 200, "{sent:?}");
    let live: Vec<&Value> = state["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["PK"] == "HOME#CURATION" && i["made_live_at"].is_string())
        .collect();
    assert_eq!(live.len(), 1, "{state}");
    assert_eq!(live[0]["version"], 1);
    // The side stories are the ones Karthik asked to swap.
    assert_eq!(live[0]["slots"]["side"][0]["page_id"], "home-p2");
    assert_eq!(
        f.scalar_str(
            "select status || ':' || version::text from home_curations where status = 'published'"
        )
        .await,
        "published:1"
    );

    // Rejected in Board: the api hears nothing more.
    let run = start().await;
    wait_status(&f, run.run_id, "waiting_approval").await;
    let g = open_gate(&f, run.run_id).await;
    answer(&ch, &run.short_id, &g, Decision::Rejected, None).await;
    wait_status(&f, run.run_id, "succeeded").await;
    assert_eq!(curations(&api.state().await).len(), 1);

    let _ = stop.send(());
    let _ = work.await;
    let _ = std::fs::remove_dir_all(&root);
}
