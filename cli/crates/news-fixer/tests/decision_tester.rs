//! Tester's edge cases for the decision change (fixture sign-off, sixth round): which stories read a
//! policy decision's change as the rate it replaced (`Replaced`). Deterministic: the recorded
//! fixtures of the Bank of Canada (Valet B114039, newest observation effective 29 October 2026,
//! 2.25 → 2.50), the Fed's target range (FRED DFEDTARU) and Bank Rate (Bank of England); a hold's zero
//! from a daily row (Fed), the bank's statement title (BoC, BoE) or its statement's first sentence (ECB).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use news_connectors::{Cx, ItemRef, Parsed, Snapshot, connector};
use news_core::brief::Action;
use news_fixer::build::Built;
use news_fixer::context;
use news_fixer::inputs::{Inputs, Point};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn fixture(path: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../news-connectors/tests/fixtures")
        .join(path);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 18, 6, 0, 0).unwrap()
}

fn snap(url: &str, bytes: Vec<u8>) -> Snapshot {
    Snapshot {
        url: url.to_owned(),
        sha256: [7; 32],
        fetched_at: at(),
        content_type: None,
        bytes,
    }
}

fn valet() -> Parsed {
    let conn = connector("boc-valet").unwrap();
    let c = Cx {
        today: NaiveDate::from_ymd_opt(2026, 11, 18).unwrap(),
        sec_ciks: vec![],
        fred_series: vec![],
        bls_series: vec![],
        tracked: [("boc-valet".to_owned(), vec!["B114039".to_owned()])]
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
    };
    let req = &conn.discovery_requests(&c, None)[0];
    let d = conn
        .parse_discovery(
            &c,
            None,
            &[snap(&req.url, fixture("boc-valet/B114039-probe.json"))],
        )
        .unwrap();
    let item = &d.refs[0];
    let fetch = &conn.fetch_requests(item)[0];
    conn.parse(
        item,
        &[snap(&fetch.url, fixture("boc-valet/B114039-history.json"))],
    )
    .unwrap()
}

fn story(page_type: &str, event_key: &str) -> Inputs {
    let p = valet();
    let c = p.candidates.first().unwrap();
    Inputs {
        story_id: 91000,
        event_key: Some(event_key.to_owned()),
        page_type: page_type.into(),
        tier: 1,
        action: Action::New,
        categories: vec!["economy".into(), "monetary-policy".into()],
        entities: Vec::new(),
        points: c
            .dp_ids
            .iter()
            .map(|id| Point::from(p.points.iter().find(|d| &d.dp_id == id).unwrap()))
            .collect(),
        history: p.points.iter().map(Point::from).collect(),
        documents: Vec::new(),
        images: Vec::new(),
        related: Vec::new(),
        statements: Vec::new(),
    }
}

fn comparisons(b: &Built) -> Vec<String> {
    b.refs
        .derived
        .values()
        .map(|d| {
            d.guard["comparison"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

fn no_move_lines(b: &Built) -> bool {
    b.refs
        .context
        .values()
        .all(|c| c.rule != context::FIRST_HIKE_SINCE && c.rule != context::FIRST_CUT_SINCE)
}

#[test]
fn the_banks_source_id_form_of_the_key_reads_the_same_move() {
    // Taster keys statements by source (`cb-boc`); the Ledger's helper by bank (`boc`). Both are the BoC.
    let short = news_fixer::brief(&story("policy-decision", "policy:boc:2026-10-28")).unwrap();
    let long = news_fixer::brief(&story("policy-decision", "policy:cb-boc:2026-10-28")).unwrap();
    assert_eq!(comparisons(&short), ["replaced"]);
    assert_eq!(comparisons(&long), ["replaced"]);
    assert_eq!(
        short.refs.derived.keys().collect::<Vec<_>>(),
        long.refs.derived.keys().collect::<Vec<_>>()
    );
}

#[test]
fn a_rate_that_takes_effect_on_the_decision_day_itself_is_its_move() {
    // The window is the decision day and the day after: 29 October announced and effective the same day.
    let b = news_fixer::brief(&story("policy-decision", "policy:boc:2026-10-29")).unwrap();
    assert_eq!(comparisons(&b), ["replaced"]);
    let d = b.refs.derived.values().next().unwrap();
    assert_eq!(d.formula, "pp_change");
}

#[test]
fn another_banks_decision_never_reads_this_series_as_its_rate() {
    // A Bank of England decision on the same day: B114039 is not its rate series, so no `Replaced`, and the
    // single-day observations are not adjacent periods, so no `Sequential` change either.
    let b = news_fixer::brief(&story("policy-decision", "policy:boe:2026-10-28")).unwrap();
    assert!(
        !comparisons(&b).iter().any(|c| c == "replaced"),
        "{:?}",
        comparisons(&b)
    );
}

#[test]
fn only_a_policy_decision_page_reads_the_replaced_rate() {
    // The same story key on a news story page: not a decision block, so no `Replaced` and no move line.
    let b = news_fixer::brief(&story("news-story", "policy:boc:2026-10-28")).unwrap();
    assert!(
        !comparisons(&b).iter().any(|c| c == "replaced"),
        "{:?}",
        comparisons(&b)
    );
}

#[test]
fn a_key_without_a_valid_date_derives_nothing_as_the_decisions_move() {
    for key in [
        "policy:boc:2026-13-01",
        "policy:boc",
        "policy:",
        "macro:ca.rate:2026-10",
    ] {
        let b = news_fixer::brief(&story("policy-decision", key)).unwrap();
        assert!(
            !comparisons(&b).iter().any(|c| c == "replaced"),
            "{key}: {:?}",
            comparisons(&b)
        );
        // The rate itself is always there.
        assert!(!b.brief.facts.is_empty(), "{key}");
    }
}

#[test]
fn a_hold_a_week_later_keeps_the_rate_and_no_change_or_move_line() {
    let b = news_fixer::brief(&story("policy-decision", "policy:boc:2026-11-05")).unwrap();
    assert!(b.refs.derived.is_empty(), "{:?}", b.refs.derived);
    assert!(no_move_lines(&b));
    assert!(b.brief.facts.iter().all(|f| f.derived.is_none()));
}

// ---------------------------------------------------------------- the other two banks of RATE_SERIES

/// The Fed's target range, upper bound (FRED DFEDTARU, daily): 4.00 on 27 and 28 October 2026, 3.75 from
/// the 29th (the cut decided on the 28th took effect the next day), vintage 31 October.
fn fed() -> Parsed {
    let conn = connector("fred").unwrap();
    let item = news_connectors::ItemRef {
        source_id: "fred".into(),
        kind: "fred.series".into(),
        key: "DFEDTARU".into(),
        url: "https://fred.stlouisfed.org/series/DFEDTARU".into(),
        event_key_hint: None,
        published_at: Some(Utc.with_ymd_and_hms(2026, 10, 31, 0, 0, 0).unwrap()),
        title: None,
        meta: serde_json::json!({"vintage": "2026-10-31"}),
    };
    let reqs = conn.fetch_requests(&item);
    conn.parse(
        &item,
        &[
            snap(&reqs[0].url, fixture("fred/series-DFEDTARU.json")),
            snap(&reqs[1].url, fixture("fred/observations-DFEDTARU.json")),
        ],
    )
    .unwrap()
}

/// A policy-decision story on a series whose story point is the observation dated `point_day`.
fn on_day(p: &Parsed, event_key: &str, point_day: &str) -> Inputs {
    let a = p
        .points
        .iter()
        .find(|d| d.period_end.map(|e| e.to_string()).as_deref() == Some(point_day))
        .unwrap_or_else(|| panic!("no observation dated {point_day}"));
    Inputs {
        story_id: 91001,
        event_key: Some(event_key.to_owned()),
        page_type: "policy-decision".into(),
        tier: 1,
        action: Action::New,
        categories: vec!["economy".into(), "monetary-policy".into()],
        entities: Vec::new(),
        points: vec![Point::from(a)],
        history: p.points.iter().map(Point::from).collect(),
        documents: Vec::new(),
        images: Vec::new(),
        related: Vec::new(),
        statements: Vec::new(),
    }
}

fn values(b: &Built) -> Vec<String> {
    b.refs.derived.values().map(|d| d.value.clone()).collect()
}

#[test]
fn a_fed_cut_on_the_daily_range_reads_as_the_rate_it_replaced() {
    // FOMC of 28 October: the story's point is the first day of the new range (29 October, the day after).
    let b = news_fixer::brief(&on_day(&fed(), "policy:fed:2026-10-28", "2026-10-29")).unwrap();
    assert_eq!(comparisons(&b), ["replaced"]);
    assert_eq!(values(&b), ["-0.25"]);
}

#[test]
fn a_fed_hold_on_the_daily_range_reads_as_no_change_not_as_the_last_move() {
    // A daily series has a row for a hold too: the day after a decision of the 29th, 3.75 against 3.75.
    let b = news_fixer::brief(&on_day(&fed(), "policy:fed:2026-10-29", "2026-10-30")).unwrap();
    assert_eq!(comparisons(&b), ["replaced"]);
    assert_eq!(values(&b), ["0.00"]);
    assert!(no_move_lines(&b));
    // The zero records where the hold showed: the row for the day a new rate would take effect (ADR 0018).
    let d = b.refs.derived.values().next().unwrap();
    assert_eq!(d.guard["hold_signal"], "series_row");
}

#[test]
fn a_zero_on_the_decision_day_itself_is_no_hold_signal() {
    // Decision of 30 October: its row (3.75, as on the 29th) still shows the rate before any new one takes
    // effect on the 31st, so the zero is no hold signal and nothing is derived, not an "Unchanged".
    let b = news_fixer::brief(&on_day(&fed(), "policy:fed:2026-10-30", "2026-10-30")).unwrap();
    assert!(b.refs.derived.is_empty(), "{:?}", b.refs.derived);
    assert!(no_move_lines(&b));
}

#[test]
fn a_move_records_no_hold_signal() {
    let b = news_fixer::brief(&on_day(&fed(), "policy:fed:2026-10-28", "2026-10-29")).unwrap();
    assert!(
        b.refs
            .derived
            .values()
            .all(|d| d.guard.get("hold_signal").is_none())
    );
}

// ------------------------------------------------------------------------------------ the ECB

/// The ECB's deposit facility rate (FM.DFR, "date of changes"): 2.25 from 17 June 2026, 2.50 from Wednesday
/// 16 September 2026 (the decision of Thursday the 10th).
fn ecb() -> Parsed {
    let conn = connector("ecb").unwrap();
    let c = Cx {
        today: NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
        sec_ciks: vec![],
        fred_series: vec![],
        bls_series: vec![],
        tracked: [("ecb".to_owned(), vec!["FM.DFR".to_owned()])]
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
    };
    let req = &conn.discovery_requests(&c, None)[0];
    let d = conn
        .parse_discovery(
            &c,
            None,
            &[snap(&req.url, fixture("ecb/FM.DFR-probe.json"))],
        )
        .unwrap();
    let item = &d.refs[0];
    let fetch = &conn.fetch_requests(item)[0];
    conn.parse(
        item,
        &[snap(&fetch.url, fixture("ecb/FM.DFR-history.json"))],
    )
    .unwrap()
}

#[test]
fn an_ecb_rate_effective_the_wednesday_after_reads_as_the_rate_it_replaced() {
    // Six days after the decision: outside the day-or-next window, on the ECB's own effective day.
    let b = news_fixer::brief(&on_day(&ecb(), "policy:ecb:2026-09-10", "2026-09-16")).unwrap();
    assert_eq!(comparisons(&b), ["replaced"]);
    assert_eq!(values(&b), ["0.25"]);
    let b = news_fixer::brief(&on_day(&ecb(), "policy:cb-ecb:2026-09-10", "2026-09-16")).unwrap();
    assert_eq!(comparisons(&b), ["replaced"]);
}

#[test]
fn an_ecb_rate_on_any_other_day_is_not_the_decisions_move() {
    for key in [
        // Dated the decision day: the day-or-next window would take it, the ECB's rule does not.
        "policy:ecb:2026-09-16",
        // A meeting a week earlier (effective the 9th), and a hold six weeks later (no row for a hold, so no
        // hold signal and no zero).
        "policy:ecb:2026-09-03",
        "policy:ecb:2026-10-29",
    ] {
        let b = news_fixer::brief(&on_day(&ecb(), key, "2026-09-16")).unwrap();
        assert!(b.refs.derived.is_empty(), "{key}: {:?}", b.refs.derived);
        assert!(no_move_lines(&b), "{key}");
    }
}

#[test]
fn a_fed_point_two_days_after_the_decision_is_not_its_move() {
    // Recorded behaviour (SIGNOFF.md sixth round, O-15): when the story's point of a daily series is dated
    // after the window, nothing is derived, so the block states no change rather than a wrong one.
    let b = news_fixer::brief(&on_day(&fed(), "policy:fed:2026-10-28", "2026-10-30")).unwrap();
    assert!(b.refs.derived.is_empty(), "{:?}", b.refs.derived);
    assert!(no_move_lines(&b));
}

/// Bank Rate as the Bank of England publishes it: 4.00 from 5 November 2026, 3.75 from 18 December 2025.
fn boe() -> Parsed {
    let conn = connector("boe-bank-rate").unwrap();
    let c = Cx {
        today: NaiveDate::from_ymd_opt(2026, 11, 18).unwrap(),
        sec_ciks: vec![],
        fred_series: vec![],
        bls_series: vec![],
        tracked: [("boe-bank-rate".to_owned(), vec!["IUDBEDR".to_owned()])]
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
    };
    let page = snap(
        "https://www.bankofengland.co.uk/boeapps/database/Bank-Rate.asp",
        fixture("boe-bank-rate/bank-rate.html"),
    );
    let d = conn
        .parse_discovery(&c, None, std::slice::from_ref(&page))
        .unwrap();
    conn.parse(&d.refs[0], std::slice::from_ref(&page)).unwrap()
}

#[test]
fn a_boe_rise_effective_on_the_decision_day_reads_as_the_rate_it_replaced() {
    let b = news_fixer::brief(&on_day(&boe(), "policy:boe:2026-11-05", "2026-11-05")).unwrap();
    assert_eq!(comparisons(&b), ["replaced"]);
    assert_eq!(values(&b), ["0.25"]);
}

#[test]
fn a_boe_hold_six_weeks_later_never_reads_the_november_rise() {
    let b = news_fixer::brief(&on_day(&boe(), "policy:boe:2026-12-17", "2026-11-05")).unwrap();
    assert!(b.refs.derived.is_empty(), "{:?}", b.refs.derived);
    assert!(no_move_lines(&b));
}

// ------------------------------------------------------------- a hold from the bank's statement

/// A hold on a change-dated series as `news_fixer::db::load` reads it: the newest row on or before the
/// decision is the story's point, the history stops there, and the bank's statement title is in the story.
fn held(p: &Parsed, event_key: &str, point_day: &str, title: &str) -> Inputs {
    let mut i = on_day(p, event_key, point_day);
    let day = point_day.parse::<NaiveDate>().unwrap();
    i.history.retain(|h| h.period_end <= Some(day));
    i.statements = vec![title.to_owned()];
    i
}

/// The recorded feed titles (`centralbank/boc-feed.xml`, `boe-feed.xml`).
const BOC_HOLD: &str = "Bank of Canada maintains the policy rate at 2¼%";
const BOE_HOLD: &str =
    "Bank rate maintained at 3.75% - September 2026 Monetary Policy Summary and Minutes";
const BOE_RISE: &str =
    "Bank rate increased to 4% - November 2026 Monetary Policy Summary and Minutes";

/// `zero` at the series' own precision (Valet and Bank Rate write two decimals, the ECB one).
fn statement_zero(b: &Built, zero: &str) {
    assert_eq!(comparisons(b), ["replaced"]);
    assert_eq!(values(b), [zero]);
    assert!(no_move_lines(b));
    let d = b.refs.derived.values().next().unwrap();
    assert_eq!(d.guard["hold_signal"], "statement");
    // The rate in force before and after the decision is one row.
    assert_eq!(d.inputs[0], d.inputs[1]);
}

#[test]
fn a_boc_hold_reads_as_no_change_from_its_statement() {
    // 2 September 2026, "maintains": the rate in force is 2.25, effective 30 October 2025.
    let i = held(&valet(), "policy:boc:2026-09-02", "2025-10-30", BOC_HOLD);
    statement_zero(&news_fixer::brief(&i).unwrap(), "0.00");
}

#[test]
fn a_boe_hold_reads_as_no_change_from_its_statement() {
    // 17 September 2026, "maintained": Bank Rate 3.75, effective 18 December 2025.
    let i = held(&boe(), "policy:boe:2026-09-17", "2025-12-18", BOE_HOLD);
    statement_zero(&news_fixer::brief(&i).unwrap(), "0.00");
}

#[test]
fn no_zero_without_a_statement_that_says_hold() {
    for i in [
        // A title naming a move, on a date the series shows none: no signal, so nothing.
        held(&boe(), "policy:boe:2026-09-17", "2025-12-18", BOE_RISE),
        // No statement in the story.
        Inputs {
            statements: Vec::new(),
            ..held(&boe(), "policy:boe:2026-09-17", "2025-12-18", BOE_HOLD)
        },
        // The ECB's title says nothing about the rate: with no lead stored, its holds keep no change line.
        held(
            &ecb(),
            "policy:ecb:2026-10-29",
            "2026-09-16",
            "Monetary policy decisions",
        ),
        // An ECB statement that says it raised, on a date the series shows no move: no signal, so nothing.
        held(
            &ecb(),
            "policy:ecb:2026-10-29",
            "2026-09-16",
            &ecb_lead("centralbank/ecb-decisions-20260910.html"),
        ),
    ] {
        let b = news_fixer::brief(&i).unwrap();
        assert!(b.refs.derived.is_empty(), "{:?}", b.refs.derived);
        assert!(no_move_lines(&b));
    }
}

#[test]
fn a_move_in_the_data_wins_over_a_statement_that_says_hold() {
    // Bank Rate moved on 5 November 2026: the series' move stands and no hold is recorded.
    let i = held(&boe(), "policy:boe:2026-11-05", "2026-11-05", BOE_HOLD);
    let b = news_fixer::brief(&i).unwrap();
    assert_eq!(values(&b), ["0.25"]);
    assert!(
        b.refs
            .derived
            .values()
            .all(|d| d.guard.get("hold_signal").is_none())
    );
}

/// The lead the `cb-ecb` Stringer keeps from a recorded ECB decision page (its first sentence).
fn ecb_lead(page: &str) -> String {
    let conn = connector("cb-ecb").unwrap();
    let item = ItemRef {
        source_id: "cb-ecb".into(),
        kind: "cb.statement".into(),
        key: page.into(),
        url: "https://www.ecb.europa.eu/press/pr/date/2026/html/decision.en.html".into(),
        event_key_hint: None,
        published_at: None,
        title: None,
        meta: serde_json::json!({}),
    };
    let p = conn
        .parse(&item, &[snap(&item.url, fixture(page))])
        .unwrap();
    p.candidates[0].lead.clone().unwrap()
}

#[test]
fn an_ecb_hold_reads_as_no_change_from_its_statements_first_sentence() {
    // 29 October 2026, "keep the three key ECB interest rates unchanged": the deposit facility rate in force is
    // 2.50, effective Wednesday 16 September; no row on 4 November, the Wednesday after.
    let lead = ecb_lead("centralbank/ecb-decisions-20261029.html");
    let i = held(&ecb(), "policy:ecb:2026-10-29", "2026-09-16", &lead);
    statement_zero(&news_fixer::brief(&i).unwrap(), "0.0");
}

#[test]
fn an_ecb_move_reads_from_the_data_whatever_the_statement_says() {
    // 10 September 2026: the rise effective the 16th stands, with its own statement ("raise") or a hold's.
    for page in [
        "centralbank/ecb-decisions-20260910.html",
        "centralbank/ecb-decisions-20261029.html",
    ] {
        let i = held(
            &ecb(),
            "policy:ecb:2026-09-10",
            "2026-09-16",
            &ecb_lead(page),
        );
        let b = news_fixer::brief(&i).unwrap();
        assert_eq!(comparisons(&b), ["replaced"], "{page}");
        assert_eq!(values(&b), ["0.25"], "{page}");
        assert!(
            b.refs
                .derived
                .values()
                .all(|d| d.guard.get("hold_signal").is_none()),
            "{page}"
        );
    }
}
