//! Salvage (Bureau §8.8): the dead list, replayed. Karthik starts it from Board with an optional
//! `class` and `since`.
//!
//! 1. `dead`: the dead jobs in scope (discarded, or cancelled after a failure), grouped by class and
//!    message fingerprint, sorted into what code retries, what is re-validated, and what is left with a
//!    suggested owner. A job of a run that is still live is that run's, and a job whose key a later
//!    job completed is superseded (for a page job, a later completed A1 or A2 of its story): neither
//!    is touched.
//! 2. `requeue_review`: more than [`REQUEUE_LIMIT`] code retries stop for the `requeue` approval.
//! 3. `retry`: `transient` and `rate_limited` code jobs, and ingest jobs (`doc.fetch`, `doc.parse`)
//!    that failed parsing, re-run as they are. Each dead job moves into this run's step
//!    ([`queue::retry_in_run`]), so the claim takes it and the step waits for it; a job that fails
//!    again stays on the dead list, now under this run. Ledger conflicts (a stored number the parser
//!    would now read differently, never overwritten) are counted and listed for Karthik.
//! 4. `revalidate`: every dead page-writing job (A1 `ai.write`, A2 `ai.repair`) has the outputs Ghost
//!    kept (`ai_calls.output_file`) checked again by the current validators, newest first, with no
//!    call; the first that passes is stored and the job is completed. The rest need a new call.
//! 5. `reexecute_review`: the `reexecute` approval for those, with the count and estimated tokens.
//!    Nothing to re-execute skips it, and the start then covers publishing the re-validated pages.
//! 6. `rerun`: the approved jobs re-run under this run, with the page type's current prefix.
//! 7. `publish`: each story with a stored Copy is rendered, checked and registered (no A2 repair: no
//!    tokens beyond the approval), then staged under its own G-tier check and sent.
//!
//! Direction-flip updates and Audit's calls are left: the next Followup or Audit makes them afresh.
//! Succeeded work is never re-run. Every step re-entered after a restart finds its own earlier work.

use super::pipeline::{self, Rendered, fail};
use super::{Ctx, Unset, db_err, plan, step_err};
use news_chief::BoxFut;
use news_chief::driver::{Handlers, StepCx, StepError, StepHandler, StepOutcome};
use news_chief::gates::{self, GRequest, GateOpen};
use news_chief::presets::GCommand;
use news_core::job::ErrorClass;
use news_dispatch::queue;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// Above this many jobs a requeue needs the `requeue` approval (and `news jobs retry --class` is not a
/// terminal command).
pub const REQUEUE_LIMIT: usize = 50;

#[derive(Clone, Copy)]
enum Step {
    Dead,
    RequeueReview,
    Retry,
    Revalidate,
    ReexecuteReview,
    Rerun,
    Publish,
}

const STEPS: [(&str, Step); 7] = [
    ("salvage.dead", Step::Dead),
    ("salvage.requeue_review", Step::RequeueReview),
    ("salvage.retry", Step::Retry),
    ("salvage.revalidate", Step::Revalidate),
    ("salvage.reexecute_review", Step::ReexecuteReview),
    ("salvage.rerun", Step::Rerun),
    ("salvage.publish", Step::Publish),
];

struct Salvage(Step, Option<Arc<Ctx>>);

pub fn register(h: Handlers, ctx: Arc<Ctx>) -> Handlers {
    STEPS.into_iter().fold(h, |h, (name, step)| {
        h.with(name, Arc::new(Salvage(step, Some(ctx.clone()))))
    })
}

/// Without a repository root the steps that read the work folder say why they cannot.
pub(super) fn register_unset(h: Handlers, unset: Arc<Unset>) -> Handlers {
    STEPS.into_iter().fold(h, |h, (name, step)| match step {
        Step::Revalidate | Step::Rerun | Step::Publish => h.with(name, unset.clone()),
        _ => h.with(name, Arc::new(Salvage(step, None))),
    })
}

impl StepHandler for Salvage {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let ctx = || {
                self.1
                    .as_deref()
                    .ok_or_else(|| fail(ErrorClass::InvalidData, "the repository root is not set"))
            };
            match self.0 {
                Step::Dead => dead(cx).await,
                Step::RequeueReview => Ok(requeue_review(cx)),
                Step::Retry => retry(cx).await,
                Step::Revalidate => revalidate(ctx()?, cx).await,
                Step::ReexecuteReview => reexecute_review(cx).await,
                Step::Rerun => rerun(ctx()?, cx).await,
                Step::Publish => publish(ctx()?, cx).await,
            }
        })
    }
}

// ---- sorting the dead list ---------------------------------------------------------------------------

/// What Salvage does with one dead job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Re-run as it is (code, no tokens).
    Retry,
    /// Re-validate its kept outputs, then re-execute with approval.
    Revalidate,
    /// Not touched; listed with the suggested owner.
    Left(&'static str),
}

/// A page-writing call: A1 for a new page or A2's repair, naming its story. Direction-flip updates and
/// Audit's calls are not: the next Followup or Audit makes them afresh.
pub fn page_job(kind: &str, args: &Value) -> bool {
    match kind {
        "ai.write" => args["step"] == "A1" && args["mode"] != "update" && args["audit"] != true,
        "ai.repair" => args["step"] == "A2" && args["audit"] != true,
        _ => false,
    }
}

/// Who should look at a job that is still failing: a parser bug, a prompt, the source, or the code.
pub fn owner(kind: &str, class: &str) -> &'static str {
    match (kind.starts_with("ai."), class) {
        (_, "bug") => "code",
        (true, _) => "prompt",
        (false, "upstream_changed" | "invalid_data") if kind.starts_with("doc.") => "parser",
        (false, "transient" | "rate_limited" | "licence_blocked" | "upstream_changed") => "source",
        _ => "code",
    }
}

/// Sort one dead job.
pub fn plan_for(kind: &str, class: &str, args: &Value) -> Plan {
    if kind.starts_with("ai.") {
        return if page_job(kind, args) {
            Plan::Revalidate
        } else if args["mode"] == "update" {
            Plan::Left("Followup")
        } else if args["audit"] == true {
            Plan::Left("Audit")
        } else {
            Plan::Left(owner(kind, class))
        };
    }
    match class {
        "transient" | "rate_limited" | "ai_usage_limit" => Plan::Retry,
        // A parse failure: after a parser fix the same job stores the points (Wire keeps the vintage).
        "upstream_changed" | "invalid_data" if matches!(kind, "doc.fetch" | "doc.parse") => {
            Plan::Retry
        }
        _ => Plan::Left(owner(kind, class)),
    }
}

/// The story a page job writes.
fn story_of(args: &Value, item_ref: Option<&str>) -> Option<i64> {
    match &args["story"] {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_i64(),
        _ => item_ref?.parse().ok(),
    }
}

#[derive(sqlx::FromRow)]
struct DeadRow {
    job_id: i64,
    kind: String,
    error_class: String,
    args: Value,
    fingerprint: String,
    superseded: bool,
}

/// Step 1.
async fn dead(cx: &StepCx) -> Result<StepOutcome, StepError> {
    let class = cx.args["class"].as_str().filter(|c| !c.is_empty());
    if let Some(c) = class {
        c.parse::<ErrorClass>()
            .map_err(|e| fail(ErrorClass::InvalidData, e))?;
    }
    let rows: Vec<DeadRow> = sqlx::query_as(
        "select j.job_id, j.kind, coalesce(j.error_class, j.errors -> 0 ->> 'class', 'unknown') as error_class,
                j.args,
                left(regexp_replace(lower(coalesce(j.errors -> 0 ->> 'message', '')), '[0-9]+', '#', 'g'), 120)
                  as fingerprint,
                -- A page job (A1 `write:`, A2 `repair:`) is superseded by any later completed one of its story.
                case when j.kind in ('ai.write', 'ai.repair') and j.item_ref is not null
                  then exists (select 1 from jobs l where l.kind in ('ai.write', 'ai.repair')
                                 and l.item_ref = j.item_ref and l.job_id > j.job_id and l.state = 'completed')
                  else exists (select 1 from jobs l where l.unique_key = j.unique_key and l.job_id > j.job_id
                                 and l.state = 'completed')
                end as superseded
           from jobs j
          -- Dead: discarded, or cancelled after a failure (a re-run Salvage moved in, then cancelled).
          where (j.state = 'discarded' or (j.state = 'cancelled' and jsonb_array_length(j.errors) > 0))
            and ($1::text is null or coalesce(j.error_class, j.errors -> 0 ->> 'class') = $1)
            and ($2::text is null or j.finished_at >= $2::text::date)
            and not exists (select 1 from runs r where r.run_id = j.run_id
                              and r.status not in ('succeeded', 'failed', 'cancelled', 'skipped'))
          order by j.job_id",
    )
    .bind(class)
    .bind(cx.args["since"].as_str().filter(|s| !s.is_empty()))
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?;
    let mut groups: BTreeMap<(String, String), Vec<i64>> = BTreeMap::new();
    let (mut retry, mut revalidate, mut left) = (Vec::new(), Vec::new(), Vec::new());
    for r in &rows {
        groups
            .entry((r.error_class.clone(), r.fingerprint.clone()))
            .or_default()
            .push(r.job_id);
        if r.superseded {
            left.push(
                json!({"job_id": r.job_id, "kind": r.kind, "class": r.error_class,
                             "owner": "none", "why": "a later job with the same key (or story) succeeded"}),
            );
            continue;
        }
        match plan_for(&r.kind, &r.error_class, &r.args) {
            Plan::Retry => retry.push(r.job_id),
            Plan::Revalidate => revalidate.push(r.job_id),
            Plan::Left(o) => left.push(
                json!({"job_id": r.job_id, "kind": r.kind, "class": r.error_class, "owner": o}),
            ),
        }
    }
    let mut groups: Vec<Value> = groups
        .into_iter()
        .map(|((class, fp), ids)| {
            json!({"error_class": class, "fingerprint": fp, "count": ids.len(),
                   "job_ids": ids.iter().take(5).collect::<Vec<_>>()})
        })
        .collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g["count"].as_u64().unwrap_or(0)));
    Ok(StepOutcome::Done(json!({
        "groups": groups, "retry": retry, "revalidate": revalidate, "left": left,
        "text": format!("{} dead jobs: {} to retry, {} to re-validate, {} left",
                        rows.len(), retry.len(), revalidate.len(), left.len()),
        "wrap": {"dead_found": rows.len(), "still_failing": left.len()},
    })))
}

/// Job ids an earlier step listed under `key`.
fn listed(cx: &StepCx, step: &str, key: &str) -> Vec<i64> {
    cx.outputs
        .get(step)
        .map_or_else(Vec::new, |o| pipeline::ids(&o[key]))
}

/// Whether Board rejected the approval step `step`.
fn rejected(cx: &StepCx, step: &str) -> bool {
    cx.outputs
        .get(step)
        .and_then(|r| r["decisions"].as_array())
        .is_some_and(|d| d.iter().any(|x| x["decision"] == "rejected"))
}

// ---- code retries -----------------------------------------------------------------------------------

/// The `requeue` gate: the approval covers exactly the jobs listed.
pub fn requeue_gate(ids: &[i64], groups: &Value) -> GateOpen {
    let n = ids.len();
    GateOpen {
        gate: "requeue".into(),
        subject: json!({"items": ids, "groups": groups}),
        summary: json!({"text": format!("{n} dead jobs to requeue (more than {REQUEUE_LIMIT} needs approval)"),
                        "jobs": n}),
        preview: None,
        whole_subject: false,
    }
}

/// Step 2.
fn requeue_review(cx: &StepCx) -> StepOutcome {
    let ids = listed(cx, "dead", "retry");
    if ids.len() <= REQUEUE_LIMIT {
        return StepOutcome::Skip(format!(
            "{} jobs to requeue, within the {REQUEUE_LIMIT}-job limit: the start authorises it",
            ids.len()
        ));
    }
    let groups = cx
        .outputs
        .get("dead")
        .map_or(Value::Null, |d| d["groups"].clone());
    StepOutcome::OpenGates(vec![requeue_gate(&ids, &groups)])
}

/// Move each listed job into this run's step; `true` while any of the step's jobs is live. Above the
/// limit each move is checked against the `requeue` approval (G tier), in the same transaction.
async fn adopt(
    cx: &StepCx,
    ids: &[i64],
    gated: bool,
    args: impl Fn(i64) -> Option<Value>,
) -> Result<bool, StepError> {
    for &id in ids {
        let new_args = args(id);
        let mut tx = cx.db.begin().await.map_err(db_err)?;
        if gated {
            let item = id.to_string();
            let mut auth = gates::authorize(
                &mut tx,
                GRequest {
                    run_id: cx.run_id,
                    step_seq: cx.seq,
                    command: GCommand::JobsRetryBulk,
                    item: Some(&item),
                },
            )
            .await
            .map_err(step_err)?;
            queue::retry_in_run(auth.conn(), id, cx.run_id, cx.seq, new_args.as_ref())
                .await
                .map_err(step_err)?;
        } else {
            queue::retry_in_run(&mut tx, id, cx.run_id, cx.seq, new_args.as_ref())
                .await
                .map_err(step_err)?;
        }
        tx.commit().await.map_err(db_err)?;
    }
    let live: i64 = sqlx::query_scalar(
        "select count(*) from jobs where run_id = $1 and step_seq = $2
            and state in ('available', 'scheduled', 'running', 'retryable', 'snoozed')",
    )
    .bind(cx.run_id)
    .bind(cx.seq)
    .fetch_one(&cx.db)
    .await
    .map_err(db_err)?;
    Ok(live > 0)
}

#[derive(sqlx::FromRow)]
struct Outcome {
    job_id: i64,
    kind: String,
    state: String,
    error_class: Option<String>,
    args: Value,
    item_ref: Option<String>,
    result: Option<Value>,
}

/// What became of the listed jobs: those this step re-ran, by state, and those it could not take
/// (re-run elsewhere meanwhile, or a live job holds the key).
async fn outcomes(cx: &StepCx, ids: &[i64]) -> Result<(Vec<Outcome>, Vec<i64>), StepError> {
    let rows: Vec<Outcome> = sqlx::query_as(
        "select job_id, kind, state, error_class, args, item_ref, result from jobs
          where job_id = any($1) order by job_id",
    )
    .bind(ids)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?;
    let mine: BTreeSet<i64> = sqlx::query_scalar(
        "select job_id from jobs where job_id = any($1) and run_id = $2 and step_seq = $3",
    )
    .bind(ids)
    .bind(cx.run_id)
    .bind(cx.seq)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?
    .into_iter()
    .collect();
    let (ran, skipped): (Vec<Outcome>, Vec<Outcome>) =
        rows.into_iter().partition(|r| mine.contains(&r.job_id));
    Ok((ran, skipped.iter().map(|r| r.job_id).collect()))
}

fn failed(rows: &[Outcome]) -> Vec<Value> {
    rows.iter()
        .filter(|r| r.state != "completed")
        .map(|r| {
            let class = r.error_class.as_deref().unwrap_or("cancelled");
            json!({"job_id": r.job_id, "kind": r.kind, "class": class, "owner": owner(&r.kind, class)})
        })
        .collect()
}

/// Step 3.
async fn retry(cx: &StepCx) -> Result<StepOutcome, StepError> {
    if rejected(cx, "requeue_review") {
        return Ok(StepOutcome::Skip(
            "the requeue was rejected in Board; no job is re-run".into(),
        ));
    }
    let ids = listed(cx, "dead", "retry");
    if ids.is_empty() {
        return Ok(StepOutcome::Skip("no dead code job to retry".into()));
    }
    if adopt(cx, &ids, ids.len() > REQUEUE_LIMIT, |_| None).await? {
        return Ok(StepOutcome::Wait);
    }
    let (ran, skipped) = outcomes(cx, &ids).await?;
    let ok = ran.iter().filter(|r| r.state == "completed").count();
    let failed = failed(&ran);
    // A re-parse that would change a stored number: the Ledger kept the stored one.
    let conflicts: Vec<Value> = ran
        .iter()
        .filter_map(|r| {
            let n = r.result.as_ref()?["stored"]["conflicts"].as_u64()?;
            (n > 0).then(|| {
                json!({"job_id": r.job_id, "kind": r.kind, "conflicts": n,
                                   "source_id": r.args["source_id"], "key": r.args["item"]["key"]})
            })
        })
        .collect();
    let n_conflicts: u64 = conflicts
        .iter()
        .filter_map(|c| c["conflicts"].as_u64())
        .sum();
    let mut text = format!(
        "{} re-run: {ok} succeeded, {} still failing",
        ran.len(),
        failed.len()
    );
    if n_conflicts > 0 {
        text.push_str(&format!(
            "; {n_conflicts} stored numbers would change under the current parser and were kept \
             (check the conflicts listed)"
        ));
    }
    Ok(StepOutcome::Done(json!({
        "succeeded": ok, "failed": failed, "skipped": skipped, "conflicts": conflicts, "text": text,
        "wrap": {"retried": ran.len(), "retry_succeeded": ok, "still_failing": failed.len(),
                 "ledger_conflicts": n_conflicts},
    })))
}

// ---- AI outputs ----------------------------------------------------------------------------------

/// Step 4: the kept outputs of each dead page job, newest first, through the current validators.
async fn revalidate(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    let ids = listed(cx, "dead", "revalidate");
    let (mut accepted, mut rerun, mut left) = (Vec::new(), Vec::new(), Vec::new());
    let mut stories = BTreeSet::new();
    let mut rerun_stories: BTreeMap<i64, i64> = BTreeMap::new();
    let w = pipeline::work(ctx);
    for id in ids {
        let row: Option<Outcome> = sqlx::query_as(
            "select job_id, kind, state, error_class, args, item_ref, result from jobs where job_id = $1",
        )
        .bind(id)
        .fetch_optional(&cx.db)
        .await
        .map_err(db_err)?;
        let Some(row) = row else { continue };
        let Some(story) = story_of(&row.args, row.item_ref.as_deref()) else {
            left.push(
                json!({"job_id": id, "kind": row.kind, "owner": "code", "why": "names no story"}),
            );
            continue;
        };
        let mine = row
            .result
            .as_ref()
            .is_some_and(|r| r["salvaged_by"] == cx.short_id.as_str());
        if row.state == "completed" && mine {
            // An earlier entry of this step accepted it.
            stories.insert(story);
            accepted.push(json!({"job_id": id, "story": story}));
            continue;
        }
        if !matches!(row.state.as_str(), "discarded" | "cancelled") {
            continue; // re-run elsewhere meanwhile
        }
        // A newer job already stored this story's Copy: an older output must not replace it.
        if news_proof::work::load(&w, &story.to_string())
            .is_ok_and(|c| c.job.is_some_and(|j| j > id))
        {
            left.push(json!({"job_id": id, "kind": row.kind, "owner": "none",
                             "why": "a newer job stored this story's Copy"}));
            continue;
        }
        match first_valid(ctx, cx, &row).await? {
            Some(result) => {
                sqlx::query(
                    "update jobs set state = 'completed', finished_at = now(), error_class = null, result = $2
                      where job_id = $1 and state in ('discarded', 'cancelled')",
                )
                .bind(id)
                .bind(&result)
                .execute(&cx.db)
                .await
                .map_err(db_err)?;
                stories.insert(story);
                accepted.push(json!({"job_id": id, "story": story, "output": result["output"]}));
            }
            None => {
                rerun_stories.insert(id, story);
                rerun.push(id);
            }
        }
    }
    // A story whose Copy passed now needs no new call; otherwise one call per story, its newest job.
    let mut seen = BTreeSet::new();
    rerun.sort_unstable_by(|a, b| b.cmp(a));
    rerun.retain(|id| !stories.contains(&rerun_stories[id]) && seen.insert(rerun_stories[id]));
    let rerun_s: BTreeSet<i64> = rerun.iter().map(|id| rerun_stories[id]).collect();
    let all: Vec<i64> = stories.iter().chain(rerun_s.iter()).copied().collect();
    let pages = plan::page_ids(&cx.db, &all).await.map_err(step_err)?;
    // The Budget the start's cover checks when nothing needs re-executing.
    plan::set_budget(cx, &pages, json!({})).await?;
    Ok(StepOutcome::Done(json!({
        "accepted": accepted, "stories": stories, "rerun": rerun, "rerun_stories": rerun_s,
        "left": left,
        "text": format!("{} outputs pass the current validators; {} jobs need a new call",
                        accepted.len(), rerun.len()),
        "wrap": {"revalidated": accepted.len(), "still_failing": left.len()},
    })))
}

/// The job's result when one of its kept outputs passes now, newest first; `None` when none does.
async fn first_valid(ctx: &Ctx, cx: &StepCx, row: &Outcome) -> Result<Option<Value>, StepError> {
    let files: Vec<String> = sqlx::query_scalar(
        "select output_file from ai_calls where job_id = $1 and output_file is not null
          order by at desc, call_id desc",
    )
    .bind(row.job_id)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?;
    for f in files {
        let file = Path::new(&f);
        if !file.is_file() {
            continue;
        }
        match ctx.tools.accept(&cx.db, &ctx.root, row.job_id, file).await {
            Ok(v) if v.valid => {
                let step = row.args["step"]
                    .as_str()
                    .or_else(|| news_ghost::default_step(&row.kind))
                    .unwrap_or_default();
                return Ok(Some(json!({
                    "step": step, "valid": true, "stored": v.stored, "output": f, "tokens": 0,
                    "revalidated": true, "salvaged_by": cx.short_id,
                })));
            }
            Ok(_) => {}
            Err(e) if e.class == ErrorClass::Transient => return Err(StepError::Retry(e.message)),
            Err(e) => return Err(fail(e.class, e.message)),
        }
    }
    Ok(None)
}

/// The `reexecute` gate: the approval covers the pages listed (re-validated and re-executed alike).
pub fn reexecute_gate(pages: &Value, jobs: &[i64], tokens: i64) -> GateOpen {
    let (n, m) = (jobs.len(), pages.as_array().map_or(0, Vec::len));
    GateOpen {
        gate: "reexecute".into(),
        subject: json!({"items": pages, "jobs": jobs}),
        summary: json!({
            "text": format!("Re-execute {n} AI jobs (about {tokens} tokens), then render, check and publish up to {m} pages"),
            "jobs": n, "estimated_tokens": tokens, "pages": m,
        }),
        preview: None,
        whole_subject: false,
    }
}

/// Step 5.
async fn reexecute_review(cx: &StepCx) -> Result<StepOutcome, StepError> {
    let jobs = listed(cx, "revalidate", "rerun");
    if jobs.is_empty() {
        return Ok(StepOutcome::Skip(
            "nothing to re-execute: the start authorises publishing the re-validated pages".into(),
        ));
    }
    // shortcut: the estimate is the mean of past page calls; use the jobs' own calls once Board wants more.
    let mean: i64 = sqlx::query_scalar(
        "select coalesce(round(avg(tokens)), 0)::bigint from ai_calls where step in ('A1', 'A2') and tokens > 0",
    )
    .fetch_one(&cx.db)
    .await
    .map_err(db_err)?;
    let tokens = mean.saturating_mul(i64::try_from(jobs.len()).unwrap_or(i64::MAX));
    let pages = cx.budget.get("items").cloned().unwrap_or_else(|| json!([]));
    Ok(StepOutcome::OpenGates(vec![reexecute_gate(
        &pages, &jobs, tokens,
    )]))
}

/// Step 6: the approved jobs, each with its page type's current prefix.
async fn rerun(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    if rejected(cx, "reexecute_review") {
        return Ok(StepOutcome::Skip(
            "the re-execution was rejected in Board; no call is made".into(),
        ));
    }
    let ids = listed(cx, "revalidate", "rerun");
    if ids.is_empty() {
        return Ok(StepOutcome::Skip("nothing to re-execute".into()));
    }
    let args: BTreeMap<i64, Value> = sqlx::query_as::<_, (i64, Value)>(
        "select job_id, args from jobs where job_id = any($1) and state in ('discarded', 'cancelled')",
    )
    .bind(&ids)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?
    .into_iter()
    .collect();
    let mut fresh = BTreeMap::new();
    for (id, a) in args {
        fresh.insert(id, with_prefix(ctx, a)?);
    }
    if adopt(cx, &ids, false, |id| fresh.get(&id).cloned()).await? {
        return Ok(StepOutcome::Wait);
    }
    let (ran, skipped) = outcomes(cx, &ids).await?;
    let ok: BTreeSet<i64> = ran
        .iter()
        .filter(|r| r.state == "completed")
        .filter_map(|r| story_of(&r.args, r.item_ref.as_deref()))
        .collect();
    let failed = failed(&ran);
    Ok(StepOutcome::Done(json!({
        "stories": ok, "failed": failed, "skipped": skipped,
        "wrap": {"reexecuted": ran.len(), "reexecute_succeeded": ok.len(), "still_failing": failed.len()},
    })))
}

/// The job's arguments with the prefix for its story's page type as it is now, so a fixed prompt is
/// used. A story with no readable brief keeps its arguments (Ghost then says what is missing).
fn with_prefix(ctx: &Ctx, mut args: Value) -> Result<Value, StepError> {
    let Some(input) = args["input"].as_str() else {
        return Ok(args);
    };
    let brief = news_proof::work::read_json(&ctx.root.join(input)).ok();
    let page_type = brief
        .as_ref()
        .and_then(|b| {
            b["item"]["page_type"]
                .as_str()
                .or(b["brief"]["item"]["page_type"].as_str())
        })
        .map(str::to_owned);
    if let Some(t) = page_type {
        args["prefix"] = json!(pipeline::prefix(&ctx.root, &t)?);
    }
    Ok(args)
}

// ---- publish ----------------------------------------------------------------------------------------

/// Step 7.
async fn publish(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    if rejected(cx, "reexecute_review") {
        return Ok(StepOutcome::Skip(
            "the re-execution was rejected in Board; nothing is published".into(),
        ));
    }
    let mut stories = listed(cx, "revalidate", "stories");
    stories.extend(listed(cx, "rerun", "stories"));
    stories.sort_unstable();
    stories.dedup();
    if stories.is_empty() {
        return Ok(StepOutcome::Skip("no stored Copy to publish".into()));
    }
    let w = pipeline::work(ctx);
    let (mut ok, mut dead) = (Vec::new(), Vec::new());
    for &s in &stories {
        if pipeline::registered(cx, &w, &s.to_string())
            .await?
            .is_some()
        {
            ok.push(s);
            continue;
        }
        match pipeline::render_one(cx, ctx, s).await? {
            Rendered::Registered(_) => ok.push(s),
            Rendered::Failed(f) => dead.push(json!({"story": s, "owner": "prompt", "failures": f})),
            Rendered::Broken(why) => dead.push(json!({"story": s, "owner": "code", "error": why})),
        }
    }
    let (staged, sent, dead_rows) = pipeline::publish(cx, ctx, &ok, None).await?;
    Ok(StepOutcome::Done(json!({
        "staged": staged, "sent": sent, "dead": dead,
        "wrap": {"published": sent, "still_failing": dead.len() + dead_rows as usize},
    })))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dead_jobs_are_sorted_into_retry_revalidate_and_left_with_an_owner() {
        let none = json!({});
        assert_eq!(plan_for("source.discover", "transient", &none), Plan::Retry);
        assert_eq!(plan_for("doc.fetch", "rate_limited", &none), Plan::Retry);
        // A parse failure is re-run: a parser fix makes it pass.
        assert_eq!(
            plan_for("doc.fetch", "upstream_changed", &none),
            Plan::Retry
        );
        assert_eq!(plan_for("doc.parse", "invalid_data", &none), Plan::Retry);
        assert_eq!(
            plan_for("story.detect", "invalid_data", &none),
            Plan::Left("code")
        );
        assert_eq!(
            plan_for("doc.fetch", "licence_blocked", &none),
            Plan::Left("source")
        );
        assert_eq!(plan_for("doc.fetch", "bug", &none), Plan::Left("code"));
        // Page calls are re-validated first, whatever their class; AI is never retried by code.
        let a1 = json!({"step": "A1", "story": "81234"});
        assert_eq!(
            plan_for("ai.write", "ai_invalid_output", &a1),
            Plan::Revalidate
        );
        assert_eq!(plan_for("ai.write", "transient", &a1), Plan::Revalidate);
        let a2 = json!({"step": "A2", "story": "81234"});
        assert_eq!(plan_for("ai.repair", "check_failed", &a2), Plan::Revalidate);
        // Frontpage's A8 is an `ai.write` too, but no page.
        assert_eq!(
            plan_for("ai.write", "ai_invalid_output", &json!({"step": "A8"})),
            Plan::Left("prompt")
        );
        let flip = json!({"mode": "update", "story": "81234"});
        assert_eq!(
            plan_for("ai.write", "ai_invalid_output", &flip),
            Plan::Left("Followup")
        );
        let audit = json!({"audit": true});
        assert_eq!(
            plan_for("ai.write", "ai_invalid_output", &audit),
            Plan::Left("Audit")
        );
        assert_eq!(
            plan_for("ai.spotcheck", "transient", &none),
            Plan::Left("prompt")
        );
        assert_eq!(owner("ai.write", "bug"), "code");
    }

    #[test]
    fn a_page_jobs_story_comes_from_its_arguments_or_its_item() {
        assert_eq!(story_of(&json!({"story": "12"}), None), Some(12));
        assert_eq!(story_of(&json!({"story": 13}), None), Some(13));
        assert_eq!(story_of(&json!({}), Some("14")), Some(14));
        assert_eq!(story_of(&json!({}), None), None);
    }

    #[test]
    fn the_gates_cover_exactly_what_they_list() {
        let g = requeue_gate(&[3, 4], &json!([]));
        assert_eq!((g.gate.as_str(), g.whole_subject), ("requeue", false));
        assert_eq!(g.subject["items"], json!([3, 4]));
        assert!(
            g.summary["text"]
                .as_str()
                .unwrap()
                .starts_with("2 dead jobs")
        );
        let g = reexecute_gate(&json!(["a-page"]), &[9], 1200);
        assert_eq!((g.gate.as_str(), g.whole_subject), ("reexecute", false));
        assert_eq!(g.subject["items"], json!(["a-page"]));
        assert_eq!(g.summary["estimated_tokens"], 1200);
    }
}
