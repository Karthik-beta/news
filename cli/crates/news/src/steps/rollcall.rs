//! Rollcall's proposals draft (Bureau §8.7 step 3, A11), the one Rollcall step built so far: the health,
//! probe, approval and apply steps are #16's.
//!
//! An AI batch of one, like Frontpage's curator: code builds the input from the `health` and `probe`
//! steps' outputs, Ghost runs `claude -p` with no tools and the skill (`news-rollcall`) as the call's
//! cached prefix, and code validates what comes back. The input is data only; error messages and page
//! titles in it came from outside servers and never reach the prefix.
//!
//! What the earlier steps must output (the shape #16's steps produce):
//! * `health`: `{"sources": [{"source_id", "status", "last_success", "error_classes", "late_events",
//!   "parse_failure_rate", "baseline_rate", "quota", "failing_fixtures"}, …]}`, every measured source;
//! * `probe`: `{"probes": {"<source_id>": {"ok", "http_status", "error_class", "robots_changed"}}}`.

use super::pipeline::{Job, job, queue_once, step_prefix};
use super::{Ctx, Unset, db_err};
use news_chief::BoxFut;
use news_chief::driver::{Handlers, StepCx, StepError, StepHandler, StepOutcome};
use news_dispatch::queue::NewJob;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The schema Ghost holds the proposals to.
const SCHEMA: &str = "contracts/cli/rollcall-proposals.v1.schema.json";
const STEP: &str = "rollcall.proposals";

struct Proposals(Arc<Ctx>);

pub fn register(h: Handlers, ctx: Arc<Ctx>) -> Handlers {
    h.with(STEP, Arc::new(Proposals(ctx)))
}

pub(super) fn register_unset(h: Handlers, unset: Arc<Unset>) -> Handlers {
    h.with(STEP, unset)
}

/// The skill's input: the red and amber sources from `health`, each with its probe result (`null` when
/// it was not probed).
pub fn input(health: &Value, probe: &Value) -> Value {
    let sources: Vec<Value> = health["sources"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|s| matches!(s["status"].as_str(), Some("red" | "amber")))
        .map(|s| {
            let mut s = s.clone();
            s["probe"] = s["source_id"]
                .as_str()
                .map_or(Value::Null, |id| probe["probes"][id].clone());
            s
        })
        .collect();
    json!({ "sources": sources })
}

/// The proposals in a reply, or why it is not one: ids must be in the input (once each), the action
/// one of three, the reason at most 200 characters without a digit, the evidence strings.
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
    for p in list {
        let id = p["source_id"].as_str().unwrap_or_default();
        let reason = p["reason"].as_str().unwrap_or_default();
        if !ids.contains(id) || !seen.insert(id) {
            return Err(format!(
                "{id:?} is not a red or amber source here, or is proposed twice"
            ));
        }
        if !matches!(
            p["action"].as_str(),
            Some("disable" | "retry_later" | "dev_task")
        ) {
            return Err(format!(
                "{id}: the action is not disable, retry_later or dev_task"
            ));
        }
        if reason.is_empty()
            || reason.chars().count() > 200
            || reason.chars().any(|c| c.is_ascii_digit())
        {
            return Err(format!(
                "{id}: the reason is empty, over 200 characters or has a digit"
            ));
        }
        if !p["evidence"]
            .as_array()
            .is_some_and(|e| e.iter().all(Value::is_string))
        {
            return Err(format!("{id}: the evidence is not a list of strings"));
        }
    }
    Ok(list.clone())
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

async fn run(ctx: &Ctx, cx: &StepCx) -> Result<StepOutcome, StepError> {
    let null = Value::Null;
    let input = input(
        cx.outputs.get("health").unwrap_or(&null),
        cx.outputs.get("probe").unwrap_or(&null),
    );
    if input["sources"].as_array().is_none_or(Vec::is_empty) {
        return Ok(none("no red or amber source"));
    }
    let key = format!("rollcall:proposals:{}", rounds(cx).await?);
    let result = match job(cx, &key).await? {
        None => {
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
        }
        Some(Job::Live) => return Ok(StepOutcome::Wait),
        Some(Job::Dead(state)) => return Ok(none(&format!("the proposals call was {state}"))),
        Some(Job::Completed(r)) => r,
    };
    let reply: Result<Value, String> = result["output"]
        .as_str()
        .ok_or_else(|| "the call left no output file".to_owned())
        .and_then(|p| std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}")))
        .and_then(|t| serde_json::from_str(&t).map_err(|e| format!("not JSON: {e}")));
    match reply.and_then(|r| parse(&r, &input)) {
        Ok(list) => {
            let n = list.len();
            Ok(StepOutcome::Done(json!({
                "proposals": list, "model": result["model"], "wrap": {"proposals": n},
            })))
        }
        Err(why) => Ok(none(&format!("the proposals failed validation: {why}"))),
    }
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
        json!({"sources": [
            {"source_id": "ons", "status": "red", "failing_fixtures": ["a.json"]},
            {"source_id": "fred", "status": "green"},
            {"source_id": "bls", "status": "amber"},
        ]})
    }

    fn probe() -> Value {
        json!({"probes": {"ons": {"ok": false, "http_status": "404"}}})
    }

    #[test]
    fn the_input_is_the_red_and_amber_sources_with_their_probes() {
        let i = input(&health(), &probe());
        let ids: Vec<&str> = i["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["source_id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["ons", "bls"]);
        assert_eq!(i["sources"][0]["probe"]["http_status"], "404");
        assert!(i["sources"][1]["probe"].is_null());
        assert_eq!(input(&Value::Null, &Value::Null), json!({"sources": []}));
    }

    #[test]
    fn a_reply_is_checked_against_the_input() {
        let i = input(&health(), &probe());
        let ok = json!({"proposals": [{"source_id": "ons", "action": "dev_task",
            "reason": "The parser no longer reads the new layout", "evidence": ["fixture: a.json"]}]});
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
        assert!(bad(&|p| p["reason"] = json!("x".repeat(201))).contains("200"));
        assert!(bad(&|p| p["evidence"] = json!([1])).contains("evidence"));
        let twice = json!({"proposals": [ok["proposals"][0], ok["proposals"][0]]});
        assert!(parse(&twice, &i).unwrap_err().contains("twice"));
        assert!(parse(&json!({}), &i).is_err());
    }
}
