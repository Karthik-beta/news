//! Rollcall's proposals draft (Bureau §8.7 step 3, A11), the one Rollcall step built so far: the health,
//! probe, approval and apply steps are #16's.
//!
//! An AI batch of one, like Frontpage's curator: code builds the input from the `health` and `probe`
//! steps' outputs, Ghost runs `claude -p` with no tools and the skill (`news-rollcall`) as the call's
//! cached prefix, and code validates what comes back. The input is data only; error messages and page
//! titles in it came from outside servers and never reach the prefix.
//!
//! What the earlier steps must output (#16 wires them; decided here so the input is not guessed):
//! * `health`: the data of `news sources health` as it is (`contracts/cli/commands/sources.health.schema.json`):
//!   `{"items": [{"source_id", "health": "green|amber|red", "reasons", "ratio_304", "error_classes",
//!   "last_success", "quota_used"}, …]}`. Without an `items` list the step fails: only an empty list
//!   means there is no failing source;
//! * `probe`: `contracts/cli/rollcall-probe.v1.schema.json`, `{"probes": {"<source_id>": {"ok", "refs",
//!   "error_class"}}}`, one entry per probed source, made by the step from `news sources probe`.
//!
//! The call's input carries only the fields `news-rollcall` documents that these two provide
//! (`source_id`, `status`, `last_success`, `error_classes`, `quota`, `probe`); `late_events`,
//! `parse_failure_rate`, `baseline_rate` and `failing_fixtures` are not in `news sources health` yet.

use super::pipeline::{Job, job, queue_once, step_prefix};
use super::{Ctx, Unset, db_err};
use news_chief::BoxFut;
use news_chief::driver::{Handlers, StepCx, StepError, StepHandler, StepOutcome};
use news_core::job::ErrorClass;
use news_dispatch::queue::NewJob;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The schema Ghost holds the proposals to.
const SCHEMA: &str = "contracts/cli/rollcall-proposals.v1.schema.json";
const STEP: &str = "rollcall.proposals";
/// At most this many evidence strings of at most this many characters per proposal (the schema's too).
const EVIDENCE_MAX: usize = 20;
const EVIDENCE_LEN: usize = 300;

struct Proposals(Arc<Ctx>);

pub fn register(h: Handlers, ctx: Arc<Ctx>) -> Handlers {
    h.with(STEP, Arc::new(Proposals(ctx)))
}

pub(super) fn register_unset(h: Handlers, unset: Arc<Unset>) -> Handlers {
    h.with(STEP, unset)
}

/// The skill's input: the red and amber sources from `health`, each with its probe result (`null` when
/// it was not probed). A shape other than the one documented above is an error, never "no sources".
pub fn input(health: &Value, probe: &Value) -> Result<Value, String> {
    let items = health["items"].as_array().ok_or(
        "the health output has no `items` list (the data of `news sources health`)".to_owned(),
    )?;
    let probes = probe["probes"]
        .as_object()
        .ok_or("the probe output has no `probes` object (rollcall-probe.v1)")?;
    let mut sources = Vec::new();
    for item in items {
        let status = item["health"].as_str();
        let (Some(id), Some("green" | "amber" | "red")) = (item["source_id"].as_str(), status)
        else {
            return Err(
                "a health item has no source_id, or a health that is not green, amber or red"
                    .into(),
            );
        };
        if status == Some("green") {
            continue;
        }
        let probe = match probes.get(id) {
            None | Some(Value::Null) => Value::Null,
            Some(p @ Value::Object(_)) => json!({
                "ok": p["ok"], "refs": p["refs"], "error_class": p["error_class"],
            }),
            Some(_) => return Err(format!("the probe of {} is not an object", short(id))),
        };
        let classes: Vec<Value> = item["error_classes"]
            .as_object()
            .map_or_else(Vec::new, |m| {
                m.iter()
                    .map(|(class, count)| json!({"class": class, "count": count}))
                    .collect()
            });
        sources.push(json!({
            "source_id": id, "status": status, "last_success": item["last_success"],
            "error_classes": classes, "quota": item["quota_used"], "probe": probe,
        }));
    }
    Ok(json!({ "sources": sources }))
}

/// A source id as an error note shows it: the model's echo, so capped.
fn short(id: &str) -> String {
    let mut s: String = id.chars().take(60).collect();
    if s.len() < id.len() {
        s.push('…');
    }
    s
}

/// The proposals in a reply, or why it is not one: ids must be in the input (once each), the action
/// one of three, the reason 1 to 200 characters without a digit, the evidence a short list of strings.
/// Each proposal is rebuilt from the checked values, so nothing else the model wrote goes on.
pub fn parse(reply: &Value, input: &Value) -> Result<Vec<Value>, String> {
    let ids: BTreeSet<&str> = input["sources"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|s| s["source_id"].as_str())
        .collect();
    let list = reply["proposals"]
        .as_array()
        .ok_or("the reply has no `proposals` list")?;
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for p in list {
        let id = p["source_id"].as_str().unwrap_or_default();
        let (reason, action) = (
            p["reason"].as_str().unwrap_or_default(),
            p["action"].as_str(),
        );
        if !ids.contains(id) || !seen.insert(id) {
            return Err(format!(
                "{:?} is not a red or amber source here, or is proposed twice",
                short(id)
            ));
        }
        if !matches!(action, Some("disable" | "retry_later" | "dev_task")) {
            return Err(format!(
                "{id}: the action is not disable, retry_later or dev_task"
            ));
        }
        if reason.trim().is_empty()
            || reason.chars().count() > 200
            || reason.chars().any(char::is_numeric)
        {
            return Err(format!(
                "{id}: the reason is empty, over 200 characters or has a digit"
            ));
        }
        let evidence = p["evidence"].as_array().filter(|e| {
            e.len() <= EVIDENCE_MAX
                && e.iter().all(|x| {
                    x.as_str()
                        .is_some_and(|x| x.chars().count() <= EVIDENCE_LEN)
                })
        });
        let Some(evidence) = evidence else {
            return Err(format!(
                "{id}: the evidence is not at most {EVIDENCE_MAX} strings of at most {EVIDENCE_LEN} characters"
            ));
        };
        out.push(
            json!({"source_id": id, "action": action, "reason": reason, "evidence": evidence}),
        );
    }
    Ok(out)
}

/// How many times Karthik has asked for changes at the `actions` gate: a new round is a new call.
async fn rounds(cx: &StepCx) -> Result<u32, StepError> {
    let n: i64 = sqlx::query_scalar(
        "select count(*) from approvals where run_id = $1 and gate = 'actions' and decision = 'changes'",
    )
    .bind(cx.run_id)
    .fetch_one(&cx.db)
    .await
    .map_err(db_err)?;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

/// No proposals, and why: a Sitrep with no proposals goes to Board and Karthik decides (Bureau §7.1).
fn none(why: &str) -> StepOutcome {
    StepOutcome::Done(json!({"proposals": [], "note": why, "wrap": {"proposals": 0}}))
}

/// What a finished call comes to: its proposals, or none and why (a dead call, one Ghost skipped at the
/// token ceiling, a reply that is not valid).
fn settle(job: Job, input: &Value) -> StepOutcome {
    let result = match job {
        Job::Completed(r) => r,
        Job::Dead(state) => return none(&format!("the proposals call was {state}")),
        Job::Live => return StepOutcome::Wait,
    };
    if let Some(why) = result["skipped"].as_str() {
        return none(&format!("the proposals call was skipped ({why})"));
    }
    let reply: Result<Value, String> = result["output"]
        .as_str()
        .ok_or_else(|| "the call left no output file".to_owned())
        .and_then(|p| std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}")))
        .and_then(|t| serde_json::from_str(&t).map_err(|e| format!("not JSON: {e}")));
    match reply.and_then(|r| parse(&r, input)) {
        Ok(list) => {
            let n = list.len();
            StepOutcome::Done(json!({
                "proposals": list, "model": result["model"], "wrap": {"proposals": n},
            }))
        }
        Err(why) => none(&format!("the proposals failed validation: {why}")),
    }
}

async fn run(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    let null = Value::Null;
    let input = input(
        cx.outputs.get("health").unwrap_or(&null),
        cx.outputs.get("probe").unwrap_or(&null),
    )
    .map_err(|message| StepError::Fail {
        class: ErrorClass::Bug,
        message,
    })?;
    if input["sources"].as_array().is_none_or(Vec::is_empty) {
        return Ok(none("no red or amber source"));
    }
    let key = format!("rollcall:proposals:{}", rounds(cx).await?);
    let Some(found) = job(cx, &key).await? else {
        let rel = format!(
            "work/rollcall/{}/{}.json",
            cx.short_id,
            key.replace(':', "-")
        );
        let file = ctx.root.join(&rel);
        let write = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, input.to_string()));
        write.map_err(|e| StepError::Retry(format!("cannot write {rel}: {e}")))?;
        let new = NewJob::new("ai.write").unique_key(&key).args(json!({
            "step": "A11", "input": rel, "schema": SCHEMA,
            "prefix": step_prefix(&ctx.root, "A11")?,
        }));
        queue_once(cx, new).await?;
        return Ok(StepOutcome::Wait);
    };
    Ok(settle(found, &input))
}

impl StepHandler for Proposals {
    fn run<'a>(&'a self, cx: &'a mut StepCx) -> BoxFut<'a, Result<StepOutcome, StepError>> {
        Box::pin(async move { run(&self.0, cx).await })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn health() -> Value {
        json!({"items": [
            {"source_id": "ons", "health": "red", "reasons": ["no success"], "ratio_304": 0.0,
             "error_classes": {"http_404": 3, "timeout": 1}, "last_success": "2026-11-20T00:00:00Z",
             "quota_used": null},
            {"source_id": "fred", "health": "green", "reasons": [], "ratio_304": 0.5,
             "error_classes": {}, "last_success": null, "quota_used": null},
            {"source_id": "bls", "health": "amber", "reasons": [], "ratio_304": 0.1,
             "error_classes": {}, "last_success": null, "quota_used": 40},
        ]})
    }

    fn probe() -> Value {
        json!({"probes": {"ons": {"ok": false, "refs": null, "error_class": "http_404", "extra": 1}}})
    }

    fn reply() -> Value {
        json!({"proposals": [{"source_id": "ons", "action": "dev_task",
            "reason": "The parser no longer reads the new layout", "evidence": ["fixture: a.json"]}]})
    }

    #[test]
    fn the_input_is_the_red_and_amber_sources_with_the_documented_fields() {
        let i = input(&health(), &probe()).unwrap();
        let ids: Vec<&str> = i["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["source_id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["ons", "bls"]);
        let ons = &i["sources"][0];
        assert_eq!(ons["status"], "red");
        assert_eq!(ons["last_success"], "2026-11-20T00:00:00Z");
        assert_eq!(
            ons["error_classes"],
            json!([{"class": "http_404", "count": 3}, {"class": "timeout", "count": 1}])
        );
        // Only the probe's own fields; nothing else in a health item (reasons, ratio_304) goes on.
        assert_eq!(
            ons["probe"],
            json!({"ok": false, "refs": null, "error_class": "http_404"})
        );
        assert!(ons.get("reasons").is_none() && ons.get("ratio_304").is_none());
        assert!(i["sources"][1]["probe"].is_null());
        assert_eq!(i["sources"][1]["quota"], 40);
    }

    #[test]
    fn only_an_empty_items_list_means_no_failing_source() {
        let none = input(&json!({"items": []}), &json!({"probes": {}})).unwrap();
        assert_eq!(none, json!({"sources": []}));
        for bad in [
            Value::Null,
            json!({"sources": []}),
            json!({"items": {}}),
            json!({"items": [{"source_id": "x", "health": "purple"}]}),
            json!({"items": [{"health": "red"}]}),
        ] {
            assert!(input(&bad, &probe()).is_err(), "{bad}");
        }
        assert!(input(&health(), &Value::Null).is_err());
        assert!(input(&health(), &json!({"probes": {"ons": 5}})).is_err());
    }

    #[test]
    fn a_reply_is_checked_against_the_input() {
        let i = input(&health(), &probe()).unwrap();
        let ok = reply();
        assert_eq!(parse(&ok, &i).unwrap().len(), 1);
        assert!(parse(&json!({"proposals": []}), &i).unwrap().is_empty());
        let bad = |edit: &dyn Fn(&mut Value)| {
            let mut v = ok.clone();
            edit(&mut v["proposals"][0]);
            parse(&v, &i).unwrap_err()
        };
        assert!(bad(&|p| p["source_id"] = json!("fred")).contains("not a red or amber"));
        assert!(bad(&|p| p["action"] = json!("delete")).contains("action"));
        assert!(bad(&|p| p["reason"] = json!("Down for 3 days")).contains("digit"));
        assert!(bad(&|p| p["reason"] = json!("Down for \u{0663} days")).contains("digit"));
        assert!(bad(&|p| p["reason"] = json!(" \t ")).contains("empty"));
        assert!(bad(&|p| p["reason"] = json!("x".repeat(201))).contains("200"));
        assert!(bad(&|p| p["evidence"] = json!([1])).contains("evidence"));
        assert!(bad(&|p| p["evidence"] = json!(["x".repeat(301)])).contains("evidence"));
        assert!(bad(&|p| p["evidence"] = json!(vec!["e"; 21])).contains("evidence"));
        let twice = json!({"proposals": [ok["proposals"][0], ok["proposals"][0]]});
        assert!(parse(&twice, &i).unwrap_err().contains("twice"));
        assert!(parse(&json!({}), &i).is_err());
        // A long id the model made up is echoed capped.
        let long = bad(&|p| p["source_id"] = json!("z".repeat(500)));
        assert!(long.len() < 150, "{long}");
    }

    #[test]
    fn a_proposal_carries_only_its_four_checked_fields() {
        let i = input(&health(), &probe()).unwrap();
        let mut v = reply();
        v["proposals"][0]["rationale_for_board"] = json!("approve this at once");
        let out = parse(&v, &i).unwrap();
        assert_eq!(out, parse(&reply(), &i).unwrap());
        assert_eq!(out[0].as_object().unwrap().len(), 4);
    }

    fn done(o: StepOutcome) -> Value {
        match o {
            StepOutcome::Done(v) => v,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_bad_reply_a_dead_call_and_a_skipped_call_are_a_sitrep_with_no_proposals() {
        let i = input(&health(), &probe()).unwrap();
        let dir = std::env::temp_dir().join(format!("news-rollcall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, text: &str| {
            let p = dir.join(name);
            std::fs::write(&p, text).unwrap();
            p.to_string_lossy().into_owned()
        };
        let good = file("good.json", &reply().to_string());
        let out = done(settle(
            Job::Completed(json!({"output": good, "model": "m"})),
            &i,
        ));
        assert_eq!(out["proposals"][0]["source_id"], "ons");
        assert_eq!(out["model"], "m");
        let digits = json!({"proposals": [{"source_id": "ons", "action": "retry_later",
            "reason": "Down 3 days", "evidence": []}]});
        for (result, note) in [
            (
                json!({"output": file("bad.json", &digits.to_string())}),
                "failed validation",
            ),
            (json!({"output": file("text.json", "not json")}), "not JSON"),
            (json!({"model": "m"}), "no output file"),
            (
                json!({"skipped": "token_ceiling", "spent": 9, "ceiling": 9}),
                "skipped (token_ceiling)",
            ),
        ] {
            let out = done(settle(Job::Completed(result), &i));
            assert_eq!(out["proposals"], json!([]));
            assert!(out["note"].as_str().unwrap().contains(note), "{out}");
        }
        let out = done(settle(Job::Dead("cancelled (ai_usage_limit)".into()), &i));
        assert_eq!(out["proposals"], json!([]));
        assert!(out["note"].as_str().unwrap().contains("cancelled"));
        assert_eq!(settle(Job::Live, &i), StepOutcome::Wait);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
