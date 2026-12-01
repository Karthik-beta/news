//! `sources.list` and `usage.history`: the R-tier reads behind Board's Sources and Usage screens.
//! Every figure comes from PostgreSQL by code; nothing is converted (costs stay in the recorded USD
//! estimate, tokens stay tokens) and no secret value is read into a reply, only whether one is set.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use news_core::NewsError;
use news_store::{PgPool, map_err};
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::BTreeMap;

const COST_NOTE: &str = "Estimated cost is an API-equivalent estimate, in USD as recorded when each call ran: not a bill.";
const ERROR_CHARS: usize = 500;

// ---- sources.list -----------------------------------------------------------------------------

/// What one source's rows and the vault say, before it is shaped for the reply.
struct SourceFacts {
    enabled: bool,
    /// `sources.<id>.enabled` in Standing, when set.
    enabled_setting: Option<bool>,
    key_var: Option<String>,
    /// The key as the vault holds it: used only to scrub it from error text and to say it is set.
    key: Option<String>,
    needs_contact: bool,
    contact_set: bool,
    last_success_at: Option<DateTime<Utc>>,
    last_error: Option<(DateTime<Utc>, String, String)>,
}

/// The last fetch's outcome: a failure newer than the last success (or with no success) is `failed`.
fn outcome(ok: Option<DateTime<Utc>>, failed: Option<DateTime<Utc>>) -> &'static str {
    match (ok, failed) {
        (None, None) => "never",
        (Some(ok), Some(bad)) if bad <= ok => "ok",
        (_, Some(_)) => "failed",
        (Some(_), None) => "ok",
    }
}

fn source_item(r: &sqlx::postgres::PgRow, f: SourceFacts) -> Value {
    let key_secret = f.key_var.as_deref().and_then(|v| {
        news_core::secrets::SECRETS
            .iter()
            .find(|s| s.source_env == Some(v))
            .map(|s| s.name)
    });
    let last_fetch_at = f
        .last_success_at
        .into_iter()
        .chain(f.last_error.as_ref().map(|e| e.0))
        .max();
    let outcome = outcome(f.last_success_at, f.last_error.as_ref().map(|e| e.0));
    let last_error = f.last_error.map(|(at, class, message)| {
        // The source's own key, wherever it appears, then URL credentials; cut to a readable length.
        let message = match f.key.as_deref().filter(|k| !k.is_empty()) {
            Some(k) => message.replace(k, "***"),
            None => message,
        };
        let message: String = news_win::redact_urls(&message)
            .chars()
            .take(ERROR_CHARS)
            .collect();
        json!({"at": at, "class": class, "message": message})
    });
    json!({
        "source_id": r.get::<String, _>("source_id"),
        "name": r.get::<String, _>("name"),
        "publisher": r.get::<String, _>("publisher"),
        "source_tier": r.get::<i16, _>("source_tier"),
        "licence": r.get::<String, _>("licence"),
        "attribution": r.get::<String, _>("attribution"),
        "enabled": f.enabled,
        "enabled_setting": f.enabled_setting,
        "needs_key": f.key_var.is_some(),
        "key_secret": key_secret,
        "key_set": f.key_var.is_some().then_some(f.key.is_some()),
        "needs_contact": f.needs_contact,
        "contact_set": f.needs_contact.then_some(f.contact_set),
        "health": r.get::<String, _>("health"),
        "health_reason": r.get::<Option<String>, _>("health_reason"),
        "health_since": r.get::<Option<NaiveDate>, _>("health_since"),
        "last_success_at": f.last_success_at,
        "last_fetch_at": last_fetch_at,
        "last_outcome": outcome,
        "last_error": last_error,
    })
}

/// `sources.list`: every source, with whether its key and contact e-mail are set (never their values).
/// Failures live in the jobs' error history (`fetch_state` keeps only successful fetches).
pub async fn sources_list(db: &PgPool) -> Result<Value, NewsError> {
    let st = news_standing::current(db).await?;
    let contact_set = st
        .text("wire.contact_email")
        .is_some_and(|e| !e.trim().is_empty());
    // Both per-source lookups below are index seeks: `jobs_source_errors` (partial, same kind and
    // errors predicate as the lateral) and `fetch_state_source`, migration 0981. Keep the predicates
    // in step with it.
    let rows = sqlx::query(
        "select s.source_id, s.name, s.publisher, s.source_tier, s.licence, s.attribution, s.enabled,
                s.auth_env, s.requires_contact_email, s.health, s.health_reason, s.health_since,
                (select max(f.last_fetched) from fetch_state f where f.source_id = s.source_id) as last_success_at,
                e.err_at, e.err_class, e.err_message
           from sources s
           left join lateral (
                select (j.errors->0->>'at')::timestamptz as err_at,
                       coalesce(j.errors->0->>'class', '') as err_class,
                       coalesce(j.errors->0->>'message', '') as err_message
                  from jobs j
                 where j.kind in ('source.discover', 'doc.fetch')
                   and j.args->>'source_id' = s.source_id
                   and jsonb_array_length(j.errors) > 0
                 order by j.job_id desc limit 1) e on true
          order by s.source_id",
    )
    .fetch_all(db)
    .await
    .map_err(map_err)?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            let id: String = r.get("source_id");
            let key_var: Option<String> = r.get("auth_env");
            let err_at: Option<DateTime<Utc>> = r.get("err_at");
            let facts = SourceFacts {
                enabled: r.get("enabled"),
                enabled_setting: st.get(&format!("sources.{id}.enabled")).as_bool(),
                key: key_var.as_deref().and_then(news_core::secrets::source_key),
                key_var,
                needs_contact: r.get("requires_contact_email"),
                contact_set,
                last_success_at: r.get("last_success_at"),
                last_error: err_at.map(|at| (at, r.get("err_class"), r.get("err_message"))),
            };
            source_item(r, facts)
        })
        .collect();
    Ok(json!({"items": items}))
}

// ---- usage.history ----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Tot {
    calls: i64,
    tokens_in: i64,
    tokens_out: i64,
    cache_read: i64,
    /// What the cap counts: input + output + cache writes (`ai_calls.tokens`).
    tokens_counted: i64,
    est_cost_usd: f64,
}

impl Tot {
    fn add(&mut self, o: &Tot) {
        self.calls += o.calls;
        self.tokens_in += o.tokens_in;
        self.tokens_out += o.tokens_out;
        self.cache_read += o.cache_read;
        self.tokens_counted += o.tokens_counted;
        self.est_cost_usd += o.est_cost_usd;
    }

    fn json(&self, extra: Option<(&str, Value)>) -> Value {
        let mut v = json!({"calls": self.calls, "tokens_in": self.tokens_in,
            "tokens_out": self.tokens_out, "cache_read": self.cache_read,
            "tokens_counted": self.tokens_counted, "est_cost_usd": self.est_cost_usd});
        if let Some((k, x)) = extra {
            v[k] = x;
        }
        v
    }
}

/// One day, preset, model and step's sums. `preset` is `None` for calls with no run (or whose run is
/// gone).
struct DayPreset {
    day: NaiveDate,
    preset: Option<String>,
    model: String,
    step: String,
    tot: Tot,
}

/// One entry per key, ordered by key, the key under `name`.
fn split<K: Ord + Clone + Into<Value>>(name: &str, m: &BTreeMap<K, Tot>) -> Value {
    Value::Array(
        m.iter()
            .map(|(k, t)| t.json(Some((name, k.clone().into()))))
            .collect(),
    )
}

fn by_preset(m: &BTreeMap<Option<String>, Tot>) -> Value {
    split("preset", m)
}

/// The whole window per preset, per model and per step.
struct Splits {
    presets: Value,
    models: Value,
    steps: Value,
}

/// Every one of the `days` local days ending at `today`, oldest first, zero-filled, with the
/// per-preset split, the period's totals and its per-preset, per-model and per-step splits.
fn fold_usage(rows: &[DayPreset], today: NaiveDate, days: i64) -> (Vec<Value>, Tot, Splits) {
    let (mut all, mut presets) = (Tot::default(), BTreeMap::<Option<String>, Tot>::new());
    let (mut models, mut steps) = (BTreeMap::<&str, Tot>::new(), BTreeMap::<&str, Tot>::new());
    let items = (0..days)
        .map(|i| {
            let day = today - Duration::days(days - 1 - i);
            let (mut sum, mut split) = (Tot::default(), BTreeMap::<Option<String>, Tot>::new());
            for r in rows.iter().filter(|r| r.day == day) {
                sum.add(&r.tot);
                split.entry(r.preset.clone()).or_default().add(&r.tot);
                presets.entry(r.preset.clone()).or_default().add(&r.tot);
                models.entry(&r.model).or_default().add(&r.tot);
                steps.entry(&r.step).or_default().add(&r.tot);
            }
            all.add(&sum);
            let mut v = sum.json(Some(("by_preset", by_preset(&split))));
            v["day"] = json!(day);
            v
        })
        .collect();
    let splits = Splits {
        presets: by_preset(&presets),
        models: split("model", &models),
        steps: split("step", &steps),
    };
    (items, all, splits)
}

/// `usage.history {days}`: Bureau's own AI calls per local day (Rota's time zone), from `ai_calls`.
pub async fn usage_history(db: &PgPool, days: i64, now: DateTime<Utc>) -> Result<Value, NewsError> {
    if !(1..=90).contains(&days) {
        return Err(NewsError::usage("usage.history: days is 1 to 90"));
    }
    let st = news_standing::current(db).await?;
    let tz = news_standing::time_zone(&st);
    let today = now.with_timezone(&tz).date_naive();
    let first = today - Duration::days(days - 1);
    // shortcut: filters on the local date, so it scans `ai_calls` (a few thousand rows a month);
    // add a coarse `at >= first - 1 day` bound if the table grows to millions.
    let rows = sqlx::query(
        "select (c.at at time zone $1)::date as day, r.preset, c.model, c.step,
                count(*)::bigint as calls,
                coalesce(sum(c.tokens_in), 0)::bigint as tokens_in,
                coalesce(sum(c.tokens_out), 0)::bigint as tokens_out,
                coalesce(sum(c.cache_read), 0)::bigint as cache_read,
                coalesce(sum(c.tokens), 0)::bigint as tokens_counted,
                coalesce(sum(c.est_cost_usd), 0)::float8 as est_cost_usd
           from ai_calls c left join runs r on r.run_id = c.run_id
          where (c.at at time zone $1)::date between $2 and $3
          group by 1, 2, 3, 4",
    )
    .bind(tz.name())
    .bind(first)
    .bind(today)
    .fetch_all(db)
    .await
    .map_err(map_err)?;
    let rows: Vec<DayPreset> = rows
        .iter()
        .map(|r| DayPreset {
            day: r.get("day"),
            preset: r.get("preset"),
            model: r.get("model"),
            step: r.get("step"),
            tot: Tot {
                calls: r.get("calls"),
                tokens_in: r.get("tokens_in"),
                tokens_out: r.get("tokens_out"),
                cache_read: r.get("cache_read"),
                tokens_counted: r.get("tokens_counted"),
                est_cost_usd: r.get("est_cost_usd"),
            },
        })
        .collect();
    let (items, totals, splits) = fold_usage(&rows, today, days);
    Ok(json!({
        "days": days,
        "time_zone": tz.name(),
        "cost_note": COST_NOTE,
        "cap_daily_tokens": st.opt_int("quota.bureau_daily_tokens"),
        "reserve_daily_tokens": st.opt_int("quota.reserve_daily_tokens"),
        "items": items,
        "totals": totals.json(None),
        "by_preset": splits.presets,
        "by_model": splits.models,
        "by_step": splits.steps,
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn row(day: &str, preset: Option<&str>, calls: i64, cost: f64) -> DayPreset {
        DayPreset {
            day: d(day),
            preset: preset.map(str::to_owned),
            model: if calls > 1 { "opus" } else { "sonnet" }.to_owned(),
            step: if preset.is_some() { "A3" } else { "A1" }.to_owned(),
            tot: Tot {
                calls,
                tokens_in: calls * 10,
                tokens_out: calls * 5,
                cache_read: calls * 100,
                tokens_counted: calls * 20,
                est_cost_usd: cost,
            },
        }
    }

    #[test]
    fn a_failure_newer_than_the_last_success_is_failed() {
        let t = |s: &str| Some(s.parse::<DateTime<Utc>>().unwrap());
        let (a, b) = (t("2026-12-01T10:00:00Z"), t("2026-12-01T11:00:00Z"));
        assert_eq!(outcome(None, None), "never");
        assert_eq!(outcome(a, None), "ok");
        assert_eq!(outcome(None, a), "failed");
        assert_eq!(outcome(a, b), "failed");
        assert_eq!(outcome(b, a), "ok");
    }

    #[test]
    fn days_are_oldest_first_and_zero_filled() {
        let rows = [
            row("2026-11-29", Some("edition"), 2, 0.5),
            row("2026-11-29", Some("flash"), 1, 0.25),
            row("2026-12-01", None, 4, 1.0),
            // Outside the window: ignored.
            row("2026-11-20", Some("edition"), 9, 9.0),
        ];
        let (items, all, splits) = fold_usage(&rows, d("2026-12-01"), 3);
        let presets = splits.presets;
        // Per model and per step over the window, by name; the day outside it counts nowhere.
        let pairs = |v: &Value, k: &str| -> Vec<(String, i64)> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    (
                        x[k].as_str().unwrap().to_owned(),
                        x["calls"].as_i64().unwrap(),
                    )
                })
                .collect()
        };
        assert_eq!(
            pairs(&splits.models, "model"),
            [("opus".to_owned(), 6), ("sonnet".to_owned(), 1)]
        );
        assert_eq!(
            pairs(&splits.steps, "step"),
            [("A1".to_owned(), 4), ("A3".to_owned(), 3)]
        );
        assert_eq!(splits.models[0]["est_cost_usd"], 1.5);
        let days: Vec<_> = items.iter().map(|i| i["day"].as_str().unwrap()).collect();
        assert_eq!(days, ["2026-11-29", "2026-11-30", "2026-12-01"]);
        assert_eq!(items[0]["calls"], 3);
        assert_eq!(items[0]["tokens_in"], 30);
        assert_eq!(items[0]["est_cost_usd"], 0.75);
        assert_eq!(items[0]["by_preset"].as_array().unwrap().len(), 2);
        assert_eq!(items[1]["calls"], 0);
        assert_eq!(items[1]["by_preset"], json!([]));
        assert_eq!(items[2]["by_preset"][0]["preset"], Value::Null);
        assert_eq!(all.calls, 7);
        assert_eq!(all.tokens_counted, 140);
        // The period split: calls with no run come first, then presets by name.
        let p: Vec<_> = presets
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["preset"].clone(), p["calls"].as_i64().unwrap()))
            .collect();
        assert_eq!(
            p,
            [(Value::Null, 4), (json!("edition"), 2), (json!("flash"), 1)]
        );
    }
}
