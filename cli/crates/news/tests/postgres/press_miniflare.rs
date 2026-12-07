//! Press against the real write API: `workers/api` on Miniflare (`workers/api/test/press/`), reached over
//! loopback HTTP by the live client (`HttpPress`, `ReqwestApi`) in a separate process that is killed for
//! real between "ready" and "sent" (Bureau §3.12, ADR 0016).
//!
//! The parent test stages two pages, starts the api under Node, and runs the drain in a child process
//! (this test binary again, with the api's origin and its throwaway key in the child's environment:
//! `set_var` is unsafe, as in the sentinel test). A trigger holds the transaction that marks the first
//! row sent for a few seconds after the api answered 2xx; the parent sees the api's answer and kills the
//! child with SIGKILL inside that window. Then a second child drains again.
//!
//! Needs Node and the repository's `bun install` (Wrangler and Miniflare), as well as Postgres. CI's
//! PostgreSQL job installs both.

use super::fixture::Fixture;
use news::steps::tools::{HttpPress, PagePublisher};
use news_press::api::{ORIGIN_VAR, page_key};
use news_press::bundle;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The key in `workers/api/test/press/wrangler.jsonc`: a throwaway value for a loopback-only Worker.
pub(super) const KEY: &str = "testkeytestkeytestkeytestkeytestkeytestk";
const CHILD_SCHEMA: &str = "NEWS_PRESS_MINIFLARE_CHILD_SCHEMA";
const CHILD_WORK: &str = "NEWS_PRESS_MINIFLARE_CHILD_WORK";
const TEST: &str =
    "a_process_killed_between_ready_and_sent_never_half_publishes_and_the_resend_reuses_the_key";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The api on Miniflare, stopped when dropped (its stdin closes, and it is killed as well).
pub(super) struct MiniflareApi {
    child: Child,
    pub(super) origin: String,
}

impl MiniflareApi {
    pub(super) fn start() -> Self {
        let api = repo().join("workers/api");
        assert!(
            repo().join("node_modules/wrangler").is_dir(),
            "Wrangler is not installed: run `bun install` at the repository root (this test starts \
             workers/api on Miniflare under Node)"
        );
        let mut child = Command::new("node")
            .arg("test/press/serve.mjs")
            .current_dir(&api)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("cannot start Node for the Miniflare api: {e}"));
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        // Keep reading after the URL, so Wrangler never blocks on a full pipe.
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(url) = line.strip_prefix("news-api-press-test: ") {
                    let _ = tx.send(url.trim().to_owned());
                }
            }
        });
        let origin = rx
            .recv_timeout(Duration::from_secs(90))
            .expect("the Miniflare api did not start within 90 s");
        Self { child, origin }
    }

    /// What the api did: its requests, stored items and R2 objects (`GET /__test/state`).
    pub(super) async fn state(&self) -> Value {
        let origin = self.origin.clone();
        tokio::task::spawn_blocking(move || {
            let (status, _, body) = http(&origin, "GET", "/__test/state", &[], &[]).unwrap();
            assert_eq!(status, 200);
            serde_json::from_slice(&body).unwrap()
        })
        .await
        .unwrap()
    }
}

/// One request to the api: plain HTTP/1.0 on loopback, no proxy. Returns the status, the
/// `Retry-After` header and the body.
pub(super) fn http(
    origin: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> std::io::Result<(u16, Option<String>, Vec<u8>)> {
    use std::io::{Read, Write};
    let host = origin.trim_start_matches("http://");
    assert!(
        host.starts_with("127.0.0.1:") || host.starts_with("localhost:"),
        "the Miniflare api must be on loopback, got {host}"
    );
    let mut s = std::net::TcpStream::connect(host)?;
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut head = format!(
        "{method} {path} HTTP/1.0\r\nHost: {host}\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    s.write_all(format!("{head}\r\n").as_bytes())?;
    s.write_all(body)?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw)?;
    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| std::io::Error::other("no end of headers"))?;
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| std::io::Error::other(format!("no status: {head}")))?;
    let retry_after = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("retry-after")
            .then(|| v.trim().to_owned())
    });
    Ok((status, retry_after, raw[end + 4..].to_vec()))
}

impl Drop for MiniflareApi {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A page bundle the api's validators accept (the shape of `makeBundle` in workers/shared).
fn write_page(work: &Path, id: &str) -> [u8; 32] {
    write_page_with(work, id, json!({}))
}

/// The same bundle with `patch`'s fields set in its meta.json.
pub(super) fn write_page_with(work: &Path, id: &str, patch: Value) -> [u8; 32] {
    let mut meta = json!({
        "schema": "meta.v1", "id": id, "path": format!("/2026/11/{id}"), "version": 1, "lang": "en",
        "title": format!("Test page {id}"), "summary": "A fixture page for Press's Miniflare test.",
        "page_type": "macro", "tier": 2, "categories": ["economy/inflation"],
        "entities": [{"id": "country:US", "name": "United States", "kind": "country"}],
        "tags": ["cpi"], "region": "north-america",
        "published_at": "2026-11-10T12:00:00Z", "updated_at": "2026-11-10T12:00:00Z",
        "index_status": "noindex", "renderer_version": "r1",
        "data_ids": ["dp:cpi-yoy"], "chart_ids": ["cpi-trend"],
    });
    for (k, v) in patch.as_object().unwrap() {
        meta[k] = v.clone();
    }
    let html = format!(
        "<!doctype html><meta name=\"robots\" content=\"noindex\"><title>Test page {id}</title><p>A fixture page.</p>"
    );
    let md = format!("# Test page {id}\n\nA fixture page.\n");
    let meta = meta.to_string();
    let files = [
        ("index.html", html.as_str()),
        ("index.md", md.as_str()),
        (
            "data.json",
            r#"{"points":[{"id":"dp:cpi-yoy","value":"see source"}]}"#,
        ),
        (
            "sources.json",
            r#"{"sources":[{"id":"src:test","url":"https://example.org/"}]}"#,
        ),
        ("meta.json", meta.as_str()),
        ("page.oui", "root = Page(title=\"fixture\")\n"),
        ("charts/cpi-trend.csv", "period,value\n2026-10,x\n"),
    ];
    bundle::write(work, id, 1, &files)
}

/// A page Press has staged and not yet sent: `ready`, with its outbox row (any run's drain takes it).
async fn staged(f: &Fixture, id: &str, sha: &[u8; 32]) -> String {
    let key = page_key(id, 1, &news_chief::gates::hex(sha), "put_page").unwrap();
    sqlx::query(
        "insert into pages (page_id, slug, tier, version, status, index_status, bundle_sha)
         values ($1, $1, 2, 1, 'ready', 'noindex', $2)",
    )
    .bind(id)
    .bind(&sha[..])
    .execute(&f.pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into publish_outbox (page_id, version, bundle_sha, idempotency_key, op)
         values ($1, 1, $2, $3, 'put_page')",
    )
    .bind(id)
    .bind(&sha[..])
    .bind(&key)
    .execute(&f.pool)
    .await
    .unwrap();
    key
}

async fn local(f: &Fixture, id: &str) -> String {
    f.scalar_str(&format!(
        "select p.status || '/' || case when o.sent_at is not null then 'sent' when o.dead_at is not null
                then 'dead' else 'to_send' end
           from pages p join publish_outbox o using (page_id) where p.page_id = '{id}'"
    ))
    .await
}

/// The drain in a child process with the api's origin and key; `Child` so the parent can kill it.
fn drain_in_child(f: &Fixture, work: &Path, origin: &str) -> Child {
    let name = module_path!().split_once("::").unwrap().1;
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("{name}::{TEST}")])
        .args(["--ignored", "--nocapture", "--test-threads=1"])
        .env(CHILD_SCHEMA, &f.schema)
        .env(CHILD_WORK, work)
        .env(ORIGIN_VAR, origin)
        .env(news_core::secrets::WRITE_API_KEY_VAR, KEY)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// The child: one drain with the live publisher, as the publish step of a run would call it.
async fn child_drain(schema: &str) {
    let work = PathBuf::from(std::env::var(CHILD_WORK).unwrap());
    let cfg = news_store::DbConfig::new(super::fixture::url(), schema).unwrap();
    let pool = news_store::connect(&cfg, 2).await.unwrap();
    let out = HttpPress.drain(&pool, &work, Uuid::new_v4()).await;
    match out {
        Ok(d) => println!(
            "drained: sent {} dead {} unknown {}",
            d.sent, d.dead, d.unknown
        ),
        Err(e) => println!("drain failed: {}", e.message),
    }
}

fn puts<'a>(state: &'a Value, page: &str) -> Vec<&'a Value> {
    state["requests"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["method"] == "PUT" && r["path"] == format!("/v1/pages/{page}"))
        .collect()
}

fn items_of<'a>(state: &'a Value, page: &str) -> Vec<&'a Value> {
    state["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["PK"] == format!("PAGE#{page}"))
        .collect()
}

fn objects_of(state: &Value, page: &str) -> Vec<String> {
    state["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|o| o.contains(page))
        .map(str::to_owned)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres, Node and `bun install` (workers/api on Miniflare)"]
async fn a_process_killed_between_ready_and_sent_never_half_publishes_and_the_resend_reuses_the_key()
 {
    if let Ok(schema) = std::env::var(CHILD_SCHEMA) {
        return child_drain(&schema).await;
    }
    let f = Fixture::migrated().await;
    let work = std::env::temp_dir().join(format!("news-press-mf-{}", f.schema));
    let _ = std::fs::remove_dir_all(&work);
    let (a, b) = (write_page(&work, "mf-a"), write_page(&work, "mf-b"));
    let ka = staged(&f, "mf-a", &a).await;
    let kb = staged(&f, "mf-b", &b).await;
    let api = MiniflareApi::start();

    // The statement that marks a row sent waits 4 s and then fails: the window in which the api has
    // applied the write and Press has not recorded it. The process is killed inside it.
    sqlx::raw_sql(
        "create function hold_sent() returns trigger language plpgsql as $$
           begin perform pg_sleep(4); raise exception 'not marked (test)'; end $$;
         create trigger hold_sent before update on publish_outbox for each row
           when (new.sent_at is not null) execute function hold_sent();",
    )
    .execute(&f.pool)
    .await
    .unwrap();

    let mut child = drain_in_child(&f, &work, &api.origin);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let st = api.state().await;
        if puts(&st, "mf-a").iter().any(|r| r["status"] == 200) {
            break;
        }
        if let Some(status) = child.try_wait().unwrap() {
            let out = child.wait_with_output().unwrap();
            panic!(
                "the drain ended ({status}) before the api accepted mf-a:\n{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        assert!(
            Instant::now() < deadline,
            "the api never accepted mf-a: {st}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    child.kill().unwrap();
    let killed = child.wait_with_output().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(
            killed.status.signal(),
            Some(9),
            "killed, not ended: {}",
            String::from_utf8_lossy(&killed.stdout)
        );
    }
    assert!(!killed.status.success());
    assert!(
        !String::from_utf8_lossy(&killed.stdout).contains("drained:"),
        "the drain must not have returned"
    );
    // The held statement ends (and its transaction rolls back) a few seconds later.
    for _ in 0..200 {
        let held = f
            .scalar_i64(
                "select count(*) from pg_stat_activity where wait_event = 'PgSleep' and query ilike '%publish_outbox%'",
            )
            .await;
        if held == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Nothing is half-published. Locally both pages are ready with rows to send (mf-a's 2xx was never
    // recorded); on the api mf-a is whole (its record and every file) and mf-b does not exist at all.
    assert_eq!(local(&f, "mf-a").await, "ready/to_send");
    assert_eq!(local(&f, "mf-b").await, "ready/to_send");
    let after_kill = api.state().await;
    let a_puts = puts(&after_kill, "mf-a");
    assert_eq!(a_puts.len(), 1, "{after_kill}");
    assert_eq!(a_puts[0]["key"], ka.as_str());
    assert!(
        puts(&after_kill, "mf-b").is_empty(),
        "Press stopped at the kill"
    );
    assert!(items_of(&after_kill, "mf-b").is_empty() && objects_of(&after_kill, "mf-b").is_empty());
    let latest: Vec<_> = items_of(&after_kill, "mf-a")
        .into_iter()
        .filter(|i| i["SK"] == "LATEST")
        .collect();
    assert_eq!(latest.len(), 1, "{after_kill}");
    assert_eq!(latest[0]["version"], 1);
    let a_objects = objects_of(&after_kill, "mf-a");
    assert!(
        a_objects.iter().any(|o| o.ends_with("index.html")) && a_objects.len() >= 7,
        "{a_objects:?}"
    );

    // A restarted Press: the same key and bytes for mf-a, which the api replays, then mf-b.
    sqlx::raw_sql("drop trigger hold_sent on publish_outbox")
        .execute(&f.pool)
        .await
        .unwrap();
    let resend = drain_in_child(&f, &work, &api.origin)
        .wait_with_output()
        .unwrap();
    let said = String::from_utf8_lossy(&resend.stdout);
    assert!(
        resend.status.success(),
        "{said}\n{}",
        String::from_utf8_lossy(&resend.stderr)
    );
    assert!(said.contains("drained: sent 2 dead 0 unknown 0"), "{said}");

    let done = api.state().await;
    let a_puts = puts(&done, "mf-a");
    assert_eq!(a_puts.len(), 2, "{done}");
    assert!(
        a_puts
            .iter()
            .all(|r| r["key"] == ka.as_str() && r["status"] == 200)
    );
    assert_eq!(
        a_puts[0]["body_sha256"], a_puts[1]["body_sha256"],
        "the same bytes"
    );
    assert_eq!(
        (
            a_puts[0]["replayed"].as_bool(),
            a_puts[1]["replayed"].as_bool()
        ),
        (Some(false), Some(true)),
        "applied once, then replayed"
    );
    let b_puts = puts(&done, "mf-b");
    assert_eq!(b_puts.len(), 1);
    assert_eq!(
        (b_puts[0]["key"].as_str(), b_puts[0]["status"].as_i64()),
        (Some(kb.as_str()), Some(200))
    );
    // The replay wrote nothing: mf-a's record and files are what the first send left.
    let strip = |items: Vec<&Value>| {
        items
            .into_iter()
            .map(|i| {
                let mut i = i.clone();
                i.as_object_mut().unwrap().remove("written_at");
                i
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        strip(items_of(&done, "mf-a")),
        strip(items_of(&after_kill, "mf-a"))
    );
    assert_eq!(objects_of(&done, "mf-a"), a_objects);
    for p in ["mf-a", "mf-b"] {
        assert_eq!(local(&f, p).await, "published/sent", "{p}");
    }
    assert_eq!(
        f.scalar_str("select response->>'status' from publish_outbox where page_id = 'mf-a'")
            .await,
        "published"
    );
    // Nothing is left to send: the live drain makes no request and needs no key.
    assert_eq!(
        HttpPress
            .drain(&f.pool, &work, Uuid::new_v4())
            .await
            .unwrap(),
        Default::default()
    );
    assert_eq!(api.state().await["requests"].as_array().unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(&work);
}
