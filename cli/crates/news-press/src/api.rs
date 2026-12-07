//! The write-API client (Bureau Design §3.12, `contracts/cloud/write-api.openapi.json`).
//!
//! Every write carries an `Idempotency-Key`, so a send that got no answer is simply sent again: the API
//! returns the first result unchanged or finishes the job. [`Client`] paces every request (a token
//! bucket of 5 a second, bursts of 10), retries 5xx, 429, `page_busy` and lost connections with
//! backoff, and treats any other 4xx as a `bug`: the bundle or the code is wrong, and sending it again
//! cannot help. The network sits behind [`Api`]; [`ReqwestApi`] is the only implementation that opens
//! sockets and the only one that holds the key.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use news_core::job::{ErrorClass, JobFailure};
use news_core::{NewsError, NewsResult};
use news_wire::pace::{BoxFut, Clock, retry_after};
use serde_json::Value;

/// Pages a second the bucket refills at (below DynamoDB's 25 write units, ADR 0004).
pub const RATE_PER_SEC: f64 = 5.0;
/// The bucket's size: a burst of this many requests goes at once.
pub const BURST: f64 = 10.0;
/// Sends per request before the outcome is left unknown for the next drain.
pub const MAX_ATTEMPTS: u32 = 5;
const BACKOFF_CAP: Duration = Duration::from_secs(30);
const WAIT_CAP: Duration = Duration::from_secs(300);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Put,
    Post,
}

#[derive(Debug, Clone)]
pub struct ApiRequest {
    pub method: Method,
    /// `/v1/pages/<id>`, `/v1/taxonomy`, …
    pub path: String,
    pub idempotency_key: String,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ApiResponse {
    pub status: u16,
    pub retry_after: Option<String>,
    pub body: Vec<u8>,
}

/// No answer: a timeout, a refused or dropped connection. The request may or may not have been applied.
#[derive(Debug, Clone)]
pub struct ApiError(pub String);

pub trait Api: Send + Sync {
    fn send(&self, req: ApiRequest) -> BoxFut<'_, Result<ApiResponse, ApiError>>;
}

/// Why a request ended without a 2xx.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// A 4xx the API will refuse every time. Class `bug`; the outbox row goes on the dead list.
    Dead { status: u16, message: String },
    /// A 401 or 403: the key is wrong, expired or not allowed. Nothing about the row is wrong, so it is
    /// not dead-lettered; the drain stops and the same key goes again once the key is fixed.
    Auth { status: u16, message: String },
    /// Still failing after the attempts (5xx, 429, busy, no answer). The write may have been applied;
    /// the same key is sent again later and the API answers once.
    Unknown { message: String },
}

impl Failure {
    pub fn message(&self) -> &str {
        match self {
            Failure::Dead { message, .. }
            | Failure::Auth { message, .. }
            | Failure::Unknown { message } => message,
        }
    }

    pub fn job_failure(&self) -> JobFailure {
        match self {
            Failure::Dead { .. } | Failure::Auth { .. } => {
                JobFailure::new(ErrorClass::Bug, self.message())
            }
            Failure::Unknown { .. } => JobFailure::new(ErrorClass::Transient, self.message()),
        }
    }

    pub fn error(&self) -> NewsError {
        match self {
            Failure::Dead { .. } => NewsError::internal(self.message()),
            Failure::Auth { .. } => NewsError::upstream(self.message()),
            Failure::Unknown { .. } => NewsError::upstream(self.message()),
        }
    }
}

/// The result of one request and how many sends it took.
#[derive(Debug)]
pub struct Attempt {
    pub attempts: u32,
    pub result: Result<Value, Failure>,
}

/// A bucket of [`BURST`] tokens refilled at [`RATE_PER_SEC`].
#[derive(Debug)]
struct Bucket {
    tokens: f64,
    last: DateTime<Utc>,
}

impl Bucket {
    /// Take a token now (`ZERO`) or say how long to wait before asking again.
    fn reserve(&mut self, now: DateTime<Utc>) -> Duration {
        let elapsed = (now - self.last).num_microseconds().unwrap_or(0).max(0) as f64 / 1e6;
        self.tokens = (self.tokens + elapsed * RATE_PER_SEC).min(BURST);
        self.last = now;
        if self.tokens >= 1.0 - 1e-9 {
            self.tokens -= 1.0;
            Duration::ZERO
        } else {
            Duration::from_secs_f64((1.0 - self.tokens) / RATE_PER_SEC)
        }
    }
}

pub struct Client {
    api: Arc<dyn Api>,
    clock: Arc<dyn Clock>,
    bucket: Mutex<Bucket>,
}

impl Client {
    pub fn new(api: Arc<dyn Api>, clock: Arc<dyn Clock>) -> Self {
        let now = clock.now();
        Self {
            api,
            clock,
            bucket: Mutex::new(Bucket {
                tokens: BURST,
                last: now,
            }),
        }
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.clock.now()
    }

    async fn pace(&self) {
        loop {
            let wait = self
                .bucket
                .lock()
                .map(|mut b| b.reserve(self.clock.now()))
                .unwrap_or_default();
            if wait.is_zero() {
                return;
            }
            self.clock.sleep(wait).await;
        }
    }

    /// Send one write, retrying what a retry can fix. Never gives up on the key: the caller keeps the
    /// outbox row and sends it again on `Unknown`.
    pub async fn send(&self, req: &ApiRequest) -> Attempt {
        let mut last = String::new();
        for n in 1..=MAX_ATTEMPTS {
            self.pace().await;
            let backoff = Duration::from_secs(1u64 << (n - 1).min(5)).min(BACKOFF_CAP);
            let wait = match self.api.send(req.clone()).await {
                Ok(r) if (200..300).contains(&r.status) => {
                    let body = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
                    return Attempt {
                        attempts: n,
                        result: Ok(body),
                    };
                }
                Ok(r) => {
                    let (code, message) = error_of(&r.body);
                    last = format!("{} {code}: {message}", r.status);
                    let busy = r.status == 409
                        && matches!(code.as_str(), "page_busy" | "idempotency_in_progress");
                    if matches!(r.status, 401 | 403) {
                        return Attempt {
                            attempts: n,
                            result: Err(Failure::Auth {
                                status: r.status,
                                message: last,
                            }),
                        };
                    }
                    if !(busy || r.status == 408 || r.status == 429 || r.status >= 500) {
                        return Attempt {
                            attempts: n,
                            result: Err(Failure::Dead {
                                status: r.status,
                                message: last,
                            }),
                        };
                    }
                    let asked = r
                        .retry_after
                        .as_deref()
                        .and_then(|v| retry_after(v, self.clock.now()))
                        .unwrap_or_default();
                    asked.max(backoff).min(WAIT_CAP)
                }
                Err(e) => {
                    last = format!("no answer: {}", e.0);
                    backoff
                }
            };
            if n < MAX_ATTEMPTS {
                self.clock.sleep(wait).await;
            }
        }
        Attempt {
            attempts: MAX_ATTEMPTS,
            result: Err(Failure::Unknown { message: last }),
        }
    }
}

/// `error.code` and `error.message` of an Error body (the API's contract), or placeholders.
fn error_of(body: &[u8]) -> (String, String) {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let text = |k: &str| v["error"][k].as_str().unwrap_or("unknown").to_owned();
    (text("code"), text("message"))
}

/// The idempotency key of a page's put (Bureau §5.8): `<page_id>:<version>:<bundle_sha256>`. Withdrawals
/// and index changes add a suffix, so each op has its own key and stored result.
pub fn page_key(page_id: &str, version: i32, sha_hex: &str, op: &str) -> NewsResult<String> {
    Ok(match op {
        "put_page" => format!("{page_id}:{version}:{sha_hex}"),
        "withdraw" => format!("{page_id}:{version}:{sha_hex}:withdraw"),
        "index_promote" => format!("{page_id}:{version}:{sha_hex}:index"),
        other => {
            return Err(NewsError::internal(format!(
                "Press has no key for op {other:?}"
            )));
        }
    })
}

/// The live client: reqwest with rustls, no redirects (the bearer key never follows one), the key read
/// once from the service's vault when it is built. Only Press's G-tier steps build one, and the one
/// exception in Bureau §9.3: Errata's `pull` step, inside a live run, for the read-only report listing.
pub struct ReqwestApi {
    http: reqwest::Client,
    origin: String,
    key: String,
}

/// The api's origin, for example `https://api.news.karthik.nz` (the host is picked in #21).
pub const ORIGIN_VAR: &str = "NEWS_API_ORIGIN";

static PINNED_ORIGIN: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Pin the origin to the one `news service install` recorded (`None`: it recorded none). Called by
/// `news service run` once the recorded settings are read; from then on `NEWS_API_ORIGIN` in the
/// service's environment is ignored, since the user's unelevated processes can change it and the
/// write-API key goes wherever it points. Later calls change nothing.
pub fn pin_origin(recorded: Option<String>) {
    let _ = PINNED_ORIGIN.set(recorded);
}

/// The write API's origin (not yet checked: [`checked_origin`] is): the pinned one in the service,
/// else `NEWS_API_ORIGIN` (the CLI, tests and a console run without recorded settings).
pub fn origin() -> Result<String, NewsError> {
    origin_from(PINNED_ORIGIN.get().cloned(), || {
        std::env::var(ORIGIN_VAR).ok()
    })
}

fn origin_from(
    pinned: Option<Option<String>>,
    env: impl FnOnce() -> Option<String>,
) -> Result<String, NewsError> {
    let hint = if pinned.is_some() {
        "add NEWS_API_ORIGIN to the repository's .env, then run `news service install` again (the \
         service ignores it in its environment)"
    } else {
        "the write API's origin, for example https://api.example.com"
    };
    pinned
        .unwrap_or_else(env)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| NewsError::precondition(format!("{ORIGIN_VAR} is not set")).with_hint(hint))
}

/// The origin as a clean `scheme://host[:port]`: `https`, or `http` only for exactly `localhost`,
/// `127.0.0.1` or `::1`; never userinfo (`http://localhost@evil.example` has host `evil.example`), and
/// nothing echoed back from the input but the scheme.
pub fn checked_origin(input: &str) -> Result<String, NewsError> {
    let bad = |why: &str| {
        NewsError::usage(format!(
            "{ORIGIN_VAR} must be an https:// address ({why}); the write key is never sent in the clear"
        ))
    };
    let url = reqwest::Url::parse(input.trim()).map_err(|_| bad("not a valid URL"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(bad("it has a user name or password"));
    }
    let host = url.host_str().ok_or_else(|| bad("it has no host"))?;
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    match url.scheme() {
        "https" => {}
        "http" if local => {}
        _ => return Err(bad("only https, or http to localhost")),
    }
    Ok(url.origin().ascii_serialization())
}

/// Whether the write API is on this machine: `localhost`, `127.0.0.1` or `[::1]`, any port. Only then
/// may an agent answer gates (ADR 0020), so a `local` tag left on a live origin cannot publish.
pub fn is_loopback(origin: &str) -> bool {
    checked_origin(origin)
        .ok()
        .and_then(|o| reqwest::Url::parse(&o).ok())
        .is_some_and(|u| matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
}

/// The write-API key for the Hotline's `home.rollback` (a Board-only action that calls the same API as
/// `news home publish`). Press is the only crate that reads the key, so every read goes through here.
pub fn write_key() -> Result<String, NewsError> {
    news_core::secrets::write_api_key()
}

/// `<origin><path>`, refused unless it is still on the pinned origin (a path not starting with `/`
/// could change the host): the write key goes nowhere else (ADR 0019 §9.5).
fn url_on(origin: &str, path: &str) -> Result<String, ApiError> {
    let url = format!("{origin}{path}");
    match reqwest::Url::parse(&url) {
        Ok(u) if path.starts_with('/') && u.origin().ascii_serialization() == origin => Ok(url),
        _ => Err(ApiError(
            "refused: the request is not for the write API's origin".into(),
        )),
    }
}

impl ReqwestApi {
    pub fn from_credentials(origin: &str) -> Result<Self, NewsError> {
        let origin = checked_origin(origin)?;
        let key = news_core::secrets::write_api_key()?;
        // No proxy and only the bundled roots (ADR 0019 §9.5); and no redirects at all.
        let http = news_wire::runner::keyed_client()
            .connect_timeout(Duration::from_secs(10))
            .timeout(TOTAL_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| NewsError::internal(format!("cannot build the HTTP client: {e}")))?;
        Ok(Self { http, origin, key })
    }

    /// `GET <origin><path>` with the key: the reader reports Errata's `pull` step lists (a read, so no
    /// `Idempotency-Key`). Only that step calls it (Bureau §9.3); the terminal's `news corrections pull`
    /// is gated and never builds a client. Redirects are never followed and the URL is never echoed.
    pub async fn get(&self, path: &str) -> Result<ApiResponse, ApiError> {
        let mut bearer = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", self.key))
            .map_err(|_| ApiError("the write key is not a valid header value".into()))?;
        bearer.set_sensitive(true);
        let resp = self
            .http
            .get(url_on(&self.origin, path)?)
            .header(reqwest::header::AUTHORIZATION, bearer)
            .send()
            .await
            .map_err(|e| ApiError(e.without_url().to_string()))?;
        let status = resp.status().as_u16();
        news_core::secrets::note_use("write-api-key", news_core::secrets::key_outcome(status));
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = resp
            .bytes()
            .await
            .map_err(|e| ApiError(e.without_url().to_string()))?
            .to_vec();
        Ok(ApiResponse {
            status,
            retry_after,
            body,
        })
    }
}

impl Api for ReqwestApi {
    fn send(&self, req: ApiRequest) -> BoxFut<'_, Result<ApiResponse, ApiError>> {
        Box::pin(async move {
            let url = url_on(&self.origin, &req.path)?;
            let mut bearer =
                reqwest::header::HeaderValue::from_str(&format!("Bearer {}", self.key))
                    .map_err(|_| ApiError("the write key is not a valid header value".into()))?;
            bearer.set_sensitive(true);
            let builder = match req.method {
                Method::Put => self.http.put(url),
                Method::Post => self.http.post(url),
            };
            let resp = builder
                .header(reqwest::header::AUTHORIZATION, bearer)
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .header("Idempotency-Key", &req.idempotency_key)
                .body(req.body)
                .send()
                .await
                // Never echo the URL or headers.
                .map_err(|e| ApiError(e.without_url().to_string()))?;
            let status = resp.status().as_u16();
            news_core::secrets::note_use("write-api-key", news_core::secrets::key_outcome(status));
            let retry_after = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let body = resp
                .bytes()
                .await
                .map_err(|e| ApiError(e.without_url().to_string()))?
                .to_vec();
            Ok(ApiResponse {
                status,
                retry_after,
                body,
            })
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_origin_ignores_the_environment() {
        let env = || Some("https://attacker.example".to_owned());
        // The service: the recorded origin, whatever the environment says.
        let rec = Some(Some("https://api.example.com".to_owned()));
        assert_eq!(origin_from(rec, env).unwrap(), "https://api.example.com");
        // Recorded none: refused, never the environment's.
        let err = origin_from(Some(None), env).unwrap_err();
        assert_eq!(err.code, news_core::ErrorCode::Precondition);
        assert!(!err.message.contains("attacker"));
        assert!(
            err.hint
                .unwrap_or_default()
                .contains("news service install")
        );
        // Not pinned (the CLI, tests): the environment.
        assert_eq!(origin_from(None, env).unwrap(), "https://attacker.example");
        assert!(origin_from(None, || Some(" ".into())).is_err());
    }

    #[test]
    fn loopback_is_only_this_machine() {
        for o in [
            "http://127.0.0.1:8788",
            "http://localhost",
            "http://[::1]:9000",
            "https://localhost:8443",
        ] {
            assert!(is_loopback(o), "{o}");
        }
        for o in [
            "https://api.example.com",
            "http://localhost@evil.example",
            "http://127.0.0.1.evil.example",
            "http://10.0.0.5:8788",
            "",
            "not a url",
        ] {
            assert!(!is_loopback(o), "{o}");
        }
    }

    #[test]
    fn the_write_key_goes_only_to_the_pinned_origin() {
        let o = "https://api.example.com";
        assert_eq!(
            url_on(o, "/v1/pages/p1").unwrap(),
            "https://api.example.com/v1/pages/p1"
        );
        assert!(url_on(o, "/v1/pages/x@evil.example").is_ok());
        for path in [
            ".evil.example/v1",
            "@evil.example/v1",
            ":8443/v1",
            "",
            "evil",
        ] {
            assert!(url_on(o, path).is_err(), "{path}");
        }
    }
}
