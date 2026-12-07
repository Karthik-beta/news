//! Edition step 4 and Flash's capture: score the open stories, select the Budget, and set the run's
//! Budget (`runs.budget`), which is what the G-tier check covers. Scoring and selection are
//! `news plan --run`'s (Nose and Desk); the revisions due now come from Rewrite.

use super::{db_err, step_err};
use chrono::{DurationRound, TimeDelta};
use news_chief::driver::{StepCx, StepError};
use news_core::{NewsError, NewsResult};
use news_nose::desk::{self, Candidate};
use news_nose::score::{self, StoryInput};
use news_nose::{huddle, store};
use news_rewrite::{find, plan as rplan};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MAX_TARGET: i64 = 1000;

/// The page a story's page will have: the page it already has, else the slug of its event key (the
/// brief's `slug_hint`), else `story-<id>` (as `inputs::write` names it).
pub async fn page_ids(db: &news_store::PgPool, stories: &[i64]) -> NewsResult<Vec<String>> {
    let rows: Vec<(i64, Option<String>, Option<String>)> = sqlx::query_as(
        "select s.story_id, s.event_key,
                (select p.page_id from pages p where p.story_id = s.story_id order by p.version desc limit 1)
           from stories s where s.story_id = any($1) order by s.story_id",
    )
    .bind(stories)
    .fetch_all(db)
    .await
    .map_err(news_store::map_err)?;
    Ok(rows
        .into_iter()
        .map(|(id, key, page)| {
            page.or_else(|| key.as_deref().and_then(news_fixer::build::slug))
                .unwrap_or_else(|| format!("story-{id}"))
        })
        .collect())
}

/// Score the open stories (only `only`, when given) at the run's start hour and store the plan. Returns
/// the planned story ids and Nose's summary.
pub async fn plan_run(
    cx: &StepCx,
    only: Option<&[i64]>,
    target: Option<i64>,
) -> NewsResult<(Vec<i64>, Value)> {
    let db = &cx.db;
    let cfg = huddle::current_config(db).await?;
    let info = store::run_info(db, cx.run_id)
        .await
        .map_err(news_store::map_err)?
        .ok_or_else(|| NewsError::not_found(format!("no run {}", cx.run_id)))?;
    let target = match target {
        Some(t) => t,
        None => match info.args.get("target").and_then(Value::as_i64) {
            Some(t) => t,
            None => news_standing::at(db, info.settings_version)
                .await?
                .int("run.target_pages"),
        },
    };
    let target = u32::try_from(target.min(MAX_TARGET))
        .ok()
        .filter(|t| *t > 0)
        .ok_or_else(|| NewsError::validation("the run plans no pages"))?;
    let as_of = info
        .started
        .duration_trunc(TimeDelta::hours(1))
        .map_err(|e| NewsError::internal(e.to_string()))?;
    let coverage = store::coverage(db, as_of)
        .await
        .map_err(news_store::map_err)?;
    let inputs = store::open_inputs(db).await.map_err(news_store::map_err)?;
    let mut scored = Vec::new();
    let mut warnings = Vec::new();
    for (story_id, v) in inputs {
        if only.is_some_and(|o| !o.contains(&story_id)) {
            continue;
        }
        match serde_json::from_value::<StoryInput>(v)
            .map_err(|e| e.to_string())
            .and_then(|input| {
                score::score(&input, as_of, &coverage, &cfg).map(|s| (story_id, input, s))
            }) {
            Ok(x) => scored.push(x),
            Err(e) => warnings.push(format!("story {story_id} not scored: {e}")),
        }
    }
    let cands: Vec<Candidate> = scored
        .iter()
        .map(|(id, input, s)| Candidate::new(*id, input, s))
        .collect();
    let plan = desk::select(&cands, target);
    let rows: Vec<(i64, &score::Score)> = scored.iter().map(|(id, _, s)| (*id, s)).collect();
    store::save(db, cx.run_id, as_of, &rows, &plan)
        .await
        .map_err(|e| match e {
            store::SaveError::Locked(m) => NewsError::precondition(m),
            store::SaveError::Db(e) => news_store::map_err(e),
        })?;
    let mut summary = desk::summary(&cx.run_id.to_string(), &plan);
    summary["warnings"] = json!(warnings);
    let skipped = skipped(db, only).await?;
    summary["note"] = skipped_note(&skipped).map_or(Value::Null, Value::from);
    summary["skipped"] = Value::Array(skipped);
    Ok((plan.picks.iter().map(|p| p.story_id).collect(), summary))
}

/// The keyed sources that carry a page type's data (label, variable): without their key the type has no
/// data points. A policy decision's rate is the bank's own series (the Bank of Canada's, the Bank of
/// England's), except the Fed's, which is FRED's target range.
fn keyed_sources(page_type: &str, source: Option<&str>) -> &'static [(&'static str, &'static str)] {
    match (page_type, source) {
        ("macro", _) => &[("FRED", "FRED_API_KEY"), ("BLS", "BLS_API_KEY")],
        ("policy", Some("cb-fed")) => &[("FRED", "FRED_API_KEY")],
        _ => &[],
    }
}

/// Why a story has no scoring input, in words. Structured stories (macro, policy, earnings, report)
/// score from data points, so theirs is "no data points yet", with the keys not set that would bring
/// them, or the bank with no rate series.
fn skip_reason(
    page_type: Option<&str>,
    source: Option<&str>,
    key_set: impl Fn(&str) -> bool,
) -> String {
    let Some(kind @ ("macro" | "policy" | "earnings" | "report")) = page_type else {
        return "no scoring input yet".to_owned();
    };
    let mut why = "no data points yet".to_owned();
    let missing: Vec<&str> = keyed_sources(kind, source)
        .iter()
        .filter(|(_, var)| !key_set(var))
        .map(|(label, _)| *label)
        .collect();
    match (&missing[..], kind, source) {
        ([], "policy", Some(s)) if !news_taster::input::RATE_SERIES.iter().any(|r| r.bank == s) => {
            why.push_str(&format!(" ({s} has no rate series source yet)"));
        }
        ([], ..) => {}
        ([k], ..) => why.push_str(&format!(" ({k} key not set)")),
        (ks, ..) => why.push_str(&format!(" ({} keys not set)", ks.join(" and "))),
    }
    why
}

/// The open stories with no scoring input (only `only`, when given), grouped by reason:
/// `[{reason, count, example}]`, `example` the first story's event key (else `story-<id>`).
pub async fn skipped(db: &news_store::PgPool, only: Option<&[i64]>) -> NewsResult<Vec<Value>> {
    // (story id, event key, best member's page type, its source)
    type Row = (i64, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Row> = sqlx::query_as(
        "select s.story_id, s.event_key, c.page_type, c.source_id
           from stories s
           left join lateral (select c.page_type, c.source_id from candidates c join sources x using (source_id)
                               where c.story_id = s.story_id order by x.source_tier, c.cand_id limit 1) c on true
          where s.status = 'open' and s.score_input is null and ($1::bigint[] is null or s.story_id = any($1))
          order by s.story_id",
    )
    .bind(only)
    .fetch_all(db)
    .await
    .map_err(news_store::map_err)?;
    let key_set = |var: &str| news_core::secrets::source_key(var).is_some();
    let mut groups: Vec<(String, i64, String)> = Vec::new();
    for (id, key, page_type, source) in rows {
        let reason = skip_reason(page_type.as_deref(), source.as_deref(), key_set);
        match groups.iter_mut().find(|g| g.0 == reason) {
            Some(g) => g.1 += 1,
            None => groups.push((reason, 1, key.unwrap_or_else(|| format!("story-{id}")))),
        }
    }
    Ok(groups
        .into_iter()
        .map(|(reason, count, example)| json!({"reason": reason, "count": count, "example": example}))
        .collect())
}

/// The skipped stories as one sentence per reason ("9 stories skipped: no data points yet (FRED key
/// not set)"); `None` when nothing was skipped.
pub fn skipped_note(skipped: &[Value]) -> Option<String> {
    let parts: Vec<String> = skipped
        .iter()
        .map(|g| {
            let n = g["count"].as_i64().unwrap_or(0);
            let noun = if n == 1 { "story" } else { "stories" };
            format!(
                "{n} {noun} skipped: {}",
                g["reason"].as_str().unwrap_or("not scored")
            )
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// Set the run's Budget: the pages this run may publish (new pages, and the revisions planned).
pub async fn set_budget(cx: &StepCx, items: &[String], extra: Value) -> Result<(), StepError> {
    let mut budget = json!({"items": items});
    if let (Some(b), Some(e)) = (budget.as_object_mut(), extra.as_object()) {
        b.extend(e.clone());
    }
    sqlx::query("update runs set budget = $2 where run_id = $1")
        .bind(cx.run_id)
        .bind(budget)
        .execute(&cx.db)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Edition step 4: the plan, the revisions due now (up to the `bulk` threshold), and the Budget.
pub async fn edition(cx: &StepCx) -> Result<Value, StepError> {
    let (stories, summary) = plan_run(cx, None, None).await.map_err(step_err)?;
    revisions_into_budget(cx, stories, summary).await
}

/// Add the revisions due now to a plan and set the Budget.
pub async fn revisions_into_budget(
    cx: &StepCx,
    stories: Vec<i64>,
    summary: Value,
) -> Result<Value, StepError> {
    let found = find::find(&cx.db, None).await.map_err(step_err)?;
    let (planned, deferred) = rplan::budget(rplan::plan(found));
    let mut items = page_ids(&cx.db, &stories).await.map_err(step_err)?;
    let revise: Vec<String> = planned
        .iter()
        .filter(|p| p.by_code())
        .map(|p| p.change.page_id.clone())
        .collect();
    let update: Vec<String> = planned
        .iter()
        .filter(|p| !p.by_code())
        .map(|p| p.change.page_id.clone())
        .collect();
    let all: BTreeSet<String> = items
        .drain(..)
        .chain(revise.iter().cloned())
        .chain(update.iter().cloned())
        .collect();
    let items: Vec<String> = all.into_iter().collect();
    set_budget(cx, &items, json!({"revise": revise, "update": update})).await?;
    Ok(json!({
        "plan": summary, "stories": stories, "revise": revise, "update": update, "deferred_revisions": deferred,
        "note": summary["note"],
        "wrap": {"planned": stories.len(), "revisions_planned": revise.len() + update.len(),
                 "revisions_deferred": deferred},
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_story_with_no_input_is_skipped_with_its_reason_in_words() {
        let none = |_: &str| false;
        assert_eq!(
            skip_reason(Some("macro"), Some("fred"), none),
            "no data points yet (FRED and BLS keys not set)"
        );
        assert_eq!(
            skip_reason(Some("macro"), Some("fred"), |v: &str| v == "BLS_API_KEY"),
            "no data points yet (FRED key not set)"
        );
        assert_eq!(
            skip_reason(Some("macro"), None, |_: &str| true),
            "no data points yet"
        );
        // The Fed's rate is FRED's target range: the key helps. The Bank of Canada's and the Bank of
        // England's are their own series (no key); a bank with no series has that as its reason.
        assert_eq!(
            skip_reason(Some("policy"), Some("cb-fed"), none),
            "no data points yet (FRED key not set)"
        );
        assert_eq!(
            skip_reason(Some("policy"), Some("cb-fed"), |_: &str| true),
            "no data points yet"
        );
        for bank in ["cb-boc", "cb-boe", "cb-ecb"] {
            assert_eq!(
                skip_reason(Some("policy"), Some(bank), none),
                "no data points yet"
            );
        }
        assert_eq!(
            skip_reason(Some("policy"), Some("cb-rba"), none),
            "no data points yet (cb-rba has no rate series source yet)"
        );
        assert_eq!(
            skip_reason(Some("news"), Some("wire"), none),
            "no scoring input yet"
        );
    }

    #[test]
    fn the_note_counts_each_reason() {
        assert_eq!(skipped_note(&[]), None);
        let s = [
            json!({"reason": "no data points yet (FRED key not set)", "count": 9, "example": "policy:fed:2026-10-28"}),
            json!({"reason": "no scoring input yet", "count": 1, "example": "story-4"}),
        ];
        assert_eq!(
            skipped_note(&s).as_deref(),
            Some(
                "9 stories skipped: no data points yet (FRED key not set); 1 story skipped: no scoring input yet"
            )
        );
    }
}
