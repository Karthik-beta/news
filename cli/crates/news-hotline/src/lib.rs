//! The Hotline: the Bureau service's control pipe (ADR 0007, ADR 0008 §8, `contracts/hotline/`).
//!
//! This crate is the protocol only, with no Windows calls: frames, the three message shapes, the
//! command table read from the embedded contracts, argument and reply validation, the admission rule
//! for H-tier commands, the event bus, a server loop generic over any byte stream, and the client.
//! `news-win` supplies the pipe and the facts about each peer; `news-service` supplies the handlers.

use chrono::{DateTime, Utc};
use news_core::{Envelope, ErrorCode, NewsError};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::broadcast;

include!(concat!(env!("OUT_DIR"), "/contracts.rs"));

/// The service's pipe.
pub const PIPE_NAME: &str = r"\\.\pipe\news-hotline";
/// Largest frame body: 1 MiB.
pub const MAX_FRAME: usize = 1 << 20;
/// The protocol version (`v`).
pub const PROTOCOL: i64 = 1;
/// A request connection closes after this long idle.
pub const IDLE: Duration = Duration::from_secs(60);
/// A subscriber this far behind gets one `lagged` event.
pub const LAG: usize = 1024;
/// A subscriber that does not take an event frame within this long is dropped, so it cannot hold its
/// pipe instance forever (security review on #10, finding 3).
pub const EVENT_WRITE: Duration = Duration::from_secs(10);
/// The longest wait between attempts to open another pipe instance.
const RETRY_MAX: Duration = Duration::from_secs(5);

/// Call `create` until it succeeds, backing off from 100 ms to [`RETRY_MAX`]: the accept loop's next
/// pipe instance, which fails while every instance is connected (ERROR_PIPE_BUSY). The loop must not
/// end, or the pipe name disappears and Board reads the service as stopped.
pub async fn retry_create<T, E: std::fmt::Display>(mut create: impl FnMut() -> Result<T, E>) -> T {
    let mut wait = Duration::from_millis(100);
    loop {
        match create() {
            Ok(t) => return t,
            Err(e) => {
                tracing::warn!(error = %e, wait_ms = wait.as_millis() as u64, "cannot open another Hotline instance; retrying");
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(RETRY_MAX);
            }
        }
    }
}

/// The server's accept loop: wait for a client on `server` (`accept` hands the instance back once a
/// client is connected), hand it to `serve` at once, and only then open the next instance with
/// [`retry_create`]. So a client that took the last free instance is served even while every instance
/// is busy. Never returns.
pub async fn accept_loop<P, E: std::fmt::Display>(
    mut server: P,
    mut accept: impl FnMut(P) -> BoxFut<'static, P>,
    mut create: impl FnMut() -> Result<P, E>,
    serve: impl Fn(P),
) {
    loop {
        let conn = accept(server).await;
        serve(conn);
        server = retry_create(&mut create).await;
    }
}

const BASE: &str = "https://news.karthik.nz/contracts/";

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// ---- Frames -----------------------------------------------------------------------------------

#[derive(Debug)]
pub enum FrameError {
    /// The peer closed the stream between frames.
    Closed,
    Empty,
    TooLarge(u32),
    Io(std::io::Error),
}

/// A frame: little-endian `u32` length, then the bytes.
pub fn encode(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}

/// Read one frame. Length 0 or above [`MAX_FRAME`] is an error; so is a stream that ends mid-frame.
pub async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> Result<Vec<u8>, FrameError> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Err(FrameError::Closed),
        Err(e) => return Err(FrameError::Io(e)),
    }
    let n = u32::from_le_bytes(len);
    if n == 0 {
        return Err(FrameError::Empty);
    }
    if n as usize > MAX_FRAME {
        return Err(FrameError::TooLarge(n));
    }
    let mut body = vec![0u8; n as usize];
    r.read_exact(&mut body).await.map_err(FrameError::Io)?;
    Ok(body)
}

pub async fn write_frame<W: AsyncWrite + Unpin>(w: &mut W, v: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(v).map_err(std::io::Error::other)?;
    w.write_all(&encode(&body)).await?;
    w.flush().await
}

// ---- Contracts and the command table ----------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Any same-user client at Medium integrity or above.
    R,
    /// Board only, and never from a process in the service's AI job.
    H,
}

#[derive(Debug, Clone)]
pub struct Command {
    pub name: String,
    pub tier: Tier,
    /// `x-news-status`: the issue whose handler serves it.
    pub issue: String,
    /// An input field is marked `x-news-secret` (ADR 0019 §9.3): its args are never quoted back.
    pub secret: bool,
}

struct Retriever;

impl jsonschema::Retrieve for Retriever {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let rel = uri
            .as_str()
            .strip_prefix(BASE)
            .ok_or_else(|| format!("not a News contract: {}", uri.as_str()))?;
        let text = CONTRACTS
            .iter()
            .find(|(p, _)| *p == rel)
            .map(|(_, t)| *t)
            .ok_or_else(|| format!("no contract {rel}"))?;
        Ok(serde_json::from_str(text)?)
    }
}

/// The compiled contracts.
pub struct Contracts {
    commands: HashMap<String, Command>,
    validators: HashMap<String, jsonschema::Validator>,
}

fn compile(url: &str) -> Option<jsonschema::Validator> {
    jsonschema::draft202012::options()
        .with_retriever(Retriever)
        .build(&json!({"$ref": url}))
        .map_err(|e| tracing::error!(url, error = %e, "a Hotline contract does not compile"))
        .ok()
}

/// The contracts, compiled once.
pub fn contracts() -> &'static Contracts {
    static C: OnceLock<Contracts> = OnceLock::new();
    C.get_or_init(|| {
        let mut commands = HashMap::new();
        let mut validators = HashMap::new();
        for (path, text) in CONTRACTS {
            let Some(name) = path
                .strip_prefix("hotline/commands/")
                .and_then(|p| p.strip_suffix(".schema.json"))
            else {
                continue;
            };
            let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
            let tier = if v["x-news-tier"] == "H" {
                Tier::H
            } else {
                Tier::R
            };
            commands.insert(
                name.to_owned(),
                Command {
                    name: name.to_owned(),
                    tier,
                    issue: v["x-news-status"].as_str().unwrap_or("").to_owned(),
                    secret: text.contains("\"x-news-secret\": true"),
                },
            );
            for part in ["input", "output"] {
                if let Some(val) = compile(&format!("{BASE}{path}#/$defs/{part}")) {
                    validators.insert(format!("{name}/{part}"), val);
                }
            }
        }
        for (path, _) in CONTRACTS {
            if let Some(topic) = path
                .strip_prefix("hotline/events/")
                .and_then(|p| p.strip_suffix(".schema.json"))
                && let Some(val) = compile(&format!("{BASE}{path}#/$defs/data"))
            {
                validators.insert(format!("event:{topic}"), val);
            }
        }
        for shape in ["request", "reply", "event"] {
            if let Some(val) = compile(&format!("{BASE}hotline/{shape}.schema.json")) {
                validators.insert(format!("frame:{shape}"), val);
            }
        }
        Contracts {
            commands,
            validators,
        }
    })
}

impl Contracts {
    pub fn command(&self, name: &str) -> Option<&Command> {
        self.commands.get(name)
    }

    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.commands.values()
    }

    fn first_error(&self, key: &str, v: &Value) -> Option<String> {
        let val = self.validators.get(key)?;
        val.iter_errors(v)
            .next()
            .map(|e| format!("{e} at {}", e.instance_path()))
    }

    /// Whether every contract compiled (a test checks it).
    pub fn complete(&self) -> bool {
        self.commands.keys().all(|c| {
            self.validators.contains_key(&format!("{c}/input"))
                && self.validators.contains_key(&format!("{c}/output"))
        }) && ["request", "reply", "event"]
            .iter()
            .all(|s| self.validators.contains_key(&format!("frame:{s}")))
    }

    /// `usage` when `args` break the command's `$defs/input`. For a command with an `x-news-secret`
    /// field the error names only where and which rule failed, never the value (ADR 0019 §9.3).
    pub fn check_args(&self, cmd: &str, args: &Value) -> Result<(), NewsError> {
        if self.command(cmd).is_some_and(|c| c.secret) {
            let Some(val) = self.validators.get(&format!("{cmd}/input")) else {
                return Ok(());
            };
            return match val.iter_errors(args).next() {
                None => Ok(()),
                Some(e) => {
                    let e = format!("{} breaks {}", e.instance_path(), e.schema_path());
                    Err(NewsError::usage(format!("{cmd}: invalid args: {e}"))
                        .with_details(json!({"schema_error": e})))
                }
            };
        }
        match self.first_error(&format!("{cmd}/input"), args) {
            None => Ok(()),
            Some(e) => Err(NewsError::usage(format!("{cmd}: invalid args: {e}"))
                .with_details(json!({"schema_error": e}))),
        }
    }

    /// The first way `data` breaks the command's `$defs/output`.
    pub fn check_output(&self, cmd: &str, data: &Value) -> Result<(), String> {
        self.first_error(&format!("{cmd}/output"), data)
            .map_or(Ok(()), Err)
    }

    pub fn check_event(&self, topic: &str, data: &Value) -> Result<(), String> {
        self.first_error(&format!("event:{topic}"), data)
            .map_or(Ok(()), Err)
    }

    /// The first way a whole frame breaks `request`, `reply` or `event`.
    pub fn check_frame(&self, shape: &str, v: &Value) -> Result<(), String> {
        self.first_error(&format!("frame:{shape}"), v)
            .map_or(Ok(()), Err)
    }
}

// ---- Admission ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Integrity {
    Untrusted,
    Low,
    Medium,
    High,
    System,
}

/// Who a client is, decided at connect from the kernel's facts (ADR 0019 §6.2): the packaged Board
/// (pinned package family, installed image, pinned signer), or anything else with the reason it is
/// not Board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Client {
    PackagedBoard {
        full_name: String,
    },
    /// The installed `news.exe` running `news mcp` for a Claude Code session (ADR 0020): H-tier only
    /// for [`AGENT_COMMANDS`].
    Agent,
    Other(Refusal),
}

/// The H-tier commands an [`Client::Agent`] may send (ADR 0020). Everything else H stays Board-only.
/// A gate answer from an agent is also refused by the service unless its deployment is `local` and its
/// write API is on loopback.
pub const AGENT_COMMANDS: [&str; 5] = [
    "run.start",
    "run.cancel",
    "gate.approve",
    "gate.changes",
    "gate.reject",
];

/// What the server knows about a connected client (read by `news-win` from the kernel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub pid: u32,
    pub same_user: bool,
    pub integrity: Integrity,
    /// The client is in the service's root marker job (spawned for a run).
    pub in_marker_job: bool,
    pub client: Client,
    pub image: Option<String>,
}

impl Peer {
    /// An agent peer (`news mcp`; tests and in-process callers).
    pub fn agent() -> Self {
        Self {
            client: Client::Agent,
            ..Self::board()
        }
    }

    /// A trusted Board peer (tests and in-process callers).
    pub fn board() -> Self {
        Self {
            pid: std::process::id(),
            same_user: true,
            integrity: Integrity::Medium,
            in_marker_job: false,
            client: Client::PackagedBoard {
                full_name: "News.Board_1.0.0.0_x64__test".into(),
            },
            image: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    WrongUser,
    LowIntegrity,
    Elevated,
    InAiJob,
    NotOurImage,
    NotBoard,
    NotInstalledPackage,
    BadSignature,
    UnpinnedSigner,
    BoardNotTrusted,
}

impl Refusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Refusal::WrongUser => "wrong_user",
            Refusal::LowIntegrity => "low_integrity",
            Refusal::Elevated => "elevated",
            Refusal::InAiJob => "in_ai_job",
            Refusal::NotOurImage => "not_our_image",
            Refusal::NotBoard => "not_board",
            Refusal::NotInstalledPackage => "not_installed_package",
            Refusal::BadSignature => "bad_signature",
            Refusal::UnpinnedSigner => "unpinned_signer",
            Refusal::BoardNotTrusted => "board_not_trusted",
        }
    }
}

/// The admission rule (ADR 0008 §8.2, ADR 0019 §6.2). R: any same-user peer at Medium or above
/// (spawned processes included). H: also exactly Medium (an elevated client is refused), not in the
/// marker job, and a Board client, checked in that order.
pub fn admit(tier: Tier, p: &Peer) -> Result<(), Refusal> {
    if !p.same_user {
        return Err(Refusal::WrongUser);
    }
    if p.integrity < Integrity::Medium {
        return Err(Refusal::LowIntegrity);
    }
    if tier == Tier::R {
        return Ok(());
    }
    if p.integrity > Integrity::Medium {
        return Err(Refusal::Elevated);
    }
    if p.in_marker_job {
        return Err(Refusal::InAiJob);
    }
    match &p.client {
        Client::PackagedBoard { .. } => Ok(()),
        // An agent is Board-only for every H command but its own list: see [`admit_command`].
        Client::Agent => Err(Refusal::NotBoard),
        Client::Other(r) => Err(*r),
    }
}

/// [`admit`] for one command: an agent client is also admitted to the H commands in
/// [`AGENT_COMMANDS`], with the same user, integrity and marker-job checks (so a process inside a
/// run's AI job can never answer its own gate). Any other client is decided by [`admit`].
pub fn admit_command(cmd: &str, tier: Tier, p: &Peer) -> Result<(), Refusal> {
    if tier == Tier::H && p.client == Client::Agent && AGENT_COMMANDS.contains(&cmd) {
        admit(Tier::R, p)?;
        if p.integrity > Integrity::Medium {
            return Err(Refusal::Elevated);
        }
        if p.in_marker_job {
            return Err(Refusal::InAiJob);
        }
        return Ok(());
    }
    admit(tier, p)
}

// ---- Events ------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub seq: u64,
    pub topic: String,
    pub at: DateTime<Utc>,
    pub data: Value,
}

impl Event {
    pub fn frame(&self) -> Value {
        json!({"v": PROTOCOL, "event": self.topic, "seq": self.seq, "at": self.at, "data": self.data})
    }
}

/// The event bus: `seq` counts from 1 per service process.
pub struct Bus {
    tx: broadcast::Sender<Event>,
    seq: AtomicU64,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            tx: broadcast::channel(LAG).0,
            seq: AtomicU64::new(0),
        }
    }
}

impl Bus {
    pub fn emit(&self, topic: &str, data: Value) {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.tx.send(Event {
            seq,
            topic: topic.to_owned(),
            at: Utc::now(),
            data,
        });
    }

    pub fn subscribe(&self) -> (u64, broadcast::Receiver<Event>) {
        (self.seq.load(Ordering::SeqCst), self.tx.subscribe())
    }
}

// ---- The server loop ---------------------------------------------------------------------------

/// What the server loop needs from the service.
pub trait Service: Send + Sync + 'static {
    /// Run a command already admitted and validated; the result is the envelope's `data`.
    fn handle<'a>(
        &'a self,
        cmd: &'a str,
        args: Value,
        peer: &'a Peer,
    ) -> BoxFut<'a, Result<Value, NewsError>>;
    /// The service is `up` (before that only `service.ping` is answered).
    fn ready(&self) -> bool;
    /// An H-tier command was refused: log it and record it (`hotline_refusals`).
    fn refused<'a>(&'a self, cmd: &'a str, peer: &'a Peer, refusal: Refusal) -> BoxFut<'a, ()>;
    fn bus(&self) -> &Bus;
}

fn reply(id: Value, env: &Envelope) -> Value {
    json!({"v": PROTOCOL, "id": id, "envelope": serde_json::to_value(env).unwrap_or(Value::Null)})
}

fn err_reply(id: Value, e: NewsError) -> Value {
    reply(id, &Envelope::err(e))
}

/// Serve one connection until it closes, idles out, breaks the protocol, or (for a subscription) the
/// peer stops reading for [`EVENT_WRITE`], closes, or sends anything. A peer under another user or
/// below Medium integrity is dropped at once, without a reply.
pub async fn serve_conn<S>(mut stream: S, peer: Peer, svc: Arc<dyn Service>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    if let Err(r @ (Refusal::WrongUser | Refusal::LowIntegrity)) = admit(Tier::R, &peer) {
        tracing::warn!(
            pid = peer.pid,
            refusal = r.as_str(),
            "Hotline client refused at connect"
        );
        return;
    }
    let c = contracts();
    loop {
        let body = match tokio::time::timeout(IDLE, read_frame(&mut stream)).await {
            Err(_) | Ok(Err(FrameError::Closed)) | Ok(Err(FrameError::Io(_))) => return,
            Ok(Err(e @ (FrameError::Empty | FrameError::TooLarge(_)))) => {
                let _ = write_frame(
                    &mut stream,
                    &err_reply(Value::Null, NewsError::usage(format!("bad frame: {e:?}"))),
                )
                .await;
                return;
            }
            // Zeroed when dropped: a `credential.set` frame carries a value (ADR 0019 §9.3).
            Ok(Ok(b)) => zeroize::Zeroizing::new(b),
        };
        let Ok(mut req) = serde_json::from_slice::<Value>(&body) else {
            let _ = write_frame(
                &mut stream,
                &err_reply(Value::Null, NewsError::usage("the frame is not JSON")),
            )
            .await;
            return;
        };
        let id = req
            .get("id")
            .filter(|i| i.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 64))
            .cloned()
            .unwrap_or(Value::Null);
        if req["v"] != PROTOCOL {
            let e = NewsError::usage("unsupported protocol version")
                .with_details(json!({"supported": [PROTOCOL]}));
            let _ = write_frame(&mut stream, &err_reply(id, e)).await;
            continue;
        }
        let cmd_name = req["cmd"].as_str().unwrap_or_default().to_owned();
        let Some(cmd) = c.command(&cmd_name) else {
            let _ = write_frame(
                &mut stream,
                &err_reply(
                    id,
                    NewsError::usage(format!("unknown command {cmd_name:?}")),
                ),
            )
            .await;
            continue;
        };
        // Moved, not copied, so a secret value has one owner, which the handler wipes.
        let args = req.get_mut("args").map_or_else(|| json!({}), Value::take);
        if let Err(e) = c.check_args(&cmd_name, &args) {
            let _ = write_frame(&mut stream, &err_reply(id, e)).await;
            continue;
        }
        if cmd.tier == Tier::H
            && let Err(r) = admit_command(&cmd_name, Tier::H, &peer)
        {
            svc.refused(&cmd_name, &peer, r).await;
            let e = NewsError::gated(format!("{cmd_name} is accepted only from Board"))
                .with_details(json!({"refusal": r.as_str()}))
                .with_text("This action can only be taken in Board.");
            let _ = write_frame(&mut stream, &err_reply(id, e)).await;
            continue;
        }
        if !svc.ready() && cmd_name != "service.ping" {
            let e = NewsError::upstream("the Bureau service is not up yet").with_text(
                "The Bureau service is starting or waiting for the database; try again shortly.",
            );
            let _ = write_frame(&mut stream, &err_reply(id, e)).await;
            continue;
        }
        if cmd_name == "subscribe" {
            let topics: Vec<String> = args["topics"]
                .as_array()
                .map(|t| {
                    t.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let (seq, mut rx) = svc.bus().subscribe();
            let ok = Envelope::ok(json!({"topics": topics, "seq": seq}));
            if write_frame(&mut stream, &reply(id, &ok)).await.is_err() {
                return;
            }
            // A subscription is the connection's last request: the client sends nothing more, so a
            // read that returns at all (EOF, an error or a frame) ends it, even on a quiet topic.
            let (mut rd, mut wr) = tokio::io::split(stream);
            let mut probe = [0u8; 1];
            loop {
                let ev = tokio::select! {
                    r = rx.recv() => match r {
                        Ok(ev) => ev,
                        Err(broadcast::error::RecvError::Lagged(n)) => Event {
                            seq: 0,
                            topic: "lagged".into(),
                            at: Utc::now(),
                            data: json!({"missed": n}),
                        },
                        Err(broadcast::error::RecvError::Closed) => return,
                    },
                    _ = rd.read(&mut probe) => return,
                };
                if ev.topic != "lagged" && !topics.contains(&ev.topic) {
                    continue;
                }
                let frame = ev.frame();
                let write = tokio::time::timeout(EVENT_WRITE, write_frame(&mut wr, &frame));
                if !matches!(write.await, Ok(Ok(()))) {
                    tracing::warn!(pid = peer.pid, "dropping a subscriber that stopped reading");
                    return;
                }
            }
        }
        let env = match svc.handle(&cmd_name, args, &peer).await {
            Ok(data) => Envelope::ok(data),
            Err(e) => Envelope::err(e),
        };
        if write_frame(&mut stream, &reply(id, &env)).await.is_err() {
            return;
        }
    }
}

// ---- The client --------------------------------------------------------------------------------

/// Send one request and read its reply's envelope (the CLI and Board).
pub async fn call<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    id: &str,
    cmd: &str,
    args: Value,
) -> Result<Value, NewsError> {
    let req = json!({"v": PROTOCOL, "id": id, "cmd": cmd, "args": args});
    write_frame(stream, &req)
        .await
        .map_err(|e| NewsError::upstream(format!("Hotline write failed: {e}")))?;
    let body = read_frame(stream)
        .await
        .map_err(|e| NewsError::upstream(format!("Hotline read failed: {e:?}")))?;
    let v: Value = serde_json::from_slice(&body)
        .map_err(|e| NewsError::upstream(format!("Hotline reply is not JSON: {e}")))?;
    Ok(v["envelope"].clone())
}

/// The envelope's error code, if it failed.
pub fn error_code(envelope: &Value) -> Option<ErrorCode> {
    serde_json::from_value(envelope["error"]["code"].clone()).ok()
}

/// Where the server listens: the real pipe, or (tests only) a unique test pipe.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub pipe: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            pipe: PIPE_NAME.to_owned(),
        }
    }
}

impl ServerConfig {
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests() -> Self {
        Self {
            pipe: format!(r"\\.\pipe\news-hotline-test-{}", uuid::Uuid::new_v4()),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn every_contract_compiles_and_registers_its_tier() {
        let c = contracts();
        assert!(c.complete());
        assert_eq!(c.commands().count(), 37);
        for (name, tier) in [
            ("status", Tier::R),
            ("standing.get", Tier::R),
            ("run.start", Tier::H),
            ("standing.set", Tier::H),
            ("lineup.cancel", Tier::H),
            ("docker.start", Tier::H),
            ("huddle.answer", Tier::H),
            ("huddle.questions", Tier::R),
            ("form.submit", Tier::H),
            ("eval.items", Tier::R),
            ("sources.list", Tier::R),
            ("usage.history", Tier::R),
            ("eval.label", Tier::H),
            ("home.rollback", Tier::H),
            ("credential.set", Tier::H),
            ("credential.delete", Tier::H),
            ("credential.list", Tier::R),
            ("sources.probe", Tier::R),
            ("home.list", Tier::R),
        ] {
            assert_eq!(c.command(name).unwrap().tier, tier, "{name}");
        }
        assert!(
            c.check_args("run.start", &json!({"preset": "edition", "args": {}}))
                .is_ok()
        );
        let e = c
            .check_args("run.start", &json!({"preset": "nope", "args": {}}))
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Usage);
    }

    #[test]
    fn admission_table() {
        let base = Peer::board();
        let clients = [
            Client::PackagedBoard {
                full_name: "News.Board_1.0.7.0_x64__abc".into(),
            },
            Client::Other(Refusal::NotOurImage),
            Client::Other(Refusal::NotBoard),
            Client::Other(Refusal::NotInstalledPackage),
            Client::Other(Refusal::BadSignature),
            Client::Other(Refusal::UnpinnedSigner),
            Client::Other(Refusal::BoardNotTrusted),
            Client::Agent,
        ];
        for same_user in [false, true] {
            for integrity in [
                Integrity::Untrusted,
                Integrity::Low,
                Integrity::Medium,
                Integrity::High,
                Integrity::System,
            ] {
                for client in &clients {
                    for job in [false, true] {
                        let p = Peer {
                            same_user,
                            integrity,
                            client: client.clone(),
                            in_marker_job: job,
                            ..base.clone()
                        };
                        let base_ok = same_user && integrity >= Integrity::Medium;
                        assert_eq!(admit(Tier::R, &p).is_ok(), base_ok, "{p:?}");
                        let want = if !same_user {
                            Err(Refusal::WrongUser)
                        } else if integrity < Integrity::Medium {
                            Err(Refusal::LowIntegrity)
                        } else if integrity > Integrity::Medium {
                            Err(Refusal::Elevated)
                        } else if job {
                            Err(Refusal::InAiJob)
                        } else if *client == Client::Agent {
                            Err(Refusal::NotBoard)
                        } else if let Client::Other(r) = client {
                            Err(*r)
                        } else {
                            Ok(())
                        };
                        assert_eq!(admit(Tier::H, &p), want, "{p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_agent_may_send_only_its_own_h_commands_and_never_from_an_ai_job() {
        let agent = Peer::agent();
        for c in contracts().commands().filter(|c| c.tier == Tier::H) {
            let want = if AGENT_COMMANDS.contains(&c.name.as_str()) {
                Ok(())
            } else {
                Err(Refusal::NotBoard)
            };
            assert_eq!(admit_command(&c.name, Tier::H, &agent), want, "{}", c.name);
        }
        // The list names real H commands.
        for name in AGENT_COMMANDS {
            assert_eq!(contracts().command(name).unwrap().tier, Tier::H, "{name}");
        }
        // Never: credentials, Standing, the service, Board's own trust and home rollback.
        for never in [
            "credential.set",
            "credential.delete",
            "standing.set",
            "service.update",
            "docker.start",
            "docker.stop",
            "home.rollback",
            "form.submit",
            "eval.label",
        ] {
            assert_eq!(
                admit_command(never, Tier::H, &agent),
                Err(Refusal::NotBoard),
                "{never}"
            );
        }
        let marked = Peer {
            in_marker_job: true,
            ..Peer::agent()
        };
        assert_eq!(
            admit_command("run.start", Tier::H, &marked),
            Err(Refusal::InAiJob)
        );
        let elevated = Peer {
            integrity: Integrity::High,
            ..Peer::agent()
        };
        assert_eq!(
            admit_command("gate.approve", Tier::H, &elevated),
            Err(Refusal::Elevated)
        );
        let other_user = Peer {
            same_user: false,
            ..Peer::agent()
        };
        assert_eq!(
            admit_command("run.cancel", Tier::H, &other_user),
            Err(Refusal::WrongUser)
        );
        // The list is for agents only: a plain terminal client is refused the same commands.
        let terminal = Peer {
            client: Client::Other(Refusal::NotBoard),
            ..Peer::board()
        };
        assert_eq!(
            admit_command("run.start", Tier::H, &terminal),
            Err(Refusal::NotBoard)
        );
    }

    #[test]
    fn the_credential_name_enum_is_exactly_the_vault_registry() {
        let common: Value = serde_json::from_str(
            CONTRACTS
                .iter()
                .find(|(p, _)| *p == "hotline/common.schema.json")
                .unwrap()
                .1,
        )
        .unwrap();
        let mut listed: Vec<&str> = common["$defs"]["credentialName"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let mut registry: Vec<&str> = news_core::secrets::SECRETS.iter().map(|s| s.name).collect();
        listed.sort_unstable();
        registry.sort_unstable();
        assert_eq!(listed, registry);
        let c = contracts();
        for bad in ["../write-api-key", "github-token", "write-api-key.bin", ""] {
            assert!(
                c.check_args("credential.delete", &json!({"name": bad}))
                    .is_err(),
                "{bad:?}"
            );
        }
        // Only credential.set carries a secret.
        let secret: Vec<&str> = c
            .commands()
            .filter(|c| c.secret)
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(secret, ["credential.set"]);
    }

    #[test]
    fn a_secret_value_is_never_quoted_in_a_validation_error() {
        let c = contracts();
        let sentinel = "sentinel-secret-5b1e";
        for value in [
            json!(format!("{sentinel}\n")),
            json!(format!("{sentinel}{}", "x".repeat(4096))),
            json!(sentinel.as_bytes()),
        ] {
            let e = c
                .check_args(
                    "credential.set",
                    &json!({"name": "fred-api-key", "value": value}),
                )
                .unwrap_err();
            let all = format!("{} {}", e.message, e.details.clone().unwrap_or_default());
            assert!(!all.contains(sentinel), "{all}");
            assert!(all.contains("/value"), "{all}");
        }
        // The name is checked too, without quoting the value beside it.
        let e = c
            .check_args(
                "credential.set",
                &json!({"name": "nope", "value": sentinel}),
            )
            .unwrap_err();
        assert!(!format!("{e:?}").contains(sentinel));
    }

    #[tokio::test]
    async fn frames_round_trip_and_bad_lengths_fail() {
        for body in [b"{}".to_vec(), vec![b'x'; MAX_FRAME]] {
            let enc = encode(&body);
            let mut r = &enc[..];
            assert_eq!(read_frame(&mut r).await.unwrap(), body);
        }
        let mut r = &0u32.to_le_bytes()[..];
        assert!(matches!(read_frame(&mut r).await, Err(FrameError::Empty)));
        let big = ((MAX_FRAME + 1) as u32).to_le_bytes();
        let mut r = &big[..];
        assert!(matches!(
            read_frame(&mut r).await,
            Err(FrameError::TooLarge(_))
        ));
        let mut trunc = encode(b"{\"a\":1}");
        trunc.truncate(6);
        let mut r = &trunc[..];
        assert!(matches!(read_frame(&mut r).await, Err(FrameError::Io(_))));
        let mut r = &[][..];
        assert!(matches!(read_frame(&mut r).await, Err(FrameError::Closed)));
    }

    struct Fake(Bus);
    impl Service for Fake {
        fn handle<'a>(
            &'a self,
            cmd: &'a str,
            _: Value,
            _: &'a Peer,
        ) -> BoxFut<'a, Result<Value, NewsError>> {
            Box::pin(async move {
                match cmd {
                    "lineup.cancel" => Err(NewsError::not_found("no such run")),
                    _ => Ok(json!({"items": []})),
                }
            })
        }
        fn ready(&self) -> bool {
            true
        }
        fn refused<'a>(&'a self, _: &'a str, _: &'a Peer, _: Refusal) -> BoxFut<'a, ()> {
            Box::pin(async {})
        }
        fn bus(&self) -> &Bus {
            &self.0
        }
    }

    async fn round_trip(peer: Peer, cmd: &str, args: Value) -> Value {
        let (mut client, server) = tokio::io::duplex(1 << 21);
        let svc: Arc<dyn Service> = Arc::new(Fake(Bus::default()));
        let h = tokio::spawn(serve_conn(server, peer, svc));
        let env = call(&mut client, "t-1", cmd, args).await.unwrap();
        drop(client);
        let _ = h.await;
        env
    }

    #[tokio::test]
    async fn h_tier_commands_from_anything_but_board_are_gated() {
        let cli = Peer {
            client: Client::Other(Refusal::NotBoard),
            ..Peer::board()
        };
        let env = round_trip(cli.clone(), "lineup.cancel", json!({"run": "r_abcd1234"})).await;
        assert_eq!(env["error"]["code"], "gated");
        assert_eq!(env["error"]["details"]["refusal"], "not_board");
        let marked = Peer {
            in_marker_job: true,
            ..Peer::board()
        };
        let env = round_trip(marked, "lineup.cancel", json!({"run": "r_abcd1234"})).await;
        assert_eq!(env["error"]["details"]["refusal"], "in_ai_job");
        // A read from the terminal is fine; the same H command from Board reaches the handler.
        let env = round_trip(cli, "run.presets", json!({})).await;
        assert_eq!(env["ok"], true);
        let env = round_trip(Peer::board(), "lineup.cancel", json!({"run": "r_abcd1234"})).await;
        assert_eq!(env["error"]["code"], "not_found");
        let env = round_trip(Peer::board(), "no.such", json!({})).await;
        assert_eq!(env["error"]["code"], "usage");
        let reply = json!({"v": 1, "id": "t-1", "envelope": env});
        contracts().check_frame("reply", &reply).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_busy_pipe_is_retried_with_backoff_not_given_up() {
        let mut tries = 0;
        let start = tokio::time::Instant::now();
        let got = retry_create(|| {
            tries += 1;
            if tries < 4 {
                Err("ERROR_PIPE_BUSY")
            } else {
                Ok(tries)
            }
        })
        .await;
        assert_eq!(got, 4);
        assert_eq!(start.elapsed(), Duration::from_millis(100 + 200 + 400));
    }

    #[tokio::test(start_paused = true)]
    async fn a_subscriber_that_stops_reading_is_dropped() {
        // A small buffer the client never drains: event writes block once it is full.
        let (mut client, server) = tokio::io::duplex(512);
        let fake = Arc::new(Fake(Bus::default()));
        let svc: Arc<dyn Service> = fake.clone();
        let h = tokio::spawn(serve_conn(server, Peer::board(), svc));
        let env = call(
            &mut client,
            "t-1",
            "subscribe",
            json!({"topics": ["service"]}),
        )
        .await
        .unwrap();
        assert_eq!(env["ok"], true);
        for i in 0..50 {
            fake.0.emit(
                "service",
                json!({"text": format!("line {i} {}", "x".repeat(64))}),
            );
        }
        // Paused time runs ahead while everything waits, so the write timeout fires at once.
        tokio::time::timeout(EVENT_WRITE * 2, h)
            .await
            .expect("the stalled subscriber still holds its connection")
            .unwrap();
        drop(client);
    }

    #[tokio::test]
    async fn a_subscriber_that_disconnects_on_a_quiet_topic_frees_its_connection() {
        let (mut client, server) = tokio::io::duplex(4096);
        let svc: Arc<dyn Service> = Arc::new(Fake(Bus::default()));
        let h = tokio::spawn(serve_conn(server, Peer::board(), svc));
        let env = call(
            &mut client,
            "t-1",
            "subscribe",
            json!({"topics": ["usage"]}),
        )
        .await
        .unwrap();
        assert_eq!(env["ok"], true);
        // No event is ever emitted; closing the client alone must end the subscription.
        drop(client);
        tokio::time::timeout(Duration::from_secs(5), h)
            .await
            .expect("the closed subscriber still holds its connection")
            .unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_on_the_last_instance_is_served_while_every_instance_is_busy() {
        let served = Arc::new(std::sync::Mutex::new(Vec::new()));
        let tries = Arc::new(AtomicU64::new(0));
        let (s, t) = (served.clone(), tries.clone());
        let accepts = AtomicU64::new(0);
        let lp = tokio::spawn(accept_loop(
            0u64,
            // The first instance gets a client at once; later ones wait forever.
            move |p| {
                let n = accepts.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    if n > 0 {
                        std::future::pending::<()>().await;
                    }
                    p
                })
            },
            move || {
                // Every instance is busy for the first ten tries.
                let n = t.fetch_add(1, Ordering::SeqCst) + 1;
                if n <= 10 {
                    Err("ERROR_PIPE_BUSY")
                } else {
                    Ok(n)
                }
            },
            move |p| s.lock().unwrap().push(p),
        ));
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(
            *served.lock().unwrap(),
            [0],
            "the connected client waits for a free instance"
        );
        assert!(tries.load(Ordering::SeqCst) < 10, "the pipe is still busy");
        lp.abort();
    }

    #[tokio::test]
    async fn form_submit_is_board_only_and_its_answer_is_checked_against_the_form() {
        let args = json!({"run": "r_abcd1234", "form": "huddle.calibration", "round": 1,
                          "form_sha": "0".repeat(64),
                          "answer": {"labels": [{"a": 1, "b": 2, "winner": "a"}], "search_console": "fine"}});
        let terminal = Peer {
            client: Client::Other(Refusal::NotBoard),
            ..Peer::board()
        };
        let env = round_trip(terminal, "form.submit", args.clone()).await;
        assert_eq!(env["error"]["details"]["refusal"], "not_board", "{env}");
        assert_eq!(error_code(&env).map(ErrorCode::exit_code), Some(7));
        // From Board, an answer the form's schema refuses never reaches the handler.
        let mut tie = args.clone();
        tie["answer"]["labels"][0]["winner"] = json!("tie");
        let mut extra = args.clone();
        extra["answer"]["mood"] = json!("good");
        for bad in [tie, extra] {
            let env = round_trip(Peer::board(), "form.submit", bad).await;
            assert_eq!(env["error"]["code"], "usage", "{env}");
        }
        let env = round_trip(Peer::board(), "form.submit", args).await;
        assert_eq!(env["ok"], true, "{env}");
    }

    #[tokio::test]
    async fn eval_label_is_board_only_and_a_label_must_name_its_kind() {
        let judge = json!({"kind": "judge", "judge": "tone", "item": "j0123456789", "pass": false});
        let pair = json!({"kind": "pair", "item": "g3-c1-s2", "same": true});
        let terminal = Peer {
            client: Client::Other(Refusal::NotBoard),
            ..Peer::board()
        };
        for args in [judge.clone(), pair.clone()] {
            let env = round_trip(terminal.clone(), "eval.label", args.clone()).await;
            assert_eq!(env["error"]["details"]["refusal"], "not_board", "{env}");
            assert_eq!(error_code(&env).map(ErrorCode::exit_code), Some(7));
            let env = round_trip(Peer::board(), "eval.label", args).await;
            assert_eq!(env["ok"], true, "{env}");
        }
        // A judge that does not exist, a pair label with a judge, and a label with no verdict are refused.
        let mut other = judge.clone();
        other["judge"] = json!("vibes");
        let mut mixed = pair.clone();
        mixed["judge"] = json!("tone");
        for bad in [
            other,
            mixed,
            json!({"kind": "judge", "judge": "tone", "item": "j1"}),
        ] {
            let env = round_trip(Peer::board(), "eval.label", bad).await;
            assert_eq!(env["error"]["code"], "usage", "{env}");
        }
        // Reading the next items is not a label: a terminal may.
        let env = round_trip(
            terminal,
            "eval.items",
            json!({"kind": "judge", "judge": "tone"}),
        )
        .await;
        assert_eq!(env["ok"], true, "{env}");
    }

    #[tokio::test]
    async fn another_user_is_dropped_without_a_reply() {
        let (mut client, server) = tokio::io::duplex(1024);
        let svc: Arc<dyn Service> = Arc::new(Fake(Bus::default()));
        let peer = Peer {
            same_user: false,
            ..Peer::board()
        };
        tokio::spawn(serve_conn(server, peer, svc));
        let r = call(&mut client, "t-1", "status", json!({})).await;
        assert!(r.is_err());
    }
}
