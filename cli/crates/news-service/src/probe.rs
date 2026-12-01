//! `news sources probe` and the Hotline's `sources.probe` (R tier): one live discovery call through the
//! Runner for one source, writing nothing. In the service the source's key comes from the vault.

use chrono::Utc;
use news_connectors::{Cx, Snapshot, bls, fred};
use news_core::job::ErrorClass;
use news_core::{ErrorCode, NewsError};
use news_wire::pace::SystemClock;
use news_wire::runner::{Outcome, ReqwestTransport, Runner, RunnerConfig, install_tls_provider};
use serde_json::{Value, json};
use sqlx::Row;
use std::sync::Arc;

/// The Runner's failure, as the CLI's error codes (the ones `sources.probe` lists).
fn fetch_failure(class: ErrorClass, message: String) -> NewsError {
    let code = match class {
        ErrorClass::RateLimited => ErrorCode::RateLimited,
        ErrorClass::LicenceBlocked => ErrorCode::LicenceBlocked,
        // Bug: the Runner refuses a request it must not make (for example SEC without a contact e-mail).
        ErrorClass::Bug => ErrorCode::Precondition,
        _ => ErrorCode::UpstreamUnavailable,
    };
    NewsError::new(code, message)
}

/// `{refs, sample}` (`contracts/cli/commands/sources.probe.schema.json`) and the warnings that go in
/// the CLI envelope's `warnings`.
pub async fn sources_probe(
    db: &news_store::PgPool,
    source: &str,
) -> Result<(Value, Vec<String>), NewsError> {
    let row = sqlx::query("select connector, licence, enabled from sources where source_id = $1")
        .bind(source)
        .fetch_optional(db)
        .await
        .map_err(news_store::map_err)?
        .ok_or_else(|| {
            NewsError::not_found(format!("no source {source:?}")).with_hint("news sources list")
        })?;
    let licence: Option<String> = row.get("licence");
    news_contacts::licence_gate(source, licence.as_deref())
        .map_err(|e| NewsError::new(ErrorCode::LicenceBlocked, e.to_string()))?;
    let connector: String = row.get("connector");
    let conn = news_connectors::connector(&connector)
        .ok_or_else(|| NewsError::internal(format!("no connector {connector:?}")))?;
    let policy = news_wire::store::policy(db, source)
        .await
        .map_err(|e| NewsError::upstream(e.to_string()))?
        .ok_or_else(|| {
            NewsError::precondition(format!("source {source:?} is disabled"))
                .with_hint("enable it first: probing a disabled source would still call it")
        })?;

    // shortcut: probe asks about one well-known item per connector (tracked lists have no home until
    // Standing, #10); a connector that needs other tracked ids finds no requests and says so.
    let cx = Cx {
        today: Utc::now().date_naive(),
        sec_ciks: vec!["320193".into()],
        fred_series: fred::SERIES.iter().take(1).map(|s| s.id.into()).collect(),
        bls_series: bls::SERIES.iter().take(1).map(|s| s.id.into()).collect(),
        tracked: Default::default(),
    };
    let requests = conn.discovery_requests(&cx, None);
    let mut warnings = Vec::new();
    if requests.is_empty() {
        warnings.push(format!(
            "{connector} has no tracked ids to ask about yet: probe made no request"
        ));
    }
    install_tls_provider();
    let transport = ReqwestTransport::new().map_err(|e| NewsError::internal(e.message))?;
    let runner = Runner::new(
        Arc::new(transport),
        Arc::new(SystemClock),
        RunnerConfig::from_env(),
    );
    if policy.requires_contact_email {
        runner.set_contact_email(news_standing::current(db).await?.text("wire.contact_email"));
    }
    let mut snaps = Vec::new();
    for req in &requests {
        // No validators: the probe wants the bytes, not a 304, and stores nothing.
        match runner
            .fetch(&policy, req, None)
            .await
            .map_err(|e| fetch_failure(e.class, e.message))?
        {
            Outcome::Fetched(f) => snaps.push(Snapshot {
                url: f.url,
                sha256: f.sha256,
                fetched_at: f.fetched_at,
                content_type: f.content_type,
                bytes: f.bytes,
            }),
            Outcome::NotModified => {}
        }
    }
    let found = conn.parse_discovery(&cx, None, &snaps).map_err(|e| {
        // §6.2 has no `upstream_changed` or `invalid_data` code, so a parse failure that is not a
        // refusal is `internal`; the message keeps the class for the reader.
        let code = match e.class() {
            ErrorClass::RateLimited => ErrorCode::RateLimited,
            _ => ErrorCode::Internal,
        };
        NewsError::new(code, format!("{}: {e}", e.class().as_str()))
    })?;
    let data = json!({
        "refs": found.refs.len(),
        "sample": found.refs.iter().take(5).collect::<Vec<_>>(),
    });
    Ok((data, warnings))
}

/// One Hotline probe per source per [`Cooldown::WINDOW`], service-wide: each probe builds its own
/// Runner, so Wire's shared pacing does not see it, and a client looping on `sources.probe` must not be
/// able to hammer a source (or burn its key's quota). The same limit as ADR 0019 §9.3's
/// `credential.test`.
#[derive(Debug, Default)]
pub struct Cooldown(std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>);

impl Cooldown {
    pub const WINDOW: std::time::Duration = std::time::Duration::from_secs(30);

    /// `Ok` and the probe is recorded at `now`, or `Err(seconds left)` while `source` was probed less
    /// than [`Self::WINDOW`] ago.
    pub fn take(&self, source: &str, now: std::time::Instant) -> Result<(), u64> {
        let mut last = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        last.retain(|_, at| now.saturating_duration_since(*at) < Self::WINDOW);
        if let Some(at) = last.get(source) {
            let left = Self::WINDOW.saturating_sub(now.saturating_duration_since(*at));
            return Err(left.as_secs_f64().ceil() as u64);
        }
        last.insert(source.to_owned(), now);
        Ok(())
    }
}

/// The Hotline's `sources.probe`: refused with `rate_limited` while `source` is cooling down, else the
/// CLI's data plus the source and a `text` (its warning, else the count), since a Hotline reply has no
/// warnings of its own.
pub async fn hotline(
    db: &news_store::PgPool,
    source: &str,
    cooldown: &Cooldown,
) -> Result<Value, NewsError> {
    if let Err(left) = cooldown.take(source, std::time::Instant::now()) {
        return Err(NewsError::new(
            ErrorCode::RateLimited,
            format!("{source} was probed less than 30 seconds ago; try again in {left} s"),
        )
        .with_details(json!({"retry_after_seconds": left}))
        .with_text(format!(
            "{source} was probed a moment ago. Try again in {left} seconds."
        )));
    }
    let (mut data, warnings) = sources_probe(db, source).await?;
    data["text"] = json!(text(source, data["refs"].as_u64().unwrap_or(0), &warnings));
    data["source"] = json!(source);
    Ok(data)
}

fn text(source: &str, refs: u64, warnings: &[String]) -> String {
    match warnings.first() {
        Some(w) => format!("{source}: {w}."),
        None if refs == 1 => format!("{source}: the probe found 1 reference."),
        None => format!("{source}: the probe found {refs} references."),
    }
}

#[cfg(test)]
mod tests {
    use super::Cooldown;
    use std::time::{Duration, Instant};

    #[test]
    fn a_source_is_probed_at_most_once_per_30_seconds_and_others_are_not_held() {
        let c = Cooldown::default();
        let t0 = Instant::now();
        assert_eq!(c.take("fred", t0), Ok(()));
        assert_eq!(c.take("fred", t0 + Duration::from_millis(100)), Err(30));
        assert_eq!(c.take("fred", t0 + Duration::from_secs(21)), Err(9));
        // Another source is not held by fred's probe.
        assert_eq!(c.take("bls", t0 + Duration::from_secs(1)), Ok(()));
        // The window has passed: allowed again, and that probe starts a new window.
        assert_eq!(c.take("fred", t0 + Duration::from_secs(30)), Ok(()));
        assert_eq!(c.take("fred", t0 + Duration::from_secs(31)), Err(29));
    }

    #[test]
    fn the_text_says_the_count_or_the_warning() {
        assert_eq!(
            super::text("fred", 12, &[]),
            "fred: the probe found 12 references."
        );
        assert_eq!(
            super::text("fred", 1, &[]),
            "fred: the probe found 1 reference."
        );
        assert_eq!(
            super::text("ons", 0, &["ons has no tracked ids".into()]),
            "ons: ons has no tracked ids."
        );
    }
}
