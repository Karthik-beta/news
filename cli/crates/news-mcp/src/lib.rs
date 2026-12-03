//! `news mcp`: a local MCP server over stdio, MCP specification revision 2026-07-28 (ADR 0020), that lets
//! a Claude Code session operate the Bureau the way Board does, within the rights the service gives an
//! agent client (`news_hotline::AGENT_COMMANDS`).
//!
//! The protocol follows `workers/mcp` (the cloud server): stateless, no handshake for 2026-07-28 clients
//! (their requests carry the version and capabilities in `params._meta`), and a dual-era `initialize` for
//! clients of earlier revisions, answered without any session. Transport is one JSON-RPC message per
//! line on stdin and stdout; nothing else is ever written to stdout. The tools are in [`tools`]; what
//! they talk to is a [`Backend`] (the Hotline in production, a fake Bureau in tests).

pub mod tools;

use news_core::NewsError;
use news_hotline::BoxFut;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

pub const MODERN_VERSION: &str = "2026-07-28";
pub const LEGACY_VERSIONS: [&str; 2] = ["2025-11-25", "2025-06-18"];
const META: &str = "io.modelcontextprotocol/";
const MAX_RESULT_BYTES: usize = 512 * 1024;

pub mod err {
    pub const PARSE: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const UNSUPPORTED_VERSION: i64 = -32022;
}

const INSTRUCTIONS: &str = "Operate News's Bureau, the way Board does. Start with bureau_status (what runs, what waits, what is wrong). \
gates_list and gate_get show what waits for approval, with the subject to read; gate_answer approves, requests changes or rejects it \
and works only on the local deployment (approvals on live are Board-only). run_start starts a preset run (presets_list shows presets \
and their arguments), run_cancel cancels one. jobs_dead and jobs_retry list and requeue dead jobs; events_summary reads what a \
deployment recorded. Credentials, settings and the service itself are not reachable from here. Numbers come from the Bureau; never \
convert currencies, units or fiscal periods.";

/// What the tools talk to. `op` is a Hotline command (`status`, `run.start`, …), or one of the three
/// operations that do not go over the Hotline (`jobs.dead`, `jobs.retry`, `events.summary`).
pub trait Backend: Send + Sync {
    fn call<'a>(&'a self, op: &'a str, args: Value) -> BoxFut<'a, Result<Value, NewsError>>;
}

/// A Hotline reply's envelope as a result: its `data`, or its `error`.
pub fn envelope(env: &Value) -> Result<Value, NewsError> {
    if env["ok"] == true {
        return Ok(env["data"].clone());
    }
    Err(
        serde_json::from_value(env["error"].clone()).unwrap_or_else(|e| {
            NewsError::internal(format!("the Bureau's reply is not an envelope: {e}"))
        }),
    )
}

/// A JSON-RPC error.
#[derive(Debug)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
    fn with(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

fn supported() -> Vec<&'static str> {
    std::iter::once(MODERN_VERSION)
        .chain(LEGACY_VERSIONS)
        .collect()
}

fn server_info() -> Value {
    json!({"name": "news-bureau", "title": "News Bureau", "version": news_core::VERSION})
}

enum Era {
    Modern,
    Legacy,
}

/// The server: one per process, with the session's memory of which gate subjects it has shown.
pub struct Server {
    tools: tools::Tools,
}

impl Server {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self {
            tools: tools::Tools::new(backend),
        }
    }

    /// The reply to one line of input, or `None` for a notification.
    pub async fn handle_line(&self, line: &str) -> Option<Value> {
        let Ok(raw) = serde_json::from_str::<Value>(line) else {
            return Some(rpc_error(
                &Value::Null,
                RpcError::new(err::PARSE, "Parse error"),
            ));
        };
        let id = raw.get("id").cloned();
        let msg = match parse(&raw) {
            Ok(m) => m,
            Err(e) => {
                let id = id
                    .filter(|i| i.is_string() || i.is_i64())
                    .unwrap_or(Value::Null);
                return Some(rpc_error(&id, e));
            }
        };
        // A notification (no id): accepted, never answered.
        let id = id?;
        Some(match self.respond(&msg).await {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(e) => rpc_error(&id, e),
        })
    }

    async fn respond(&self, msg: &Value) -> Result<Value, RpcError> {
        let method = msg["method"].as_str().unwrap_or_default();
        let meta_version = msg["params"]["_meta"].get(format!("{META}protocolVersion"));
        if method == "initialize" {
            // The earlier revisions' handshake only; 2026-07-28 clients send requests directly.
            if meta_version.is_some() {
                return Err(RpcError::new(
                    err::METHOD_NOT_FOUND,
                    format!("initialize is not part of {MODERN_VERSION}; send requests directly"),
                )
                .with(json!({"supported": supported()})));
            }
            let want = msg["params"]["protocolVersion"]
                .as_str()
                .unwrap_or_default();
            let version = LEGACY_VERSIONS
                .iter()
                .find(|v| **v == want)
                .unwrap_or(&LEGACY_VERSIONS[0]);
            return Ok(
                json!({"protocolVersion": version, "capabilities": {"tools": {"listChanged": false}},
                             "serverInfo": server_info(), "instructions": INSTRUCTIONS}),
            );
        }
        let era = negotiate(msg, meta_version)?;
        let result = match method {
            "server/discover" if matches!(era, Era::Modern) => json!({
                "supportedVersions": supported(),
                "capabilities": {"tools": {"listChanged": false}},
                "instructions": INSTRUCTIONS,
                "ttlMs": 0,
                "cacheScope": "private",
            }),
            "ping" => json!({}),
            "tools/list" => json!({"tools": tools::list()}),
            "tools/call" => self.call_tool(&msg["params"]).await?,
            other => {
                let other: String = other.chars().take(100).collect();
                return Err(RpcError::new(
                    err::METHOD_NOT_FOUND,
                    format!("Method not found: {other}"),
                ));
            }
        };
        Ok(match era {
            Era::Modern => {
                let mut r = result;
                r["resultType"] = json!("complete");
                r["_meta"] = json!({format!("{META}serverInfo"): server_info()});
                r
            }
            Era::Legacy => result,
        })
    }

    async fn call_tool(&self, params: &Value) -> Result<Value, RpcError> {
        let name = params["name"]
            .as_str()
            .ok_or_else(|| RpcError::new(err::INVALID_PARAMS, "params.name must be a string"))?;
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let Some(outcome) = self.tools.call(name, args).await else {
            let name: String = name.chars().take(100).collect();
            return Err(RpcError::new(
                err::INVALID_PARAMS,
                format!("Unknown tool: {name}"),
            ));
        };
        let fail =
            |text: String| json!({"content": [{"type": "text", "text": text}], "isError": true});
        Ok(match outcome {
            Err(text) => fail(text),
            Ok(out) => {
                let result = json!({"content": [{"type": "text", "text": out.text}],
                                    "structuredContent": out.data, "isError": false});
                if result.to_string().len() > MAX_RESULT_BYTES {
                    fail(format!(
                        "The result of {name} is too large; narrow it with its arguments."
                    ))
                } else {
                    result
                }
            }
        })
    }
}

fn parse(raw: &Value) -> Result<Value, RpcError> {
    let bad = |m: &str| RpcError::new(err::INVALID_REQUEST, m);
    if raw.is_array() {
        return Err(bad("Batch requests are not supported"));
    }
    if raw["jsonrpc"] != "2.0" || !raw["method"].as_str().is_some_and(|m| m.len() <= 100) {
        return Err(bad("Invalid JSON-RPC request"));
    }
    if raw
        .get("id")
        .is_some_and(|i| !(i.is_string() || i.is_i64() || i.is_u64()))
    {
        return Err(bad("id must be a string or an integer"));
    }
    if raw.get("params").is_some_and(|p| !p.is_object()) {
        return Err(RpcError::new(
            err::INVALID_PARAMS,
            "params must be an object",
        ));
    }
    Ok(raw.clone())
}

/// The request's era. A 2026-07-28 request names its version and capabilities in `_meta` (stdio has no
/// headers to mirror them in); without a version it is an earlier revision's, served the same way.
fn negotiate(msg: &Value, version: Option<&Value>) -> Result<Era, RpcError> {
    let Some(version) = version else {
        return Ok(Era::Legacy);
    };
    let Some(v) = version.as_str() else {
        return Err(RpcError::new(
            err::INVALID_PARAMS,
            format!("{META}protocolVersion must be a string"),
        ));
    };
    if v != MODERN_VERSION {
        return Err(
            RpcError::new(err::UNSUPPORTED_VERSION, "Unsupported protocol version")
                .with(json!({"supported": supported(), "requested": v})),
        );
    }
    if !msg["params"]["_meta"][format!("{META}clientCapabilities")].is_object() {
        return Err(RpcError::new(
            err::INVALID_PARAMS,
            format!("Missing required _meta field {META}clientCapabilities"),
        ));
    }
    Ok(Era::Modern)
}

fn rpc_error(id: &Value, e: RpcError) -> Value {
    let mut error = json!({"code": e.code, "message": e.message});
    if let Some(d) = e.data {
        error["data"] = d;
    }
    let mut out = json!({"jsonrpc": "2.0", "error": error});
    if !id.is_null() {
        out["id"] = id.clone();
    }
    out
}

/// Serve `reader` (one JSON-RPC message per line) until it ends, writing replies to `writer`.
pub async fn serve<R, W>(reader: R, mut writer: W, backend: Arc<dyn Backend>) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let server = Server::new(backend);
    let mut lines = reader.lines();
    // shortcut: a line is read whole before any size check; stdin is the local client's, so there is no
    // cap on a request's size here, upgrade if a remote transport is ever added.
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle_line(&line).await {
            writer.write_all(format!("{reply}\n").as_bytes()).await?;
            writer.flush().await?;
        }
    }
    Ok(())
}
