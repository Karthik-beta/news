//! The A12 judges in Audit (Bureau §7 A12, §9.1): one binary judge per failure mode, asked about each
//! stored output of the audited suite, through Ghost.
//!
//! Audit's `judges` step stores the suite's outputs as judge items (as `news eval draft` does), then
//! queues one `ai.judge` job per item and failure mode the model of A12 has not judged yet. Each reply
//! goes to the accept sink, which checks it with [`parse`] and writes the verdict with [`store`]; a
//! reply of any other shape is refused and stored as nothing, and the step then fails. A judge only
//! scores: its verdict never reaches a page, and until its rates against Karthik's labels are recorded
//! in `pipeline/eval/judges.md` it moves no metric and no regression. The step's report gives each
//! judge's pass count and its agreement with Karthik's labels so far.

use crate::audit::step_err;
use crate::golden;
use crate::labels::{self, JUDGES, Rates, rates};
use news_chief::driver::{StepCx, StepError, StepOutcome};
use news_core::job::ErrorClass;
use news_core::{NewsError, NewsResult};
use news_dispatch::queue::NewJob;
use news_store::{PgPool, map_err};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

/// The output schema of an A12 call, relative to the repository root.
pub const SCHEMA: &str = "contracts/cli/ai/a12.judge.v1.schema.json";

/// The judge's instructions (the runtime skill), Ghost's system prompt for every A12 call.
const SKILL: &str = include_str!("../../../../skills/news-judge/SKILL.md");

/// Where the step writes [`SKILL`] for Ghost, which takes a prefix only from under `work/prefix/`.
const PREFIX: &str = "work/prefix/news-judge.md";

/// The Standing key of A12's model (`news_ghost::store::model_key("A12")`).
const MODEL_KEY: &str = "models.main";

/// A judge's reply, checked: `(pass, reason_code)`, or why it is refused. A pass has `reason_code`
/// `none`, a fail the judge's own failure mode, and there is no other field: anything else fails
/// closed, so a garbled reply is never counted as a pass.
pub fn parse(judge: &str, reply: &Value) -> Result<(bool, String), String> {
    let j = labels::judge(judge).map_err(|e| e.message)?;
    let obj = reply
        .as_object()
        .ok_or_else(|| "a verdict is a JSON object".to_owned())?;
    if let Some(k) = obj
        .keys()
        .find(|k| !matches!(k.as_str(), "pass" | "reason_code"))
    {
        return Err(format!("a verdict has no field {k:?}"));
    }
    let pass = obj
        .get("pass")
        .and_then(Value::as_bool)
        .ok_or_else(|| "`pass` must be true or false".to_owned())?;
    let reason = obj
        .get("reason_code")
        .and_then(Value::as_str)
        .ok_or_else(|| "`reason_code` must be a string".to_owned())?;
    let want = if pass { "none" } else { j.id };
    if reason != want {
        return Err(format!(
            "the {} judge's {} has reason_code {want:?}, not {reason:?}",
            j.id,
            if pass { "pass" } else { "fail" }
        ));
    }
    Ok((pass, reason.to_owned()))
}

/// The model A12 calls run on now (Standing), which every verdict is stored under.
pub async fn model(db: &PgPool) -> NewsResult<String> {
    news_standing::current(db)
        .await?
        .text(MODEL_KEY)
        .filter(|m| news_standing::is_model_name(m))
        .ok_or_else(|| NewsError::validation(format!("no valid model in {MODEL_KEY}")))
}

/// Write one checked verdict; judging the same item again with the same model replaces it.
pub async fn store(
    db: &PgPool,
    item: &str,
    judge: &str,
    model: &str,
    (pass, reason): (bool, &str),
) -> NewsResult<()> {
    sqlx::query(
        "insert into judge_verdicts (item_id, judge, model, pass, reason_code) values ($1, $2, $3, $4, $5)
         on conflict (item_id, judge, model) do update
           set pass = excluded.pass, reason_code = excluded.reason_code, judged_at = now()",
    )
    .bind(item)
    .bind(judge)
    .bind(model)
    .bind(pass)
    .bind(reason)
    .execute(db)
    .await
    .map_err(map_err)?;
    Ok(())
}

/// One report line: a judge's passes on the audited outputs and its agreement with Karthik's labels.
pub fn line(judge: &str, passed: usize, judged: usize, r: &Rates) -> String {
    let fmt =
        |x: Option<f64>, n: usize| x.map_or_else(|| "—".to_owned(), |x| format!("{x:.2} ({n})"));
    let agreement = if r.judged == 0 {
        "no labels yet".to_owned()
    } else {
        format!(
            "TPR {}, TNR {} on {} labelled",
            fmt(r.tpr, r.passes),
            fmt(r.tnr, r.fails),
            r.judged
        )
    };
    format!("  {judge}: {passed} of {judged} pass; agreement with Karthik: {agreement}")
}

/// The verdicts `model` has given on these items: `(item, judge, pass, reason_code)`.
async fn verdicts(
    db: &PgPool,
    model: &str,
    ids: &[&str],
) -> Result<Vec<(String, String, bool, Option<String>)>, sqlx::Error> {
    sqlx::query_as(
        "select item_id, judge, pass, reason_code from judge_verdicts
          where model = $1 and item_id = any($2)",
    )
    .bind(model)
    .bind(ids)
    .fetch_all(db)
    .await
}

/// Audit's step 4: judge the suite's outputs (G1: the candidate's; G6: the pages), wait for the calls,
/// and report the verdicts.
pub(crate) async fn step(
    cx: &StepCx,
    root: &Path,
    suite: &str,
    version: &str,
) -> Result<StepOutcome, StepError> {
    let sets: Vec<String> = golden::sets_of(suite)
        .map_err(step_err)?
        .iter()
        .filter(|s| JUDGES.iter().any(|j| j.sets.contains(*s)))
        .map(|s| (*s).to_owned())
        .collect();
    if sets.is_empty() {
        return Ok(StepOutcome::Skip(format!(
            "no A12 judge judges the {suite} suite's outputs"
        )));
    }
    let db_err = |e: sqlx::Error| step_err(map_err(e));
    let model = model(&cx.db).await.map_err(step_err)?;
    labels::draft_items(&cx.db, root).await.map_err(step_err)?;
    let items: Vec<(String, String, String, Value)> = sqlx::query_as(
        "select item_id, set, case_id, subject from judge_items
          where set = any($1) and (set <> 'g1' or prompt_version = $2) order by item_id",
    )
    .bind(&sets)
    .bind(version)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?;
    let ids: Vec<&str> = items.iter().map(|i| i.0.as_str()).collect();
    let judged: HashSet<(String, String)> = verdicts(&cx.db, &model, &ids)
        .await
        .map_err(db_err)?
        .into_iter()
        .map(|(i, j, ..)| (i, j))
        .collect();
    let prefix = root.join(PREFIX);
    if std::fs::read_to_string(&prefix).ok().as_deref() != Some(SKILL) {
        prefix
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&prefix, SKILL))
            .map_err(|e| StepError::Retry(format!("cannot write {PREFIX}: {e}")))?;
    }
    let key = |item: &str, judge: &str| format!("audit:{}:judge:{item}:{judge}", cx.short_id);
    let mut asked = 0usize;
    for (item, set, _, subject) in &items {
        for j in JUDGES.iter().filter(|j| j.sets.contains(&set.as_str())) {
            asked += 1;
            if judged.contains(&(item.clone(), j.id.to_owned())) {
                continue;
            }
            // A job of this run that already ran, even one that was refused, is not queued again.
            let known: bool = sqlx::query_scalar(
                "select exists (select 1 from jobs where run_id = $1 and unique_key = $2)",
            )
            .bind(cx.run_id)
            .bind(key(item, j.id))
            .fetch_one(&cx.db)
            .await
            .map_err(db_err)?;
            if known {
                continue;
            }
            let input = format!("work/audit/{}/judge/{item}.{}.json", cx.short_id, j.id);
            let file = root.join(&input);
            let body = json!({"failure_mode": j.id, "question": j.question,
                              "text": subject["text"], "facts": subject["facts"]});
            file.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, body.to_string()))
                .map_err(|e| StepError::Retry(format!("cannot write {input}: {e}")))?;
            cx.enqueue(
                NewJob::new("ai.judge")
                    .unique_key(key(item, j.id))
                    .args(json!({
                        "step": "A12", "input": input, "schema": SCHEMA, "prefix": PREFIX,
                        "item": item, "judge": j.id,
                    })),
            )
            .await
            .map_err(step_err)?;
        }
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
    if live > 0 {
        return Ok(StepOutcome::Wait);
    }
    let refused: Vec<(String, Option<String>)> = sqlx::query_as(
        "select args->>'item' || ' ' || (args->>'judge'), errors->0->>'message' from jobs
          where run_id = $1 and step_seq = $2 and state in ('discarded', 'cancelled') order by job_id",
    )
    .bind(cx.run_id)
    .bind(cx.seq)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?;
    if !refused.is_empty() {
        // Fail closed: the verdicts that were valid are stored, so the next Audit asks only these again.
        return Err(StepError::Fail {
            class: ErrorClass::AiInvalidOutput,
            message: format!(
                "{} of {asked} A12 judge calls gave no verdict, so the judges' report is incomplete; start Audit again: {}",
                refused.len(),
                refused
                    .iter()
                    .take(5)
                    .map(|(what, why)| format!("{what}: {}", why.as_deref().unwrap_or("no reply")))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        });
    }
    let case: HashMap<&str, &str> = items
        .iter()
        .map(|(i, _, c, _)| (i.as_str(), c.as_str()))
        .collect();
    let mut rows = verdicts(&cx.db, &model, &ids).await.map_err(db_err)?;
    rows.sort();
    let labelled: Vec<(String, bool, bool)> = sqlx::query_as(
        "select v.judge, l.pass, v.pass from judge_labels l
           join judge_verdicts v on v.item_id = l.item_id and v.judge = l.judge where v.model = $1",
    )
    .bind(&model)
    .fetch_all(&cx.db)
    .await
    .map_err(db_err)?;
    let mut text = format!(
        "\nA12 judges ({model}): advisory, so no metric or regression rests on them until their rates against Karthik's labels are recorded in pipeline/eval/judges.md.\n"
    );
    let mut judges = Vec::new();
    let mut tally: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (_, j, pass, _) in &rows {
        let t = tally.entry(j.as_str()).or_default();
        t.0 += usize::from(*pass);
        t.1 += 1;
    }
    for j in JUDGES
        .iter()
        .filter(|j| sets.iter().any(|s| j.sets.contains(&s.as_str())))
    {
        let (passed, n) = tally.get(j.id).copied().unwrap_or_default();
        let pairs: Vec<(bool, bool)> = labelled
            .iter()
            .filter(|(id, ..)| id == j.id)
            .map(|(_, k, v)| (*k, *v))
            .collect();
        let r = rates(&pairs);
        let _ = writeln!(text, "{}", line(j.id, passed, n, &r));
        judges.push(json!({"judge": j.id, "judged": n, "passed": passed,
                           "agreement": {"labelled": r.judged, "tpr": r.tpr, "tnr": r.tnr,
                                         "passes": r.passes, "fails": r.fails}}));
    }
    let unjudged = asked.saturating_sub(rows.len());
    if unjudged > 0 {
        let _ = writeln!(
            text,
            "  {unjudged} of {asked} not judged: the run's AI budget ran out"
        );
    }
    let verdicts: Vec<Value> = rows
        .iter()
        .map(|(item, judge, pass, reason)| {
            json!({"item": item, "case": case.get(item.as_str()), "judge": judge,
                   "pass": pass, "reason_code": reason})
        })
        .collect();
    Ok(StepOutcome::Done(json!({
        "model": model, "judges": judges, "verdicts": verdicts, "unjudged": unjudged, "text": text,
        "summary": {"text": format!("{} A12 verdicts from {model}", rows.len())},
    })))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_says_none_and_a_fail_names_the_judges_own_failure_mode() {
        assert_eq!(
            parse("tone", &json!({"pass": true, "reason_code": "none"})),
            Ok((true, "none".to_owned()))
        );
        assert_eq!(
            parse("tone", &json!({"pass": false, "reason_code": "tone"})),
            Ok((false, "tone".to_owned()))
        );
    }

    #[test]
    fn a_malformed_reply_is_refused_and_never_read_as_a_pass() {
        for bad in [
            json!({"pass": "yes", "reason_code": "none"}),
            json!({"pass": true}),
            json!({"reason_code": "none"}),
            json!({"pass": true, "reason_code": "none", "score": 1}),
            json!({"pass": true, "reason_code": "tone"}),
            json!({"pass": false, "reason_code": "none"}),
            json!({"pass": false, "reason_code": "wrong_direction"}),
            json!({"pass": false, "reason_code": 7}),
            json!([true, "none"]),
            json!(null),
        ] {
            assert!(parse("tone", &bad).is_err(), "{bad}");
        }
        assert!(parse("vibes", &json!({"pass": true, "reason_code": "none"})).is_err());
    }

    #[test]
    fn the_skill_tells_the_judge_the_codes_parse_accepts() {
        assert!(SKILL.contains("name: news-judge"));
        assert!(SKILL.contains("`reason_code` is `none` with a pass"));
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../contracts/cli/ai/a12.judge.v1.schema.json"
        ))
        .unwrap();
        let codes: Vec<&str> = schema["properties"]["reason_code"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        let mut want = vec!["none"];
        want.extend(JUDGES.iter().map(|j| j.id));
        assert_eq!(codes, want);
    }

    #[test]
    fn a_line_says_no_labels_yet_until_karthik_has_labelled() {
        assert_eq!(
            line("tone", 15, 16, &rates(&[])),
            "  tone: 15 of 16 pass; agreement with Karthik: no labels yet"
        );
        let r = rates(&[(true, true), (true, false), (false, false)]);
        assert_eq!(
            line("tone", 1, 2, &r),
            "  tone: 1 of 2 pass; agreement with Karthik: TPR 0.50 (2), TNR 1.00 (1) on 3 labelled"
        );
        let r = rates(&[(true, true)]);
        assert!(line("tone", 1, 1, &r).contains("TNR —"));
    }
}
