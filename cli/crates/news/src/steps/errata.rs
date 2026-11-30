//! Errata's steps (Bureau §8.10), bound to Chief by [`register`]: pull the reports, triage them (A9),
//! check figures against a fresh read of the source, one approval per report in Board, fix by code,
//! publish with the correction note and resolve.
//!
//! * `pull` stores new reports ([`crate::errata::pull`]) and names the reports this run handles: every
//!   report still `new` or `open` and not gated in another live run, oldest first, at most
//!   [`PER_RUN`]. Later steps work on that list.
//! * `triage` queues one `ai.triage` (A9) per untriaged report; the reader's text goes only into the
//!   call's input file, fenced as untrusted. A failed call leaves the reader's own kind (manual triage
//!   in Board). `spam` is set aside: no gate, never resolved.
//! * `verify` re-reads the sources of the figure reports' points (`source.discover`, one job per
//!   source) and compares the page's value with the newest vintage ([`crate::errata::check_figure`]).
//! * `review` opens a gate per report (`report:<id>`) with code's text and the report as data.
//! * `fix` re-renders by code, for each approved report whose figure code confirmed: Rewrite's revision
//!   of the page to the new vintage, plus the correction note, only when that revision is the approved
//!   move (the evidence's point to its source point, and the derived values on it). Anything else needs
//!   a fix by hand and stays `open`.
//! * `publish` stages each fixed page under its report's approval and marks the report `corrected`,
//!   both G tier and in one transaction, sends the outbox, and dismisses the reports Board rejected. A
//!   report whose subject (row and page version) no longer hashes to the approved one is refused.

use super::pipeline::{self, Job, Rendered, queue_once};
use super::{Ctx, Unset, db_err, step_err};
use crate::errata;
use news_chief::BoxFut;
use news_chief::driver::{Handlers, StepCx, StepError, StepHandler, StepOutcome};
use news_chief::gates::{self, GRequest, GateOpen};
use news_chief::presets::GCommand;
use news_core::job::ErrorClass;
use news_dispatch::queue::NewJob;
use news_proof::work;
use news_rewrite::{apply, find, plan};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Reports one run handles; the rest wait for the next run.
pub const PER_RUN: i64 = 100;

#[derive(Clone, Copy)]
enum Step {
    Pull,
    Triage,
    Verify,
    Review,
    Fix,
    Publish,
}

const STEPS: [(&str, Step); 6] = [
    ("errata.pull", Step::Pull),
    ("errata.triage", Step::Triage),
    ("errata.verify", Step::Verify),
    ("errata.review", Step::Review),
    ("errata.fix", Step::Fix),
    ("errata.publish", Step::Publish),
];

struct Errata(Step, Option<Arc<Ctx>>);

pub fn register(h: Handlers, ctx: Arc<Ctx>) -> Handlers {
    STEPS.into_iter().fold(h, |h, (name, step)| {
        h.with(name, Arc::new(Errata(step, Some(ctx.clone()))))
    })
}

/// Without the service context the steps that need the api, the work folder or Press say why.
pub(super) fn register_unset(h: Handlers, unset: Arc<Unset>) -> Handlers {
    STEPS.into_iter().fold(h, |h, (name, step)| match step {
        Step::Verify | Step::Review => h.with(name, Arc::new(Errata(step, None))),
        _ => h.with(name, unset.clone()),
    })
}

const NO_CTX: &str = "the repository root is not set";

fn ctx_of(c: Option<&Ctx>) -> Result<&Ctx, StepError> {
    c.ok_or_else(|| pipeline::fail(ErrorClass::InvalidData, NO_CTX))
}

impl StepHandler for Errata {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move {
            let ctx = self.1.as_deref();
            match self.0 {
                Step::Pull => pull(ctx_of(ctx)?, cx).await,
                Step::Triage => triage(ctx_of(ctx)?, cx).await,
                Step::Verify => verify(cx).await,
                Step::Review => review(cx).await,
                Step::Fix => fix(ctx_of(ctx)?, cx).await,
                Step::Publish => publish(ctx_of(ctx)?, cx).await,
            }
        })
    }
}

/// The report ids `pull` named.
fn reports(cx: &StepCx) -> Vec<String> {
    cx.outputs
        .get("pull")
        .and_then(|o| o["reports"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

async fn pull(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    let got = errata::pull(&cx.db, ctx.reports.as_ref(), cx.now)
        .await
        .map_err(step_err)?;
    // A report with a gate in another live run is that run's: never gated, verified or resolved twice.
    let ids: Vec<String> = sqlx::query_scalar(
        "select report_id from error_reports e where status in ('new', 'open')
            and not exists (select 1 from gates g join runs r on r.run_id = g.run_id
                             where g.gate = 'report:' || e.report_id and r.run_id <> $2
                               and r.status in ('queued', 'running', 'waiting_ai', 'waiting_approval',
                                                'pausing', 'paused'))
          order by received_at, report_id limit $1",
    )
    .bind(PER_RUN)
    .bind(cx.run_id)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?;
    Ok(StepOutcome::Done(json!({
        "pulled": got, "reports": ids,
        "wrap": {"reports_pulled": got.new, "reports_rejected": got.rejected.len(), "reports_handled": ids.len()},
    })))
}

#[derive(sqlx::FromRow)]
struct ReportRow {
    report_id: String,
    page_id: String,
    reader_kind: String,
    text: String,
    location: Option<String>,
    status: String,
    triage: Option<Value>,
    evidence: Option<Value>,
}

async fn rows(cx: &StepCx, ids: &[String]) -> Result<Vec<ReportRow>, StepError> {
    sqlx::query_as(
        "select report_id, page_id, reader_kind, text, location, status, triage, evidence
           from error_reports where report_id = any($1) order by received_at, report_id",
    )
    .bind(ids)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)
}

/// The page's story folder and data.json, when the page is published and its inputs are still there.
async fn page_data(
    cx: &StepCx,
    ctx: &Ctx,
    page_id: &str,
) -> Result<Option<(i64, Value)>, StepError> {
    let story: Option<i64> = sqlx::query_scalar(
        "select story_id from pages where page_id = $1 and status = 'published' and story_id is not null",
    )
    .bind(page_id)
    .fetch_optional(&cx.db)
    .await
    .map_err(db_err)?;
    let Some(story) = story else { return Ok(None) };
    let data = work::read_json(
        &pipeline::work(ctx)
            .page(&story.to_string())
            .join("data.json"),
    )
    .ok();
    Ok(data.map(|d| (story, d)))
}

async fn set_triage(cx: &StepCx, id: &str, t: &errata::Triage) -> Result<(), StepError> {
    sqlx::query(
        "update error_reports set triage = $2, run_id = $3,
                status = case when $4 then 'spam' else 'open' end
          where report_id = $1 and status = 'new'",
    )
    .bind(id)
    .bind(json!(t))
    .bind(cx.run_id)
    .bind(t.kind == "spam")
    .execute(&cx.db)
    .await
    .map_err(db_err)?;
    Ok(())
}

async fn triage(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    let todo: Vec<ReportRow> = rows(cx, &reports(cx))
        .await?
        .into_iter()
        .filter(|r| r.status == "new")
        .collect();
    if todo.is_empty() {
        return Ok(StepOutcome::Skip("no report to triage".into()));
    }
    errata::write_prefix(&ctx.root).map_err(step_err)?;
    let (mut live, mut by_a9, mut manual, mut spam) = (false, 0, 0, 0);
    for r in &todo {
        let data = page_data(cx, ctx, &r.page_id).await?;
        let refs = data
            .as_ref()
            .map(|(_, d)| errata::page_refs(d))
            .unwrap_or_default();
        let on_page: BTreeSet<String> = refs
            .iter()
            .filter_map(|x| x["ref"].as_str().map(str::to_owned))
            .collect();
        let rel = format!("work/errata/triage-{}.json", r.report_id);
        let input = errata::triage_input(
            &r.page_id,
            &r.reader_kind,
            &r.text,
            r.location.as_deref(),
            refs,
        );
        work::write_atomic(&ctx.root.join(&rel), &input.to_string()).map_err(step_err)?;
        let job = NewJob {
            item_ref: Some(r.report_id.clone()),
            ..NewJob::new("ai.triage")
                .unique_key(format!("triage:{}", r.report_id))
                .args(
                    json!({"step": "A9", "input": rel, "schema": errata::TRIAGE_SCHEMA,
                             "prefix": errata::PREFIX, "report": r.report_id}),
                )
        };
        let t = match queue_once(cx, job).await? {
            Job::Live => {
                live = true;
                continue;
            }
            Job::Completed(res) => res["output"]
                .as_str()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| errata::parse_triage(&v, &on_page).ok()),
            Job::Dead(_) => None,
        };
        let t = match t {
            Some(t) => {
                by_a9 += 1;
                t
            }
            None => {
                manual += 1;
                errata::reader_triage(&r.reader_kind)
            }
        };
        spam += usize::from(t.kind == "spam");
        set_triage(cx, &r.report_id, &t).await?;
    }
    if live {
        return Ok(StepOutcome::Wait);
    }
    Ok(StepOutcome::Done(json!({
        "triaged": by_a9, "manual": manual, "spam": spam,
        "wrap": {"reports_triaged": by_a9, "reports_manual_triage": manual, "reports_spam": spam},
    })))
}

/// The open figure reports with a ref, and the sources their points come from.
async fn figure_reports(cx: &StepCx) -> Result<Vec<(ReportRow, String)>, StepError> {
    Ok(rows(cx, &reports(cx))
        .await?
        .into_iter()
        .filter(|r| r.status == "open")
        .filter_map(|r| {
            let t = r.triage.as_ref()?;
            let rf = t["ref"]
                .as_str()
                .filter(|_| t["kind"] == "figure")?
                .to_owned();
            Some((r, rf))
        })
        .collect())
}

async fn verify(cx: &StepCx) -> Result<StepOutcome, StepError> {
    let figures = figure_reports(cx).await?;
    // Reports checked by an earlier run keep their evidence until this run reads the source again.
    let mut sources = BTreeSet::new();
    for (_, rf) in &figures {
        for dp in errata::points_of(&cx.db, rf).await.map_err(step_err)? {
            if let Some(s) = errata::source_of(&cx.db, &dp).await.map_err(step_err)? {
                sources.insert(s);
            }
        }
    }
    let mut failed = BTreeMap::new();
    let mut live = false;
    for s in &sources {
        let job = NewJob::new("source.discover")
            .unique_key(format!("errata-read:{s}"))
            .args(json!({"source_id": s}));
        match queue_once(cx, job).await? {
            Job::Live => live = true,
            Job::Completed(_) => {}
            Job::Dead(why) => {
                failed.insert(s.clone(), why);
            }
        }
    }
    if live {
        return Ok(StepOutcome::Wait);
    }
    let (mut confirmed, mut not_reproduced, mut unchecked) = (0, 0, 0);
    for (r, rf) in &figures {
        let mut dead = None;
        for dp in errata::points_of(&cx.db, rf).await.map_err(step_err)? {
            if let Some(s) = errata::source_of(&cx.db, &dp).await.map_err(step_err)?
                && let Some(why) = failed.get(&s)
            {
                dead = Some(format!("the source {s} could not be read again ({why})"));
            }
        }
        let evidence = match dead {
            Some(why) => json!({"result": "unchecked", "ref": rf, "why": why}),
            None => errata::check_figure(&cx.db, rf).await.map_err(step_err)?,
        };
        match evidence["result"].as_str() {
            Some("confirmed") => confirmed += 1,
            Some("not_reproduced") => not_reproduced += 1,
            _ => unchecked += 1,
        }
        sqlx::query("update error_reports set evidence = $2 where report_id = $1")
            .bind(&r.report_id)
            .bind(&evidence)
            .execute(&cx.db)
            .await
            .map_err(db_err)?;
    }
    Ok(StepOutcome::Done(json!({
        "sources_read": sources.len(), "confirmed": confirmed, "not_reproduced": not_reproduced,
        "unchecked": unchecked,
        "wrap": {"figures_confirmed": confirmed, "figures_not_reproduced": not_reproduced},
    })))
}

/// The page's live version, for the gate's subject (an approval binds the version it was asked about).
async fn live_version(cx: &StepCx, page_id: &str) -> Result<Option<i32>, StepError> {
    sqlx::query_scalar("select version from pages where page_id = $1 and status = 'published'")
        .bind(page_id)
        .fetch_optional(&cx.db)
        .await
        .map_err(db_err)
}

/// What a report's gate approves: the report, its page at `version`, code's triage and evidence. Publish
/// rebuilds it from the row and refuses when its hash is not the approved one.
fn subject(
    report_id: &str,
    page_id: &str,
    version: Option<i32>,
    triage: &Value,
    evidence: &Value,
) -> Value {
    json!({"report_id": report_id, "page_id": page_id, "page_version": version,
           "triage": triage, "evidence": evidence})
}

async fn review(cx: &StepCx) -> Result<StepOutcome, StepError> {
    let open: Vec<ReportRow> = rows(cx, &reports(cx))
        .await?
        .into_iter()
        .filter(|r| r.status == "open")
        .collect();
    if open.is_empty() {
        return Ok(StepOutcome::Skip("no report to review".into()));
    }
    let mut gates = Vec::new();
    for r in open {
        let triage = r.triage.clone().unwrap_or(Value::Null);
        let evidence = r.evidence.clone().unwrap_or(Value::Null);
        let version = live_version(cx, &r.page_id).await?;
        gates.push(GateOpen {
            gate: format!("report:{}", r.report_id),
            whole_subject: true,
            subject: subject(&r.report_id, &r.page_id, version, &triage, &evidence),
            // `page_id` here is what Press checks before it stages the page under this approval.
            summary: json!({"text": errata::gate_text(&r.report_id, &r.page_id, &triage, &evidence),
                            "result": evidence["result"], "page_id": r.page_id}),
            // What the reader wrote, shown as data in Board's "What you are approving".
            preview: Some(
                json!({"reader_kind": r.reader_kind, "text": r.text, "where": r.location,
                                 "claim": triage["claim"]}),
            ),
        });
    }
    Ok(StepOutcome::OpenGates(gates))
}

/// The report ids Board decided `decision` on.
fn decided(cx: &StepCx, decision: &str) -> Vec<String> {
    cx.outputs
        .get("review")
        .and_then(|o| o["decisions"].as_array())
        .into_iter()
        .flatten()
        .filter(|d| d["decision"] == decision)
        .filter_map(|d| {
            d["gate"]
                .as_str()?
                .strip_prefix("report:")
                .map(str::to_owned)
        })
        .collect()
}

async fn fix(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    let approved = decided(cx, "approved");
    if approved.is_empty() {
        return Ok(StepOutcome::Skip("no report was approved".into()));
    }
    let w = pipeline::work(ctx);
    let mut fixed = Vec::new();
    let mut by_hand = Vec::new();
    let mut done_pages: BTreeMap<String, Value> = BTreeMap::new();
    for r in rows(cx, &approved).await? {
        let page = r.page_id.clone();
        let hand = |why: &str| json!({"report_id": r.report_id, "page_id": page, "why": why});
        if r.status != "open" {
            continue;
        }
        let evidence = r.evidence.clone().unwrap_or(Value::Null);
        if evidence["result"].as_str() != Some("confirmed") {
            by_hand.push(hand("code did not confirm a figure: the fix is by hand"));
            continue;
        }
        // The page version this fix starts from: publish binds it to the version Board was shown.
        let from = live_version(cx, &page).await?;
        let pair = json!([evidence["point"], evidence["source_point"]]);
        if let Some(done) = done_pages.get(&page) {
            if done["pair"] == pair {
                fixed.push(json!({"report_id": r.report_id, "page_id": page,
                                  "version": done["version"], "from": from,
                                  "story": done["story"], "corrected_at": done["corrected_at"]}));
            } else {
                by_hand.push(hand("another report's fix changed this page in this run"));
            }
            continue;
        }
        let Some(change) = find::for_page(&cx.db, &page).await.map_err(step_err)? else {
            // Re-entered after the page was re-rendered: the draft is this run's already.
            match registered_draft(cx, &page).await? {
                Some(v) => {
                    done_pages.insert(page.clone(), json!({"version": v, "pair": pair}));
                    fixed.push(
                        json!({"report_id": r.report_id, "page_id": page, "version": v,
                                      "from": from}),
                    );
                }
                None => by_hand.push(hand(
                    "no newer vintage supersedes the page's figure any more",
                )),
            }
            continue;
        };
        if !only_the_approved_move(cx, &change, &evidence).await? {
            by_hand.push(hand(
                "the source changed more than the approved figure: the fix is by hand",
            ));
            continue;
        }
        let planned = plan::plan(vec![change]).remove(0);
        if !planned.by_code() {
            by_hand.push(hand(
                "a direction flip: the page needs the A1 update (run Followup)",
            ));
            continue;
        }
        let Some(story) = planned.change.story_id else {
            by_hand.push(hand("the page has no story folder"));
            continue;
        };
        apply::store_derived(&cx.db, &planned.change)
            .await
            .map_err(step_err)?;
        let first: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::query_scalar("select published_at from pages where page_id = $1")
                .bind(&page)
                .fetch_one(&cx.db)
                .await
                .map_err(db_err)?;
        let s = story.to_string();
        if let Err(e) = apply::apply(&w, &s, &planned, first.unwrap_or(cx.now), cx.now) {
            if e.retryable {
                return Err(step_err(e));
            }
            by_hand.push(hand(&e.message));
            continue;
        }
        let stored = work::load(&w, &s).map_err(step_err)?;
        let mut copy = stored.copy.clone();
        let noted = errata::add_correction_note(&mut copy).map_err(step_err)?;
        work::save(&w, &s, copy, stored.flags, "save", None, cx.now).map_err(step_err)?;
        // meta.json's `corrected_at` lists the page on /corrections/pages. It is in page.json only for
        // this render: publish writes it back once the report is corrected, so a refused or by-hand
        // report never lists the page on a later re-render.
        let corrected_at = work::timestamp(cx.now);
        match render_corrected(cx, ctx, &w, story, &corrected_at).await? {
            Rendered::Registered(reg) => {
                let done = json!({"version": reg.version, "pair": pair, "story": s,
                                  "corrected_at": corrected_at});
                done_pages.insert(page.clone(), done);
                fixed.push(json!({"report_id": r.report_id, "page_id": page, "version": reg.version,
                                  "from": from, "note": noted, "story": s,
                                  "corrected_at": corrected_at}));
            }
            Rendered::Failed(f) => by_hand.push(json!({"report_id": r.report_id, "page_id": page,
                                                         "why": "the re-rendered page failed its checks", "failures": f})),
            Rendered::Broken(why) => by_hand.push(hand(&why)),
        }
    }
    Ok(StepOutcome::Done(json!({
        "fixed": fixed, "by_hand": by_hand,
        "wrap": {"reports_fixed": fixed.len(), "reports_by_hand": by_hand.len()},
    })))
}

/// Render the story with `corrected_at` in its page.json, then put page.json back as it was, whatever
/// the render did.
async fn render_corrected(
    cx: &StepCx,
    ctx: &Ctx,
    w: &work::Work,
    story: i64,
    corrected_at: &str,
) -> Result<Rendered, StepError> {
    let path = w.page(&story.to_string()).join("page.json");
    let before = work::read_json(&path).map_err(step_err)?;
    let mut facts = before.clone();
    facts["corrected_at"] = json!(corrected_at);
    work::write_atomic(&path, &work::pretty(&facts)).map_err(step_err)?;
    let rendered = pipeline::render_one(cx, ctx, story).await;
    work::write_atomic(&path, &work::pretty(&before)).map_err(step_err)?;
    rendered
}

/// Keep `corrected_at` in the story's page.json once its report is corrected, so later re-renders
/// keep the page on /corrections/pages.
fn keep_corrected_at(ctx: &Ctx, story: &str, corrected_at: &str) -> Result<(), StepError> {
    let path = pipeline::work(ctx).page(story).join("page.json");
    let mut facts = work::read_json(&path).map_err(step_err)?;
    facts["corrected_at"] = json!(corrected_at);
    work::write_atomic(&path, &work::pretty(&facts)).map_err(step_err)
}

/// The page's change is only the approved move, `evidence.point` to `evidence.source_point`, and the
/// derived values built on it with no other input moved. Anything else was never shown in Board.
async fn only_the_approved_move(
    cx: &StepCx,
    change: &find::PageChange,
    evidence: &Value,
) -> Result<bool, StepError> {
    let (Some(point), Some(source)) = (
        evidence["point"].as_str(),
        evidence["source_point"].as_str(),
    ) else {
        return Ok(false);
    };
    if !change
        .points
        .iter()
        .all(|m| m.old_id == point && m.new_id == source)
    {
        return Ok(false);
    }
    for d in &change.derived {
        let inputs: Option<Vec<String>> =
            sqlx::query_scalar("select inputs from derived_points where dp_id = $1")
                .bind(&d.old_id)
                .fetch_optional(&cx.db)
                .await
                .map_err(db_err)?;
        let Some(inputs) = inputs.filter(|i| i.iter().any(|x| x == point)) else {
            return Ok(false);
        };
        let moved: Vec<&str> = inputs
            .iter()
            .map(|i| if i == point { source } else { i.as_str() })
            .collect();
        if moved != d.new_inputs {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The version of this run's pending draft of the page, if it registered one.
async fn registered_draft(cx: &StepCx, page_id: &str) -> Result<Option<i32>, StepError> {
    sqlx::query_scalar(
        "select version from page_drafts where page_id = $1 and run_id = $2 and state in ('draft', 'ready')
         union all
         select version from pages where page_id = $1 and run_id = $2 and status in ('draft', 'ready')
         limit 1",
    )
    .bind(page_id)
    .bind(cx.run_id)
    .fetch_optional(&cx.db)
    .await
    .map_err(db_err)
}

/// This run's unstaged draft of the page: version and bundle hash.
async fn draft(cx: &StepCx, page_id: &str) -> Result<Option<(i32, [u8; 32])>, StepError> {
    let row: Option<(i32, Vec<u8>)> = sqlx::query_as(
        "select version, bundle_sha from page_drafts where page_id = $1 and run_id = $2 and state = 'draft'
            and bundle_sha is not null
         union all
         select version, bundle_sha from pages where page_id = $1 and run_id = $2 and status = 'draft'
            and bundle_sha is not null
         limit 1",
    )
    .bind(page_id)
    .bind(cx.run_id)
    .fetch_optional(&cx.db)
    .await
    .map_err(db_err)?;
    row.map(|(v, sha)| {
        <[u8; 32]>::try_from(sha.as_slice())
            .map(|s| (v, s))
            .map_err(|_| {
                pipeline::fail(
                    ErrorClass::Bug,
                    format!("page {page_id} has a bad bundle hash"),
                )
            })
    })
    .transpose()
}

async fn publish(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    // Rejected in Board: dismissed (W tier, nothing is published).
    let rejected = decided(cx, "rejected");
    let dismissed = sqlx::query(
        "update error_reports set status = 'dismissed', resolved_at = coalesce(resolved_at, $2)
          where report_id = any($1) and status = 'open'",
    )
    .bind(&rejected)
    .bind(cx.now)
    .execute(&cx.db)
    .await
    .map_err(db_err)?
    .rows_affected();
    let fixed: Vec<(String, String, i64, Option<i32>, &Value)> = cx
        .outputs
        .get("fix")
        .and_then(|o| o["fixed"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|f| {
            Some((
                f["report_id"].as_str()?.to_owned(),
                f["page_id"].as_str()?.to_owned(),
                f["version"].as_i64()?,
                f["from"].as_i64().and_then(|v| i32::try_from(v).ok()),
                f,
            ))
        })
        .collect();
    let mut staged = 0;
    let mut corrected = 0;
    let mut refused = Vec::new();
    for (report, page, version, from, f) in &fixed {
        let mut tx = cx.db.begin().await.map_err(db_err)?;
        let row: Option<(String, String, Option<Value>, Option<Value>)> = sqlx::query_as(
            "select status, page_id, triage, evidence from error_reports where report_id = $1 for update",
        )
        .bind(report)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?;
        let Some((status, row_page, triage, evidence)) = row else {
            continue;
        };
        if status != "open" {
            continue; // resolved by an earlier entry of this step
        }
        // The approval binds what Board showed: the report as stored now, at the version fix started
        // from, must hash to the approved subject (another run's verify, or a newer page, does not).
        let now_sha = gates::subject_sha(&subject(
            report,
            &row_page,
            *from,
            &triage.unwrap_or(Value::Null),
            &evidence.unwrap_or(Value::Null),
        ));
        let approved = gates::authorize(
            &mut tx,
            GRequest {
                run_id: cx.run_id,
                step_seq: cx.seq,
                command: GCommand::CorrectionsUpdate,
                item: Some(report),
            },
        )
        .await
        .map_err(step_err)?
        .approved;
        if approved.map(|a| a.subject_sha) != Some(now_sha) || &row_page != page {
            refused.push(json!({"report_id": report, "page_id": page,
                                "why": "the report or its page changed after Board's approval"}));
            continue; // the transaction rolls back; the report stays open
        }
        if let Some((v, sha)) = draft(cx, page).await? {
            let mut auth = gates::authorize(
                &mut tx,
                GRequest {
                    run_id: cx.run_id,
                    step_seq: cx.seq,
                    command: GCommand::Publish,
                    item: Some(report),
                },
            )
            .await
            .map_err(step_err)?;
            news_press::store::stage_put_approved(&mut auth, page, v, &sha, cx.now)
                .await
                .map_err(step_err)?;
            staged += 1;
        }
        let mut auth = gates::authorize(
            &mut tx,
            GRequest {
                run_id: cx.run_id,
                step_seq: cx.seq,
                command: GCommand::CorrectionsUpdate,
                item: Some(report),
            },
        )
        .await
        .map_err(step_err)?;
        sqlx::query(
            "update error_reports set status = 'corrected', resolved_at = $2, page_version = $3, run_id = $4
              where report_id = $1",
        )
        .bind(report)
        .bind(cx.now)
        .bind(i32::try_from(*version).unwrap_or(i32::MAX))
        .bind(cx.run_id)
        .execute(auth.conn())
        .await
        .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        corrected += 1;
        if let (Some(story), Some(at)) = (f["story"].as_str(), f["corrected_at"].as_str()) {
            keep_corrected_at(ctx, story, at)?;
        }
    }
    let (sent, dead) = if fixed.is_empty() {
        (0, 0)
    } else {
        pipeline::send(cx, ctx).await?
    };
    Ok(StepOutcome::Done(json!({
        "staged": staged, "sent": sent, "dead": dead, "corrected": corrected, "dismissed": dismissed,
        "refused": refused,
        "wrap": {"reports_corrected": corrected, "reports_dismissed": dismissed, "published": sent,
                 "reports_refused": refused.len()},
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_errata_step_is_bound() {
        let p = news_chief::presets::preset("errata").unwrap_or_else(|| panic!("errata"));
        let declared: Vec<&str> = p.steps.iter().map(|s| s.handler).collect();
        let bound: Vec<&str> = STEPS.iter().map(|(n, _)| *n).collect();
        assert_eq!(declared, bound);
    }
}
