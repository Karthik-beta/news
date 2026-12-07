//! Taster against a real database: duplicates (a press release syndicated by two wires is one story),
//! event keys, update detection, the grey zone through the embedding seam, the scoring inputs Nose
//! reads, `merge` and `split`, and `news stories show|members|similar`. Detection run twice changes
//! nothing.

use super::fixture::Fixture;
use chrono::{DateTime, TimeDelta, Utc};
use news_clerk::simhash::{as_bigint, simhash};
use news_taster::config;
use news_taster::detect::{Cand, Joiner, Neighbour, NoEmbedder, detect};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};

const BOARD: &str = include_str!("../../../news-taster/tests/fixtures/fomc-2025-09-17-board.txt");
const WIRE: &str = include_str!("../../../news-taster/tests/fixtures/fomc-2025-09-17-wire.txt");
const JUNE: &str = include_str!("../../../news-taster/tests/fixtures/fomc-2025-06-18-board.txt");

pub(super) fn t0() -> DateTime<Utc> {
    "2026-11-20T12:00:00Z".parse().unwrap()
}

pub(super) async fn source(pool: &PgPool, id: &str, tier: i16) {
    sqlx::query(
        "insert into sources (source_id, name, publisher, connector, base_url, source_tier, licence, attribution,
           redistribution, image_policy, rate_per_sec, regions, categories)
         values ($1, $1, 'x', $1, 'https://x.test/', $2, 'public-domain', 'x', true, 'none', 1.0, '{us}', '{economy}')",
    )
    .bind(id)
    .bind(tier)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into snapshots (sha256, source_id, url, fetched_at, http_status, bytes, storage_path)
         values (sha256($1::bytea), $2, 'https://x.test/a', now(), 200, 1, 'x')",
    )
    .bind(id.as_bytes())
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

/// A document of `text` from `source`; `sha` is its content hash.
pub(super) async fn doc(pool: &PgPool, source: &str, text: &str, sha: &str) -> i64 {
    sqlx::query_scalar(
        "insert into documents (snapshot_sha, kind, title, published_at, text_len, simhash, content_sha)
         values (sha256($1::bytea), 'press_release', 'x', $2, $3, $4, sha256($5::bytea)) returning doc_id",
    )
    .bind(source.as_bytes())
    .bind(t0())
    .bind(text.len() as i32)
    .bind(as_bigint(simhash(text)))
    .bind(sha.as_bytes())
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A new `news` candidate; `at` is when it was first seen.
pub(super) async fn cand(
    pool: &PgPool,
    source: &str,
    title: &str,
    key: Option<&str>,
    doc: Option<i64>,
    at: DateTime<Utc>,
) -> i64 {
    sqlx::query_scalar(
        "insert into candidates (source_id, url, title, event_key, doc_ids, page_type, page_type_by, categories,
           region, published_at, first_seen, status)
         values ($1, 'https://x.test/' || $2, $2, $3, $4, 'news', 'rule', '{economy}', 'us', $5, $5, 'new')
         returning cand_id",
    )
    .bind(source)
    .bind(title)
    .bind(key)
    .bind(doc.map_or_else(Vec::new, |d| vec![d]))
    .bind(at)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub(super) async fn n(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

/// Every taster-owned row as one text, to compare before and after a re-run.
async fn dump(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "select coalesce((select string_agg(s::text, E'\n' order by story_id) from stories s), '') || '#' ||
                coalesce((select string_agg(c::text, E'\n' order by cand_id) from candidates c), '') || '#' ||
                (select count(*) from jobs)::text",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

pub(super) async fn publish_page(pool: &PgPool, story: i64) {
    let page = format!("2026/11/p{story}");
    sqlx::query(
        "insert into pages (page_id, slug, story_id, page_type, version, status, published_at)
         values ($1, $1, $2, 'news', 1, 'published', $3)",
    )
    .bind(&page)
    .bind(story)
    .bind(t0())
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("update stories set status = 'covered', page_id = $2 where story_id = $1")
        .bind(story)
        .bind(&page)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_release_syndicated_by_two_wires_is_one_story_and_a_rerun_changes_nothing() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "fed", 1).await;
    source(p, "wire-a", 2).await;
    source(p, "wire-b", 3).await;
    let board = doc(p, "fed", BOARD, "board").await;
    let wire = doc(p, "wire-a", WIRE, "wire").await;
    // The same bytes arrive again from another wire: an exact duplicate.
    let same = doc(p, "wire-b", WIRE, "wire").await;
    let june = doc(p, "fed", JUNE, "june").await;
    let late = doc(p, "wire-b", WIRE, "late").await;
    cand(p, "fed", "Fed statement", None, Some(board), t0()).await;
    cand(
        p,
        "wire-a",
        "Fed holds",
        None,
        Some(wire),
        t0() + TimeDelta::minutes(5),
    )
    .await;
    cand(
        p,
        "wire-b",
        "Fed holds again",
        None,
        Some(same),
        t0() + TimeDelta::minutes(9),
    )
    .await;
    // The June statement reads alike but is another event: its own story.
    cand(
        p,
        "fed",
        "Fed statement June",
        None,
        Some(june),
        t0() + TimeDelta::minutes(12),
    )
    .await;
    // The September text again eight days later, with another hash: outside the 7-day SimHash window.
    cand(
        p,
        "wire-b",
        "Fed late",
        None,
        Some(late),
        t0() + TimeDelta::days(8),
    )
    .await;

    let t = config::v1().unwrap();
    let report = detect(p, &NoEmbedder, &t).await.unwrap();
    assert_eq!(report.candidates, 5);
    // wire-a joined through SimHash and wire-b's copy through its content hash.
    assert_eq!(
        (report.near_duplicates, report.exact_duplicates),
        (1, 1),
        "{report:?}"
    );
    assert_eq!(report.new_stories, 3, "{report:?}");
    assert_eq!(n(p, "select count(*) from stories").await, 3);
    assert_eq!(
        n(
            p,
            "select member_count::bigint from stories order by story_id limit 1"
        )
        .await,
        3
    );
    // Scoring input for the Fed story: Nose's shape, the best (tier 1) member leading.
    let input: Value =
        sqlx::query_scalar("select score_input from stories order by story_id limit 1")
            .fetch_one(p)
            .await
            .unwrap();
    assert_eq!(input["event_type"], "news_story");
    assert_eq!(input["page"], json!({"type": "news", "primary_sources": 1}));
    assert_eq!(
        (input["source_tier"].as_i64(), input["action"].as_str()),
        (Some(1), Some("new"))
    );
    assert_eq!(input["regions"], json!(["north-america"]));
    serde_json::from_value::<news_nose::score::StoryInput>(input).unwrap();

    let before = dump(p).await;
    assert_eq!(
        detect(p, &NoEmbedder, &t).await.unwrap(),
        Default::default()
    );
    assert_eq!(dump(p).await, before, "a re-run must change nothing");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_candidate_for_a_covered_story_is_an_update_nose_can_score() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "fed", 1).await;
    source(p, "wire-a", 2).await;
    cand(p, "fed", "Fed", Some("news:fed:2026-11-19"), None, t0()).await;
    cand(
        p,
        "wire-a",
        "Fed wire",
        Some("news:fed:2026-11-19"),
        None,
        t0(),
    )
    .await;
    let t = config::v1().unwrap();
    let r = detect(p, &NoEmbedder, &t).await.unwrap();
    assert_eq!(
        (r.by_event_key, r.new_stories, r.updates, r.scoreable),
        // by_event_key counts joins to an existing keyed story; the first candidate creates it.
        (1, 1, 0, 1),
        "{r:?}"
    );
    let story = n(p, "select story_id from stories").await;

    publish_page(p, story).await;
    // Covered stories are not in Nose's open list ...
    assert!(news_nose::store::open_inputs(p).await.unwrap().is_empty());
    // ... until a new candidate for the same key arrives.
    cand(
        p,
        "wire-a",
        "Fed follow-up",
        Some("news:fed:2026-11-19"),
        None,
        t0() + TimeDelta::hours(3),
    )
    .await;
    let r = detect(p, &NoEmbedder, &t).await.unwrap();
    assert_eq!((r.updates, r.new_stories), (1, 0), "{r:?}");
    assert_eq!(
        sqlx::query_scalar::<_, String>("select status from stories")
            .fetch_one(p)
            .await
            .unwrap(),
        "open"
    );
    let open = news_nose::store::open_inputs(p).await.unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].1["action"], "update");
    assert_eq!(open[0].1["novelty"], json!({"kind": "follow_up"}));
    // It scores: the stored input is what Nose's `score` reads.
    let input: news_nose::score::StoryInput = serde_json::from_value(open[0].1.clone()).unwrap();
    let cfg = news_nose::config::v1().unwrap();
    news_nose::score::score(
        &input,
        t0() + TimeDelta::hours(4),
        &Default::default(),
        &cfg,
    )
    .unwrap();
    assert_eq!(n(p, "select member_count::bigint from stories").await, 3);
}

/// Neighbours fixed by the test, standing in for the embedder.
struct Fixed(Vec<Neighbour>);

impl Joiner for Fixed {
    async fn neighbours(
        &self,
        _: &mut PgConnection,
        _: &Cand,
        _: &config::Thresholds,
    ) -> Result<Vec<Neighbour>, sqlx::Error> {
        Ok(self.0.clone())
    }
}

fn near(story_id: i64, cos: f64, shared_entity: bool, has_page: bool) -> Fixed {
    Fixed(vec![Neighbour {
        story_id,
        cos,
        shared_entity,
        has_page,
    }])
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn the_grey_zone_asks_a4_and_stays_separate_without_an_answer() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "wire-a", 2).await;
    let t = config::v1().unwrap();
    cand(p, "wire-a", "Chip export curbs widen", None, None, t0()).await;
    detect(p, &NoEmbedder, &t).await.unwrap();
    let first = n(p, "select story_id from stories").await;

    // 0.78 is in the grey zone: an A4 job, and the candidate is its own story.
    let c2 = cand(
        p,
        "wire-a",
        "Export controls on chips expand",
        None,
        None,
        t0() + TimeDelta::hours(1),
    )
    .await;
    let r = detect(p, &near(first, 0.78, true, false), &t)
        .await
        .unwrap();
    assert_eq!(
        (r.grey_zone, r.by_similarity, r.new_stories),
        (1, 0, 1),
        "{r:?}"
    );
    assert_eq!(n(p, "select count(*) from stories").await, 2);
    let (kind, pool, args): (String, String, Value) =
        sqlx::query_as("select kind, pool, args from jobs")
            .fetch_one(p)
            .await
            .unwrap();
    assert_eq!((kind.as_str(), pool.as_str()), ("ai.storymatch", "ai"));
    assert_eq!(args, json!({"cand": c2, "story": first, "cos": 0.78}));
    let input: Value = sqlx::query_scalar("select score_input from stories where story_id <> $1")
        .bind(first)
        .fetch_one(p)
        .await
        .unwrap();
    assert_eq!(
        input["novelty"],
        json!({"kind": "similar", "max_cos": 0.78})
    );

    // The same pair is asked once: the job's unique key holds if the candidate is detected again.
    sqlx::query("update candidates set status = 'new', story_id = null where cand_id = $1")
        .bind(c2)
        .execute(p)
        .await
        .unwrap();
    detect(p, &near(first, 0.78, true, false), &t)
        .await
        .unwrap();
    assert_eq!(n(p, "select count(*) from jobs").await, 1);

    // Over the join bar with a shared entity: joins. Over it without one: grey. Under 0.72: new.
    cand(p, "wire-a", "c3", None, None, t0() + TimeDelta::hours(2)).await;
    let r = detect(p, &near(first, 0.9, true, false), &t).await.unwrap();
    assert_eq!((r.by_similarity, r.grey_zone), (1, 0), "{r:?}");
    cand(p, "wire-a", "c4", None, None, t0() + TimeDelta::hours(3)).await;
    let r = detect(p, &near(first, 0.9, false, false), &t)
        .await
        .unwrap();
    assert_eq!((r.grey_zone, r.by_similarity), (1, 0), "{r:?}");
    cand(p, "wire-a", "c5", None, None, t0() + TimeDelta::hours(4)).await;
    let r = detect(p, &near(first, 0.5, true, false), &t).await.unwrap();
    assert_eq!(
        (r.grey_zone, r.by_similarity, r.new_stories),
        (0, 0, 1),
        "{r:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_close_match_to_a_story_with_a_page_is_an_update() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "wire-a", 2).await;
    let t = config::v1().unwrap();
    cand(p, "wire-a", "Fed holds", None, None, t0()).await;
    detect(p, &NoEmbedder, &t).await.unwrap();
    let story = n(p, "select story_id from stories").await;
    publish_page(p, story).await;
    // 0.84 to a page is grey; 0.86 with a shared entity joins it as an update.
    cand(
        p,
        "wire-a",
        "Fed holds rates",
        None,
        None,
        t0() + TimeDelta::hours(1),
    )
    .await;
    let r = detect(p, &near(story, 0.84, true, true), &t).await.unwrap();
    assert_eq!((r.updates, r.grey_zone), (0, 1), "{r:?}");
    cand(
        p,
        "wire-a",
        "Fed holds rates steady",
        None,
        None,
        t0() + TimeDelta::hours(2),
    )
    .await;
    let r = detect(p, &near(story, 0.86, true, true), &t).await.unwrap();
    assert_eq!((r.updates, r.by_similarity), (1, 1), "{r:?}");
    assert_eq!(
        n(
            p,
            &format!("select count(*) from stories where story_id = {story} and status = 'open'")
        )
        .await,
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn merge_and_split_move_candidates_and_keep_event_keys_pointing_home() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "wire-a", 2).await;
    let t = config::v1().unwrap();
    cand(p, "wire-a", "A one", Some("news:a"), None, t0()).await;
    let b1 = cand(
        p,
        "wire-a",
        "B one",
        Some("news:b"),
        None,
        t0() + TimeDelta::hours(1),
    )
    .await;
    let b2 = cand(
        p,
        "wire-a",
        "B two",
        Some("news:b"),
        None,
        t0() + TimeDelta::hours(2),
    )
    .await;
    detect(p, &NoEmbedder, &t).await.unwrap();
    let a = n(p, "select story_id from stories where event_key = 'news:a'").await;
    let b = n(p, "select story_id from stories where event_key = 'news:b'").await;

    // Merge A into B: B has all three, A is closed, and a later 'news:a' candidate lands in B.
    news_taster::edit::merge(p, a, b).await.unwrap();
    assert_eq!(
        n(
            p,
            &format!("select member_count::bigint from stories where story_id = {b}")
        )
        .await,
        3
    );
    assert_eq!(
        n(
            p,
            &format!("select count(*) from stories where story_id = {a} and status = 'closed'")
        )
        .await,
        1
    );
    cand(
        p,
        "wire-a",
        "A two",
        Some("news:a"),
        None,
        t0() + TimeDelta::hours(3),
    )
    .await;
    detect(p, &NoEmbedder, &t).await.unwrap();
    assert_eq!(
        n(
            p,
            &format!("select member_count::bigint from stories where story_id = {b}")
        )
        .await,
        4
    );
    assert_eq!(n(p, "select count(*) from stories").await, 2);
    // Refusals: itself, a merged-away story, and a story with a page folded into another.
    assert!(news_taster::edit::merge(p, b, b).await.is_err());
    assert!(news_taster::edit::merge(p, a, b).await.is_err());
    cand(
        p,
        "wire-a",
        "C",
        Some("news:c"),
        None,
        t0() + TimeDelta::hours(4),
    )
    .await;
    detect(p, &NoEmbedder, &t).await.unwrap();
    let cs = n(p, "select story_id from stories where event_key = 'news:c'").await;
    publish_page(p, cs).await;
    let err = news_taster::edit::merge(p, cs, b).await.unwrap_err();
    assert!(err.message.contains("has a page"), "{}", err.message);
    // Merging into a story with a page reopens it as an update.
    news_taster::edit::merge(p, b, cs).await.unwrap();
    assert_eq!(
        n(
            p,
            &format!("select count(*) from stories where story_id = {cs} and status = 'open'")
        )
        .await,
        1
    );
    let input: Value = sqlx::query_scalar("select score_input from stories where story_id = $1")
        .bind(cs)
        .fetch_one(p)
        .await
        .unwrap();
    assert_eq!(input["action"], "update");

    // Split two candidates off C's story; at least one must stay, and they must belong to it.
    assert!(news_taster::edit::split(p, cs, &[]).await.is_err());
    assert!(news_taster::edit::split(p, cs, &[9999]).await.is_err());
    let all: Vec<i64> = sqlx::query_scalar("select cand_id from candidates where story_id = $1")
        .bind(cs)
        .fetch_all(p)
        .await
        .unwrap();
    assert!(news_taster::edit::split(p, cs, &all).await.is_err());
    let new = news_taster::edit::split(p, cs, &[b1, b2]).await.unwrap();
    assert_eq!(
        n(
            p,
            &format!("select member_count::bigint from stories where story_id = {new}")
        )
        .await,
        2
    );
    assert_eq!(
        n(
            p,
            &format!("select member_count::bigint from stories where story_id = {cs}")
        )
        .await,
        all.len() as i64 - 2
    );
    assert_eq!(
        n(p, &format!("select count(*) from stories where story_id = {new} and event_key is null and score_input is not null")).await,
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn stories_show_members_and_similar_print_their_contracts() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "fed", 1).await;
    source(p, "bls", 1).await;
    let board = doc(p, "fed", BOARD, "board").await;
    let c1 = cand(
        p,
        "fed",
        "Fed statement",
        Some("news:fomc:2025-09-17"),
        Some(board),
        t0(),
    )
    .await;
    let c2 = cand(p, "bls", "No text", None, None, t0() + TimeDelta::hours(1)).await;
    detect(p, &NoEmbedder, &config::v1().unwrap())
        .await
        .unwrap();

    let (env, code, ..) = f.call(&["stories", "show", "news:fomc:2025-09-17"]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(
        env["data"],
        json!({"story_id": 1, "event_key": "news:fomc:2025-09-17", "title": "Fed statement",
               "member_count": 1, "status": "open", "page_id": null})
    );
    let (env, code, ..) = f.call(&["stories", "show", "1"]);
    assert_eq!((code, env["data"]["story_id"].as_i64()), (0, Some(1)));
    let (env, code, ..) = f.call(&["stories", "show", "99"]);
    assert_eq!(
        (code, env["error"]["code"].as_str()),
        (3, Some("not_found")),
        "{env}"
    );

    let (env, code, ..) = f.call(&["stories", "members", "1"]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(
        env["data"]["items"],
        json!([{"cand_id": c1, "source_id": "fed", "title": "Fed statement",
                "published_at": t0().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)}])
    );

    // The wire's text, not the Board's, finds the story by SimHash (cos 1 - Hamming/64).
    let (env, code, ..) = f.call(&["stories", "similar", "--text", WIRE]);
    assert_eq!(code, 0, "{env}");
    let top = &env["data"]["items"][0];
    assert_eq!(top["story_id"], 1);
    assert!(top["cos"].as_f64().unwrap() >= 1.0 - 3.0 / 64.0, "{top}");
    let (env, code, ..) = f.call(&[
        "stories",
        "similar",
        "--text",
        "inflation expectations eased",
    ]);
    assert_eq!(
        (code, env["data"]["items"].as_array().unwrap().len()),
        (0, 0),
        "{env}"
    );
    // A candidate with no text has no SimHash neighbours: an empty list and a warning.
    let (env, code, ..) = f.call(&["stories", "similar", "--cand", &c2.to_string()]);
    assert_eq!(
        (code, env["data"]["items"].as_array().unwrap().len()),
        (0, 0),
        "{env}"
    );
    assert_eq!(env["warnings"].as_array().unwrap().len(), 1, "{env}");
    let (env, code, ..) = f.call(&["stories", "similar", "--cand", "9999"]);
    assert_eq!(
        (code, env["error"]["code"].as_str()),
        (3, Some("not_found")),
        "{env}"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn the_sql_hamming_distance_is_the_clerks() {
    let f = Fixture::migrated().await;
    for (a, b) in [(BOARD, WIRE), (BOARD, JUNE), (WIRE, WIRE)] {
        let (x, y) = (as_bigint(simhash(a)), as_bigint(simhash(b)));
        let sql: i64 = sqlx::query_scalar("select bit_count(($1::bigint # $2::bigint)::bit(64))")
            .bind(x)
            .bind(y)
            .fetch_one(&f.pool)
            .await
            .unwrap();
        assert_eq!(
            sql,
            i64::from(news_clerk::simhash::distance(simhash(a), simhash(b)))
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn two_detect_runs_at_once_group_each_candidate_once_and_leave_no_empty_story() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "wire-a", 2).await;
    let t = config::v1().unwrap();
    for (i, key) in [Some("news:x"), Some("news:x"), Some("news:y"), None]
        .into_iter()
        .enumerate()
    {
        cand(
            p,
            "wire-a",
            &format!("Item {i}"),
            key,
            None,
            t0() + TimeDelta::minutes(i as i64),
        )
        .await;
    }
    let (a, b) = tokio::join!(detect(p, &NoEmbedder, &t), detect(p, &NoEmbedder, &t));
    let (a, b) = (a.unwrap(), b.unwrap());
    // Whichever ran first did all the work; the other found nothing new.
    assert_eq!(a.candidates + b.candidates, 4, "{a:?} {b:?}");
    assert_eq!(n(p, "select count(*) from stories").await, 3);
    assert_eq!(
        n(p, "select count(*) from stories where member_count = 0").await,
        0
    );
    assert_eq!(
        n(
            p,
            "select count(*) from candidates where status = 'grouped' and story_id is not null"
        )
        .await,
        4
    );
}

/// A data point of `series`, in `unit`, for `start`..`end`, first published at `vintage` (a day).
#[allow(clippy::too_many_arguments)]
async fn point(
    pool: &PgPool,
    source: &str,
    id: &str,
    (series, concept, unit): (&str, &str, &str),
    (start, end): (&str, &str),
    vintage: &str,
    value: &str,
    supersedes: Option<&str>,
) {
    sqlx::query(
        "insert into data_points (dp_id, context_key, series_key, concept, label, value_text, value, unit,
           period_label, period_start, period_end, period_type, vintage, supersedes, snapshot_sha, locator,
           parser, retrieved_at)
         values ($1, $1, $2, $3, 'x', $4::text, $4::text::numeric, $5, $6::text || '/' || $7::text, $6::date,
           $7::date, 'duration', ($8::text)::timestamptz, $9, sha256($10::bytea), '{}'::jsonb, 'test@1', now())",
    )
    .bind(id)
    .bind(series)
    .bind(concept)
    .bind(value)
    .bind(unit)
    .bind(start)
    .bind(end)
    .bind(vintage)
    .bind(supersedes)
    .bind(source.as_bytes())
    .execute(pool)
    .await
    .unwrap();
}

/// A new candidate of `page_type` with data points.
async fn cand_points(
    pool: &PgPool,
    source: &str,
    key: &str,
    page_type: &str,
    dp_ids: &[&str],
) -> i64 {
    sqlx::query_scalar(
        "insert into candidates (source_id, url, title, event_key, dp_count, dp_ids, page_type, page_type_by,
           categories, region, published_at, first_seen, status)
         values ($1, 'https://x.test/' || $2, $2, $2, $3, $4, $5, 'rule', '{economy}', 'us', $6, $6, 'new')
         returning cand_id",
    )
    .bind(source)
    .bind(key)
    .bind(dp_ids.len() as i32)
    .bind(dp_ids)
    .bind(page_type)
    .bind(t0())
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The stored input of the story with this event key, which Nose must be able to score.
async fn scored_input(pool: &PgPool, key: &str) -> Value {
    let input: Value = sqlx::query_scalar("select score_input from stories where event_key = $1")
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap();
    let parsed: news_nose::score::StoryInput = serde_json::from_value(input.clone())
        .unwrap_or_else(|e| panic!("{key} has no usable score input: {e}"));
    let cfg = news_nose::config::v1().unwrap();
    news_nose::score::score(&parsed, t0(), &Default::default(), &cfg).unwrap();
    input
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn policy_report_and_quarterly_earnings_stories_get_inputs_nose_scores() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    for s in ["cb-fed", "imf", "sec-edgar"] {
        source(p, s, 1).await;
    }

    // Policy: nine decisions of one rate, +50 bp, six holds, then a 25 bp cut (a change of direction).
    let rate = ("rate:cb-fed", "policy_rate", "Percent per annum");
    let levels = [
        "4.50", "5.00", "5.00", "5.00", "5.00", "5.00", "5.00", "5.00", "4.75",
    ];
    for (i, v) in levels.iter().enumerate() {
        let day = format!("2026-{:02}-15", i + 1);
        point(
            p,
            "cb-fed",
            &format!("dp_rate{i}"),
            rate,
            (day.as_str(), day.as_str()),
            &day,
            v,
            None,
        )
        .await;
    }
    cand_points(
        p,
        "cb-fed",
        "policy:fed:2026-09-15",
        "policy",
        &["dp_rate8"],
    )
    .await;

    // Report: this edition's headline forecast revises the one before by +0.5 pp; two revisions before.
    let weo = ("imf:weo:world-growth", "forecast", "Percent");
    let year = ("2026-01-01", "2026-12-31");
    point(p, "imf", "dp_weo1", weo, year, "2025-04-15", "3.0", None).await;
    point(
        p,
        "imf",
        "dp_weo2",
        weo,
        year,
        "2025-10-15",
        "3.2",
        Some("dp_weo1"),
    )
    .await;
    point(
        p,
        "imf",
        "dp_weo3",
        weo,
        year,
        "2026-04-15",
        "3.1",
        Some("dp_weo2"),
    )
    .await;
    point(
        p,
        "imf",
        "dp_weo4",
        weo,
        year,
        "2026-10-15",
        "3.6",
        Some("dp_weo3"),
    )
    .await;
    cand_points(p, "imf", "report:imf:weo-2026-10", "report", &["dp_weo4"]).await;

    // Earnings: Q2 revenue up 30% on a year earlier after Q1's 10%; net income flips to a loss.
    let rev = ("xbrl:1:us-gaap:Revenues", "us-gaap:Revenues", "USD");
    let net = (
        "xbrl:1:us-gaap:NetIncomeLoss",
        "us-gaap:NetIncomeLoss",
        "USD",
    );
    let quarters = [
        ("2025-01-01", "2025-03-31", "100", "5"),
        ("2025-04-01", "2025-06-30", "110", "8"),
        ("2026-01-01", "2026-03-31", "110", "6"),
        ("2026-04-01", "2026-06-30", "143", "-5"),
    ];
    for (i, (start, end, revenue, income)) in quarters.iter().enumerate() {
        let (id_r, id_n) = (format!("dp_rev{i}"), format!("dp_ni{i}"));
        let span = (*start, *end);
        point(p, "sec-edgar", &id_r, rev, span, end, revenue, None).await;
        point(p, "sec-edgar", &id_n, net, span, end, income, None).await;
    }
    let key = "earnings:0000000001:2026Q2";
    cand_points(p, "sec-edgar", key, "earnings", &["dp_rev3", "dp_ni3"]).await;

    let t = config::v1().unwrap();
    let r = detect(p, &NoEmbedder, &t).await.unwrap();
    assert_eq!(
        (r.new_stories, r.scoreable, r.unscoreable),
        (3, 3, 0),
        "{r:?}"
    );

    let input = scored_input(p, "policy:fed:2026-09-15").await;
    assert_eq!(input["event_type"], "policy_major");
    assert_eq!(
        input["page"],
        json!({"type": "policy", "change_bp": -25, "statement_change": 0.0,
               "holds_before": 6, "reversal": true})
    );

    let input = scored_input(p, "report:imf:weo-2026-10").await;
    assert_eq!(input["event_type"], "report_flagship");
    assert_eq!(
        input["page"],
        json!({"type": "report", "revision": 0.5, "past_revisions": [0.2, -0.1]})
    );

    let input = scored_input(p, key).await;
    assert_eq!(input["event_type"], "company_results");
    assert_eq!(input["page"]["flip"], true);
    let near = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 1e-9;
    assert!(near(&input["page"]["growth"], 0.3), "{input}");
    // Q1 2026 is the only earlier quarter with a year-ago quarter: one earlier growth, 10%.
    let past = input["page"]["past_growth"].as_array().unwrap();
    assert!(past.len() == 1 && near(&past[0], 0.1), "{input}");

    // Re-reading the data changes nothing.
    let before = dump(p).await;
    let mut conn = p.acquire().await.unwrap();
    for story in 1..=3 {
        news_taster::input::refresh(&mut conn, story, news_nose::score::Novelty::NewEvent)
            .await
            .unwrap();
    }
    drop(conn);
    assert_eq!(dump(p).await, before);

    // A macro story whose candidate has no data points (stored before `dp_ids`) stays unscored.
    source(p, "fred", 1).await;
    sqlx::query(
        "insert into candidates (source_id, url, title, event_key, page_type, page_type_by, categories, region,
           first_seen, status)
         values ('fred', 'https://x.test/m', 'm', 'macro:us.cpi:2026-10', 'macro', 'rule', '{economy}', 'us', now(), 'new')",
    )
    .execute(p)
    .await
    .unwrap();
    let r = detect(p, &NoEmbedder, &t).await.unwrap();
    assert_eq!((r.scoreable, r.unscoreable), (0, 1), "{r:?}");
}

/// A Bank of Canada statement carries no data points; its rate move is read from the Valet series by date.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_bank_of_canada_decision_reads_its_rate_move_from_the_valet_series() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "cb-boc", 1).await;
    source(p, "cb-rba", 1).await;
    // The target for the overnight rate, one point per date a new target took effect.
    let rate = ("boc-valet:B114039", "B114039", "Percent");
    for (i, (day, v)) in [
        ("2025-12-10", "2.50"),
        ("2026-03-12", "2.25"),
        ("2026-06-03", "2.00"),
    ]
    .iter()
    .enumerate()
    {
        point(
            p,
            "cb-boc",
            &format!("dp_boc{i}"),
            rate,
            (day, day),
            "2026-06-04",
            v,
            None,
        )
        .await;
    }
    for key in [
        "policy:boc:2026-06-03", // a cut that took effect the day of the decision
        "policy:boc:2026-04-15", // no change since 12 March: a hold
        "policy:boc:2025-10-29", // before the series starts: nothing to read
    ] {
        cand_points(p, "cb-boc", key, "policy", &[]).await;
    }
    // The Reserve Bank of Australia has no rate series source: its decision stays unscored.
    cand_points(p, "cb-rba", "policy:rba:2026-06-17", "policy", &[]).await;

    let r = detect(p, &NoEmbedder, &config::v1().unwrap())
        .await
        .unwrap();
    assert_eq!(
        (r.new_stories, r.scoreable, r.unscoreable),
        (4, 2, 2),
        "{r:?}"
    );

    let input = scored_input(p, "policy:boc:2026-06-03").await;
    assert_eq!(input["event_type"], "policy_major");
    assert_eq!(
        input["page"],
        json!({"type": "policy", "change_bp": -25, "statement_change": 0.0,
               "holds_before": 0, "reversal": false})
    );
    let hold = scored_input(p, "policy:boc:2026-04-15").await;
    assert_eq!(hold["page"]["change_bp"], 0);
    for key in ["policy:boc:2025-10-29", "policy:rba:2026-06-17"] {
        let stored: Option<Value> =
            sqlx::query_scalar("select score_input from stories where event_key = $1")
                .bind(key)
                .fetch_one(p)
                .await
                .unwrap();
        assert!(stored.is_none(), "{key}");
    }
    // Planning says what it could not score, and why.
    let skipped = news::steps::plan::skipped(p, None).await.unwrap();
    assert_eq!(
        skipped,
        [
            json!({"reason": "no data points yet", "count": 1, "example": "policy:boc:2025-10-29"}),
            json!({"reason": "no data points yet (cb-rba has no rate series source yet)", "count": 1,
                   "example": "policy:rba:2026-06-17"}),
        ]
    );

    // The rate series arrives later (a Valet fetch after the statement): the next detection reads the
    // story again, so it no longer waits for a new candidate to join it.
    let early = ("boc-valet:B114039", "B114039", "Percent");
    point(
        p,
        "cb-boc",
        "dp_bocearly",
        early,
        ("2025-09-03", "2025-09-03"),
        "2026-06-04",
        "2.75",
        None,
    )
    .await;
    let r = detect(p, &NoEmbedder, &config::v1().unwrap())
        .await
        .unwrap();
    assert_eq!(
        (r.new_stories, r.scoreable, r.unscoreable),
        (0, 1, 1),
        "{r:?}"
    );
    let late = scored_input(p, "policy:boc:2025-10-29").await;
    assert_eq!(late["page"]["change_bp"], 0);
    let skipped = news::steps::plan::skipped(p, None).await.unwrap();
    assert_eq!(skipped.len(), 1, "{skipped:?}");
}

/// The ECB's decision reads its deposit facility rate on the first Wednesday after the meeting. Its series has no
/// row for a hold, so a hold is read only once the series has been fetched on or after that Wednesday: the newest
/// fetch of its URL (a stored snapshot or a 304, any query), not the points' vintage, which a hold never moves.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn an_ecb_decision_reads_its_rate_on_its_wednesday_and_a_hold_once_fetched_since() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "cb-ecb", 1).await;
    source(p, "ecb", 1).await;
    let dfr = ("ecb:FM:B.U2.EUR.4F.KR.DFR.LEV", "DFR", "Percent per annum");
    for (i, (day, v)) in [("2026-06-17", "2.25"), ("2026-09-16", "2.50")]
        .iter()
        .enumerate()
    {
        point(
            p,
            "ecb",
            &format!("dp_ecb{i}"),
            dfr,
            (day, day),
            "2026-09-16",
            v,
            None,
        )
        .await;
    }
    // The series as last fetched the day after the September move.
    sqlx::query("update snapshots set fetched_at = '2026-09-17T06:00:00Z' where source_id = 'ecb'")
        .execute(p)
        .await
        .unwrap();
    // The decision of Thursday 10 September (effective the 16th), and a hold on Thursday 29 October (its new rate
    // would take effect on 4 November).
    for key in ["policy:ecb:2026-09-10", "policy:ecb:2026-10-29"] {
        cand_points(p, "cb-ecb", key, "policy", &[]).await;
    }
    let r = detect(p, &NoEmbedder, &config::v1().unwrap())
        .await
        .unwrap();
    assert_eq!(
        (r.new_stories, r.scoreable, r.unscoreable),
        (2, 1, 1),
        "{r:?}"
    );
    let moved = scored_input(p, "policy:ecb:2026-09-10").await;
    assert_eq!(moved["page"]["change_bp"], 25);
    let held: Option<Value> = sqlx::query_scalar(
        "select score_input from stories where event_key = 'policy:ecb:2026-10-29'",
    )
    .fetch_one(p)
    .await
    .unwrap();
    assert!(
        held.is_none(),
        "not fetched since 4 November: the move may not have arrived"
    );

    // A discovery probe of the same series on 5 November answers 304: no new row, but the series was read.
    sqlx::query(
        "insert into fetch_state (url_hash, url, source_id, last_status, last_fetched)
         values (sha256('probe'::bytea), 'https://x.test/a?lastNObservations=1', 'ecb', 304,
                 '2026-11-05T06:00:00Z')",
    )
    .execute(p)
    .await
    .unwrap();
    let r = detect(p, &NoEmbedder, &config::v1().unwrap())
        .await
        .unwrap();
    assert_eq!(
        (r.new_stories, r.scoreable, r.unscoreable),
        (0, 1, 0),
        "{r:?}"
    );
    let held = scored_input(p, "policy:ecb:2026-10-29").await;
    assert_eq!(held["page"]["change_bp"], 0);
}

/// The Bank of England's decision reads its move from the Bank Rate page's series, the Fed's from FRED's
/// daily target range (both bounds).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn bank_of_england_and_fed_decisions_read_their_rate_move_from_their_series() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "cb-boe", 1).await;
    source(p, "cb-fed", 1).await;
    source(p, "fred", 1).await;
    let boe = ("boe-bank-rate:IUDBEDR", "IUDBEDR", "Percent");
    for (i, (day, v)) in [("2025-12-18", "3.75"), ("2026-11-05", "4.00")]
        .iter()
        .enumerate()
    {
        let id = format!("dp_boe{i}");
        point(p, "cb-boe", &id, boe, (day, day), "2026-11-06", v, None).await;
    }
    // FRED's target range, a value for each day from the day it took effect (DFEDTARU/DFEDTARL).
    let upper = ("fred:DFEDTARU", "DFEDTARU", "Percent");
    let lower = ("fred:DFEDTARL", "DFEDTARL", "Percent");
    for (i, (day, u, l)) in [
        ("2026-10-28", "4.00", "3.75"),
        ("2026-10-29", "3.75", "3.50"),
        ("2026-12-09", "3.75", "3.50"),
        ("2026-12-10", "3.75", "3.50"),
    ]
    .iter()
    .enumerate()
    {
        let (du, dl) = (format!("dp_u{i}"), format!("dp_l{i}"));
        point(p, "fred", &du, upper, (day, day), "2026-12-11", u, None).await;
        point(p, "fred", &dl, lower, (day, day), "2026-12-11", l, None).await;
    }
    for (src, key) in [
        ("cb-boe", "policy:boe:2026-11-05"), // a hike that took effect the day of the decision
        ("cb-boe", "policy:boe:2026-02-05"), // no change since 18 December: a hold
        ("cb-fed", "policy:fed:2026-10-28"), // a cut of the range from the day after
        ("cb-fed", "policy:fed:2026-12-09"), // the range held through the 10th
        ("cb-fed", "policy:fed:2026-12-16"), // the day after has no observation yet: not a hold
    ] {
        cand_points(p, src, key, "policy", &[]).await;
    }
    let r = detect(p, &NoEmbedder, &config::v1().unwrap())
        .await
        .unwrap();
    assert_eq!(
        (r.new_stories, r.scoreable, r.unscoreable),
        (5, 4, 1),
        "{r:?}"
    );
    let page = |input: Value| input["page"].clone();
    assert_eq!(
        page(scored_input(p, "policy:boe:2026-11-05").await),
        json!({"type": "policy", "change_bp": 25, "statement_change": 0.0,
               "holds_before": 0, "reversal": false})
    );
    assert_eq!(
        page(scored_input(p, "policy:boe:2026-02-05").await)["change_bp"],
        0
    );
    assert_eq!(
        page(scored_input(p, "policy:fed:2026-10-28").await),
        json!({"type": "policy", "change_bp": -25, "statement_change": 0.0,
               "holds_before": 0, "reversal": false})
    );
    assert_eq!(
        page(scored_input(p, "policy:fed:2026-12-09").await)["change_bp"],
        0
    );
}
