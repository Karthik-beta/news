//! Clients that carry a key (ADR 0019 §9.5) against hostile settings, over loopback sockets: proxy
//! and certificate variables are ignored, and a redirect never takes the key to another host.
//! `set_var` is unsafe, so the proxy test runs itself again as a child process with the variables set.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use news_wire::runner::{HttpRequest, ReqwestTransport, Transport, keyed_client};

const CHILD: &str = "NEWS_KEYED_CLIENT_CHILD";
const SENTINEL: &str = "SENTINEL-KEY-B1";

/// A loopback server that answers every connection with `answer` and records what it was sent.
fn serve(answer: String) -> (String, Arc<Mutex<String>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(String::new()));
    let s = seen.clone();
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let mut buf = [0u8; 8192];
            let n = c.read(&mut buf).unwrap_or(0);
            s.lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&buf[..n]));
            let _ = c.write_all(answer.as_bytes());
        }
    });
    (addr, seen)
}

fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

async fn text(c: &reqwest::Client, url: String) -> String {
    c.get(url).send().await.unwrap().text().await.unwrap()
}

#[tokio::test]
async fn keyed_clients_ignore_proxy_and_certificate_variables() {
    if std::env::var_os(CHILD).is_some() {
        let (real, seen) = serve(ok("real"));
        let keyed = keyed_client().build().unwrap();
        assert_eq!(
            text(&keyed, format!("{real}/a?api_key={SENTINEL}")).await,
            "real"
        );
        // Control: an ordinary client does go through the proxy, so the variables are live.
        let plain = reqwest::Client::builder()
            .tls_certs_only(Vec::<reqwest::Certificate>::new())
            .build()
            .unwrap();
        assert_eq!(text(&plain, format!("{real}/control")).await, "proxy");
        assert!(seen.lock().unwrap().contains(SENTINEL));
        return;
    }
    let (proxy, seen) = serve(ok("proxy"));
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child.args([
        "--exact",
        "keyed_clients_ignore_proxy_and_certificate_variables",
        "--nocapture",
    ]);
    for var in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "NEWS_API_ORIGIN",
    ] {
        child.env(var, &proxy);
    }
    let out = child
        .env(CHILD, "1")
        .env("SSL_CERT_FILE", "hostile-roots.pem")
        .env("SSL_CERT_DIR", "hostile-roots")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let seen = seen.lock().unwrap().clone();
    assert!(seen.contains("/control"), "the proxy saw nothing: {seen}");
    assert!(
        !seen.contains(SENTINEL),
        "the key reached the proxy: {seen}"
    );
}

#[tokio::test]
async fn a_keyed_request_never_follows_a_redirect_to_another_host() {
    let (other, other_seen) = serve(ok("other"));
    // A source host that echoes the key into a redirect to another host.
    let (src, _) = serve(format!(
        "HTTP/1.1 302 Found\r\nlocation: {other}/stolen?api_key={SENTINEL}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    ));
    let t = ReqwestTransport::new().unwrap();
    let get = |url: String, keyed: bool| {
        t.get(HttpRequest {
            url,
            headers: vec![],
            timeout: Duration::from_secs(10),
            keyed,
        })
    };
    let e = get(format!("{src}/a?api_key={SENTINEL}"), true)
        .await
        .err()
        .expect("a keyed request followed a redirect to another host");
    assert!(!e.message.contains(SENTINEL), "{}", e.message);
    // Control: a keyless request through the same transport follows it.
    let mut r = get(format!("{src}/b"), false).await.unwrap();
    assert_eq!(r.body.chunk().await.unwrap().unwrap(), b"other");
    let seen = other_seen.lock().unwrap().clone();
    assert_eq!(seen.matches("GET ").count(), 1, "{seen}");
}
