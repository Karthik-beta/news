//! `news mcp` (ADR 0020): the MCP server's backend. Hotline commands go to the Bureau service over the
//! pipe, as Board's do, after the same check that the pipe's server is the installed `news.exe`. The
//! three operations that are not Hotline commands run here: `jobs dead` and `jobs retry` are the
//! terminal's own functions (PostgreSQL, `DATABASE_URL` as for `news jobs`, retry's 50-job limit), and
//! the events summary is `scripts/local-events.ts --json`.

use super::jobs;
use crate::cli::JobsCmd;
use news_core::{NewsError, Shape};
use news_hotline::BoxFut;
use news_mcp::Backend;
use serde_json::Value;

/// How long one call to the service may take: a start waits for the heavy slot's checks.
const CALL: std::time::Duration = std::time::Duration::from_secs(60);

pub struct Live;

impl Backend for Live {
    fn call<'a>(&'a self, op: &'a str, args: Value) -> BoxFut<'a, Result<Value, NewsError>> {
        Box::pin(async move {
            match op {
                "jobs.dead" => {
                    let class = args["class"].as_str().map(str::to_owned);
                    Ok(jobs::run(JobsCmd::Dead { class }, &Shape::default())
                        .await?
                        .data)
                }
                "jobs.retry" => {
                    let (job, class) = (
                        args["job"].as_i64(),
                        args["class"].as_str().map(str::to_owned),
                    );
                    Ok(jobs::run(JobsCmd::Retry { job, class }, &Shape::default())
                        .await?
                        .data)
                }
                "events.summary" => events(&args).await,
                cmd => tokio::time::timeout(CALL, hotline(cmd, args))
                    .await
                    .unwrap_or_else(|_| {
                        Err(NewsError::upstream(
                            "the Bureau service did not answer in time",
                        ))
                    }),
            }
        })
    }
}

/// `bun scripts/local-events.ts --json` in the repository, with the arguments the tool's schema checked
/// (the script validates them again before they reach SQL).
async fn events(args: &Value) -> Result<Value, NewsError> {
    let root = news::registry::service_root().map_err(|m| {
        NewsError::precondition(format!("cannot find the repository: {m}"))
            .with_hint("start Claude Code in the repository, or set NEWS_ROOT")
    })?;
    let mut cmd = tokio::process::Command::new("bun");
    cmd.current_dir(root)
        .args(["scripts/local-events.ts", "--json"]);
    for (flag, key) in [
        ("--since", "since"),
        ("--deployment", "deployment"),
        ("--run", "run"),
    ] {
        if let Some(v) = args[key].as_str() {
            cmd.args([flag, v]);
        }
    }
    let out = tokio::time::timeout(CALL, cmd.output())
        .await
        .map_err(|_| NewsError::upstream("the events query took too long"))?
        .map_err(|e| {
            NewsError::precondition(format!("cannot run bun: {e}")).with_hint("bun must be on PATH")
        })?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(NewsError::upstream(format!("the events query failed: {}", why.trim()))
            .with_hint("`bun run infra:up` starts ClickHouse; `bun run clickhouse:setup` adds the deployment column"));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| NewsError::internal(format!("the events query printed no JSON: {e}")))
}

#[cfg(windows)]
async fn hotline(cmd: &str, args: Value) -> Result<Value, NewsError> {
    let down = || {
        NewsError::upstream("cannot reach the Bureau service")
            .with_hint("start it from Board, or `news service start` in an administrator terminal; `news run status` shows its state")
    };
    let mut pipe = news_win::connect_client(news_hotline::PIPE_NAME).map_err(|_| down())?;
    let installed = news_win::install_paths()
        .map_err(|e| NewsError::internal(format!("cannot find the install folder: {e}")))?
        .exe;
    let server = news_win::server_image(&pipe).map_err(|_| down())?;
    if !news_win::same_image(&server, &installed.to_string_lossy()) {
        return Err(NewsError::precondition(format!(
            "the Hotline's server is {server}, not the installed {}; nothing was sent",
            installed.display()
        )));
    }
    let env = news_hotline::call(&mut pipe, "mcp", cmd, args).await?;
    news_mcp::envelope(&env)
}

#[cfg(not(windows))]
async fn hotline(_cmd: &str, _args: Value) -> Result<Value, NewsError> {
    Err(NewsError::precondition(
        "the Bureau service runs on Windows only",
    ))
}

/// Serve MCP on stdin and stdout until the client closes stdin.
pub async fn serve() -> std::io::Result<()> {
    let stdin = tokio::io::BufReader::new(tokio::io::stdin());
    news_mcp::serve(stdin, tokio::io::stdout(), std::sync::Arc::new(Live)).await
}
