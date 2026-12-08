//! Bank of England official Bank Rate (HTML). No key, no contact e-mail.
//!
//! The Bank's "Bank Rate history and data" page lists series `IUDBEDR` as a table of `Date Changed` and
//! `Rate`, newest first, one row per date a new rate took effect (like the Bank of Canada's `B114039`).
//! The database's CSV endpoints (`/boeapps/iadb`, `_iadb-FromShowColumns.asp`) are disallowed in the
//! Bank's robots.txt (recorded 3 Dec 2026), so this page, which is not, is the source. The date keeps the
//! Bank's own label (`05 Nov 26`); the rate keeps its digits (`4.00`). The table states no unit: it is
//! the chart axis label on the same page (`Bank Rate %`), which the parse requires. The page states no
//! update time, so the vintage is the fetch time. The page's bytes change on every request (the
//! markup is dynamic), so discovery compares the newest row, not a hash of the page.

use serde_json::json;

use news_ledger::{Draft, PeriodType};

use crate::util::{find, shape, value_err};
use crate::{
    CandidateDraft, Connector, Cx, Discovery, EntityRef, ItemRef, ParseError, Parsed, Request,
    Snapshot,
};
use chrono::NaiveDate;

pub const ID: &str = "boe-bank-rate";
pub const PARSER_VERSION: u32 = 1;
const SERIES: &str = "IUDBEDR";
const PAGE: &str = "https://www.bankofengland.co.uk/boeapps/database/Bank-Rate.asp";
/// Rows kept: the newest, so a re-fetch adds few points (the Valet connector does the same).
const HISTORY: usize = 12;
const UNIT: &str = "Percent";
const AXIS: &str = "axis=Bank Rate %25";
/// The bank as the `cb-boe` Stringer records it (`centralbank.rs`), so both candidates share the entity.
const BANK: (&str, &str, &str) = ("cb", "boe", "Bank of England");

pub struct BoeBankRate;

/// The table's rows as published, newest first: `(date label, rate text)`.
fn rows(html: &str) -> Result<Vec<(String, String)>, ParseError> {
    let at = html
        .find("id=\"stats-table\"")
        .ok_or_else(|| shape("#stats-table", "no Bank Rate table"))?;
    let table = html[at..].split("</table>").next().unwrap_or_default();
    let cells: Vec<String> = table
        .split("<td")
        .skip(1)
        .map(|c| {
            let c = c.split_once('>').map_or("", |(_, t)| t);
            c.split("</td>")
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned()
        })
        .collect();
    if cells.is_empty() || !cells.len().is_multiple_of(2) {
        return Err(shape(
            "#stats-table td",
            format!("{} cells, expected date and rate pairs", cells.len()),
        ));
    }
    Ok(cells
        .chunks(2)
        .map(|p| (p[0].clone(), p[1].clone()))
        .collect())
}

impl Connector for BoeBankRate {
    fn id(&self) -> &'static str {
        ID
    }
    fn source_id(&self) -> &'static str {
        ID
    }
    fn parser_version(&self) -> u32 {
        PARSER_VERSION
    }
    fn default_tracked(&self) -> Vec<String> {
        vec![SERIES.into()]
    }

    fn discovery_requests(&self, cx: &Cx, _cursor: Option<&str>) -> Vec<Request> {
        if cx.tracked(ID).iter().any(|t| t == SERIES) {
            vec![Request::html(PAGE)]
        } else {
            Vec::new()
        }
    }

    fn parse_discovery(
        &self,
        _cx: &Cx,
        cursor: Option<&str>,
        snaps: &[Snapshot],
    ) -> Result<Discovery, ParseError> {
        let mut out = Discovery {
            next_cursor: cursor.map(str::to_owned),
            ..Discovery::default()
        };
        let Some(snap) = snaps.iter().find(|s| s.url == PAGE) else {
            return Ok(out); // 304 or not requested
        };
        let html = String::from_utf8_lossy(&snap.bytes);
        let Some((date, rate)) = rows(&html)?.into_iter().next() else {
            return Err(shape("#stats-table", "no rows"));
        };
        let newest = format!("{date}|{rate}");
        if cursor == Some(newest.as_str()) {
            return Ok(out);
        }
        out.next_cursor = Some(newest);
        out.refs.push(ItemRef {
            source_id: ID.into(),
            kind: format!("{ID}.series"),
            key: SERIES.into(),
            url: PAGE.into(),
            event_key_hint: None,
            published_at: Some(snap.fetched_at),
            title: None,
            meta: json!({}),
        });
        Ok(out)
    }

    fn fetch_requests(&self, item: &ItemRef) -> Vec<Request> {
        if item.key == SERIES {
            vec![Request::html(PAGE)]
        } else {
            Vec::new()
        }
    }

    fn parse(&self, item: &ItemRef, snaps: &[Snapshot]) -> Result<Parsed, ParseError> {
        if item.key != SERIES {
            return Err(shape("$.key", format!("{} is not followed", item.key)));
        }
        let snap = find(snaps, PAGE)?;
        let html = String::from_utf8_lossy(&snap.bytes);
        if !html.contains(AXIS) {
            return Err(shape(
                "chart axis",
                "the page no longer states the unit (%)",
            ));
        }
        let series_key = format!("{ID}:{SERIES}");
        let mut out = Parsed::default();
        let mut previous: Option<NaiveDate> = None;
        let mut newest: Option<String> = None;
        for (i, (label, text)) in rows(&html)?.into_iter().enumerate() {
            let locator = json!({
                "kind": "html", "path": format!("#stats-table tbody tr[{i}] td[1]"),
                "series": SERIES, "date": label,
            });
            let path = format!("#stats-table tbody tr[{i}]");
            let day = NaiveDate::parse_from_str(&label, "%d %b %y")
                .map_err(|e| value_err(&path, format!("date {label:?}: {e}")))?;
            // Newest first: an out-of-order date means a two-digit year read into the wrong century.
            if previous.is_some_and(|p| day >= p) {
                return Err(value_err(&path, format!("date {label:?} is not older")));
            }
            previous = Some(day);
            if i >= HISTORY {
                continue; // still checked above, not stored
            }
            let point = Draft {
                context: vec![],
                series_key: series_key.clone(),
                entity: Some(("iso3166".into(), "GB".into())),
                concept: SERIES.into(),
                label: "Official Bank Rate".into(),
                value_text: text,
                unit: UNIT.into(),
                currency: None,
                scale: None,
                decimals: None,
                period_label: label,
                period_start: Some(day),
                period_end: Some(day),
                period_type: PeriodType::Duration,
                fiscal_year: None,
                fiscal_period: None,
                seasonal_adj: None,
                vintage: snap.fetched_at,
                snapshot_sha: snap.sha256,
                locator,
                parser: self.parser(),
            }
            .build()
            .map_err(|e| value_err(&path, e))?;
            if newest.is_none() {
                newest = Some(point.dp_id.clone());
            }
            out.points.push(point);
        }
        if let Some(dp) = newest {
            // No event key, as with the Valet target: the rate is dated the day it took effect, and Taster
            // joins it to the `cb-boe` statement's `policy:boe:<decision_date>` story by the shared entity.
            out.candidates.push(CandidateDraft {
                event_key: None,
                url: item.url.clone(),
                title: format!("{SERIES}, {}", out.points[0].period_label),
                published_at: item.published_at,
                rule_key: "family:policy_rate".into(),
                dp_ids: vec![dp],
                entity: Some((BANK.0.into(), BANK.1.into())),
                lead: None,
            });
            out.entities.push(EntityRef {
                scheme: BANK.0.into(),
                value: BANK.1.into(),
                kind: "central_bank".into(),
                name: BANK.2.into(),
            });
        }
        out.entities.push(EntityRef {
            scheme: "iso3166".into(),
            value: "GB".into(),
            kind: "country".into(),
            name: "United Kingdom".into(),
        });
        Ok(out)
    }
}
