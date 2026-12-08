//! Fixer against a real database: a story's inputs load (points, history as of the story's vintage,
//! text blocks, entities, related pages), the brief builds from them, `save` writes the files and
//! the derived points once, and `news related` lists the page that shares the story's entity.

use super::fixture::Fixture;
use super::taster::{doc, source, t0};
use serde_json::Value;

#[tokio::test]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn brief_loads_builds_and_saves() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "fred", 1).await;
    // 30 months of a percent series; the latest month is the lowest since the first.
    let mut ids = Vec::new();
    for m in 0..30u32 {
        let (y, mo) = (2024 + i32::try_from(m / 12).unwrap(), m % 12 + 1);
        let start = chrono::NaiveDate::from_ymd_opt(y, mo, 1).unwrap();
        let end = start
            .checked_add_months(chrono::Months::new(1))
            .unwrap()
            .pred_opt()
            .unwrap();
        let value = if m == 29 {
            "2.0".to_owned()
        } else {
            format!("{}.{}", 2 + m % 3, m % 10)
        };
        let id = format!("dp_t{m:02}");
        sqlx::query(
            "insert into data_points (dp_id, context_key, series_key, concept, label, value_text, value, unit,
               period_label, period_start, period_end, period_type, vintage, snapshot_sha, locator, parser,
               retrieved_at)
             values ($1, '', 'fred:T', 'c', 'Test rate', $2, $2::numeric, 'Percent', $3, $4, $5, 'duration',
               $6, sha256('fred'::bytea), '{}'::jsonb, 'test@1', now())",
        )
        .bind(&id)
        .bind(&value)
        .bind(start.format("%B %Y").to_string())
        .bind(start)
        .bind(end)
        .bind(t0())
        .execute(p)
        .await
        .unwrap();
        ids.push(id);
    }
    let entity: i64 = sqlx::query_scalar(
        "insert into entities (kind, name) values ('country', 'United States') returning entity_id",
    )
    .fetch_one(p)
    .await
    .unwrap();
    let story = |key: &'static str| {
        sqlx::query_scalar::<_, i64>(
            "insert into stories (event_key, title, first_seen, last_seen, entity_ids)
             values ($1, 'Source headline', $2, $2, $3) returning story_id",
        )
        .bind(key)
        .bind(t0())
        .bind(vec![entity])
    };
    let s = story("macro:us.t:2026-06").fetch_one(p).await.unwrap();
    let other = story("macro:us.t:2026-05").fetch_one(p).await.unwrap();
    sqlx::query(
        "insert into pages (page_id, slug, story_id, page_type, version, status, published_at)
         values ('2026/06/us-t-may-2026', 'us-t-may-2026', $1, 'macro', 1, 'published', $2)",
    )
    .bind(other)
    .bind(t0())
    .execute(p)
    .await
    .unwrap();
    let d = doc(p, "fred", "The rate fell. Officials said “it fell”.", "t").await;
    sqlx::query(
        "insert into text_blocks (doc_id, block_no, kind, text) values
           ($1, 0, 'heading', 'Test release'), ($1, 1, 'paragraph', 'The rate fell. Officials said “it fell”.')",
    )
    .bind(d)
    .execute(p)
    .await
    .unwrap();
    sqlx::query(
        "insert into candidates (source_id, url, title, event_key, story_id, doc_ids, dp_count, dp_ids,
           page_type, page_type_by, categories, region, first_seen, status)
         values ('fred', 'https://x.test/t', 't', 'macro:us.t:2026-06', $1, $2, 1, $3, 'macro', 'rule',
           '{economy,inflation}', 'us', $4, 'grouped')",
    )
    .bind(s)
    .bind(vec![d])
    .bind(vec![ids[29].clone()])
    .bind(t0())
    .execute(p)
    .await
    .unwrap();

    let inputs = news_fixer::db::load(p, "macro:us.t:2026-06").await.unwrap();
    assert_eq!(inputs.story_id, s);
    assert_eq!(inputs.page_type, "macro-release");
    assert_eq!(inputs.points.len(), 1);
    assert_eq!(inputs.history.len(), 30);
    assert_eq!(inputs.documents[0].blocks.len(), 2);
    assert_eq!(
        inputs.related[0].title, "us-t-may-2026",
        "our slug, not the source's headline"
    );
    let built = news_fixer::brief(&inputs).unwrap();
    let b = &built.brief;
    assert_eq!(b.facts[0].reference, ids[29]);
    assert!(
        b.facts
            .iter()
            .any(|f| f.derived.as_deref() == Some("pp_change"))
    );
    assert!(b.context.iter().any(|c| c.rule.starts_with("series_")));
    assert!(!b.quotes.is_empty());

    let work = std::env::temp_dir().join(format!("news-fixer-{}", f.schema));
    let saved = news_fixer::db::save(p, &work, &built).await.unwrap();
    let again = news_fixer::db::save(p, &work, &built).await.unwrap();
    assert_eq!(saved, again);
    let written: Value = serde_json::from_slice(&std::fs::read(&saved.brief).unwrap()).unwrap();
    assert_eq!(written, serde_json::to_value(b).unwrap());
    let derived: i64 = sqlx::query_scalar("select count(*) from derived_points")
        .fetch_one(p)
        .await
        .unwrap();
    assert_eq!(derived as usize, built.refs.derived.len());
    assert!(saved.condense_job.is_none());
    std::fs::remove_dir_all(&work).unwrap();

    let related = news_fixer::db::related(p, &s.to_string()).await.unwrap();
    assert_eq!(related["items"][0]["id"], "2026/06/us-t-may-2026");
    assert_eq!(related["items"][0]["kind"], "page");
}

/// A policy decision's rate is read by date from its bank's rate series, not from story membership: the ECB's
/// deposit facility rate is data only (no candidate, no event key), so the statement's story has no point of it.
#[tokio::test]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_decision_brief_reads_its_banks_rate_by_date() {
    let f = Fixture::migrated().await;
    let p = &f.pool;
    source(p, "ecb", 1).await;
    source(p, "cb-ecb", 1).await;
    // Synthetic rows shaped like FM.DFR: each a new rate on the Wednesday it took effect.
    for (i, (day, v)) in [
        ("2026-06-17", "2.25"),
        ("2026-09-16", "2.5"),
        ("2026-12-16", "2.75"),
    ]
    .iter()
    .enumerate()
    {
        sqlx::query(
            "insert into data_points (dp_id, context_key, series_key, concept, label, value_text, value, unit,
               period_label, period_start, period_end, period_type, vintage, snapshot_sha, locator, parser,
               retrieved_at)
             values ($1, '', 'ecb:FM:B.U2.EUR.4F.KR.DFR.LEV', 'DFR', 'Deposit facility', $2, $2::numeric,
               'Percent per annum', $3, $3::date, $3::date, 'duration', $3::date + 1, sha256('ecb'::bytea),
               '{}'::jsonb, 'test@1', now())",
        )
        .bind(format!("dp_dfr{i}"))
        .bind(v)
        .bind(day)
        .execute(p)
        .await
        .unwrap();
    }
    // The September statement as stored before its lead was kept; October's with the lead the Stringer keeps.
    for (key, lead) in [
        ("policy:ecb:2026-09-10", None),
        (
            "policy:ecb:2026-10-29",
            Some(
                "The Governing Council today decided to keep the three key ECB interest rates unchanged.",
            ),
        ),
    ] {
        let s: i64 = sqlx::query_scalar(
            "insert into stories (event_key, title, first_seen, last_seen) values ($1, 'x', $2, $2)
             returning story_id",
        )
        .bind(key)
        .bind(t0())
        .fetch_one(p)
        .await
        .unwrap();
        sqlx::query(
            "insert into candidates (source_id, url, title, event_key, story_id, page_type, page_type_by,
               categories, region, first_seen, status, lead)
             values ('cb-ecb', 'https://x.test/' || $1, 'Monetary policy decisions', $1, $2, 'policy', 'rule',
               '{economy,monetary-policy}', 'eu', $3, 'grouped', $4)",
        )
        .bind(key)
        .bind(s)
        .bind(t0())
        .bind(lead)
        .execute(p)
        .await
        .unwrap();
    }

    // The move: the rate dated its Wednesday (the 16th), against the rate it replaced; never December's.
    let inputs = news_fixer::db::load(p, "policy:ecb:2026-09-10")
        .await
        .unwrap();
    assert_eq!(inputs.page_type, "policy-decision");
    // The bank's statements, read for a hold signal: the title where no lead was kept.
    assert_eq!(inputs.statements, ["Monetary policy decisions"]);
    assert_eq!(inputs.points.len(), 1);
    assert_eq!(inputs.points[0].dp_id, "dp_dfr1");
    let built = news_fixer::brief(&inputs).unwrap();
    let d: Vec<_> = built.refs.derived.values().collect();
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(
        (d[0].value.as_str(), &d[0].guard["comparison"]),
        ("0.25", &serde_json::json!("replaced"))
    );

    // The hold: the newest rate on or before 4 November is September's, and the statement's lead says it was
    // kept, so the change is a zero from that one row, recorded as a statement hold.
    let inputs = news_fixer::db::load(p, "policy:ecb:2026-10-29")
        .await
        .unwrap();
    assert_eq!(inputs.points[0].dp_id, "dp_dfr1");
    assert_eq!(inputs.statements.len(), 1);
    assert!(inputs.statements[0].contains("unchanged"));
    let built = news_fixer::brief(&inputs).unwrap();
    let d: Vec<_> = built.refs.derived.values().collect();
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].guard["hold_signal"], "statement");
    assert_eq!(d[0].inputs, ["dp_dfr1", "dp_dfr1"]);
}
