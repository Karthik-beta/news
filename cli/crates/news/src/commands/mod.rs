//! Command routing. Built commands live in their own modules. Every command is built now (the last
//! stubs, `news corrections`, came with #21); the G-tier forms are always gated.

mod ai;
mod calendar;
mod components;
mod corrections;
mod db;
mod entities;
mod eval;
mod fixer;
mod home;
mod jobs;
mod nose;
mod press;
mod proof;
mod render;
mod run;
mod schema;
mod sources;
mod stories;
mod update;
mod wire;

use crate::cli::*;
use news_core::shape::DEFAULT_LIMIT;
use news_core::{NewsError, NewsResult, Shape};
use serde_json::Value;

/// What a command returns before shaping.
#[derive(Debug)]
pub struct Reply {
    pub data: Value,
    pub warnings: Vec<String>,
    /// Items when no `--limit` is given.
    pub default_limit: usize,
}

impl Reply {
    pub fn new(data: Value) -> Self {
        Self {
            data,
            warnings: Vec::new(),
            default_limit: DEFAULT_LIMIT,
        }
    }
    pub fn default_limit(mut self, n: usize) -> Self {
        self.default_limit = n;
        self
    }
}

/// Run one parsed command. `path` is the dotted command path (`jobs.claim`).
pub async fn run(cli: Cli, _path: &str, shape: &Shape) -> NewsResult<Reply> {
    use Command as C;
    match cli.command {
        C::Version => Ok(Reply::new(
            serde_json::json!({ "news": news_core::VERSION }),
        )),
        C::Db(cmd) => db::run(cmd).await,
        C::Components => components::list(),
        C::Component { component_type } => components::show(&component_type),
        C::Schema { command } => schema::command(&command),
        C::Jobs(cmd) => jobs::run(cmd, shape).await,
        C::Ai(AiCmd::Schema { step }) => schema::ai(&step),

        C::Sources(cmd) => sources::run(cmd).await,
        // Wire and Clerk from the terminal (tier W): one source, discover, then fetch, then parse.
        C::Discover { source } => wire::discover(source).await,
        C::Fetch { source } => wire::fetch(&source).await,
        C::Parse { source } => wire::parse(&source).await,
        // Working files of published pages (Press); Wire's `work.prune` job keeps the raw snapshots.
        C::Prune => press::prune().await,
        C::Run(cmd) => run::run(cmd).await,
        C::Standing(cmd) => run::standing(cmd).await,
        C::Service(cmd) => run::service(cmd).await,
        // `main` runs Board before the parser; this arm is for completeness.
        C::Board(_) => Err(NewsError::usage(
            "news board opens a window and is run directly",
        )),
        // G tier: the CLI forms are always gated (ADR 0008 §6.3).
        C::Publish { .. } => run::gated("publish"),
        C::Home(HomeCmd::Publish { .. }) => run::gated("home publish"),
        C::Eval(EvalCmd::Promote { .. }) => run::gated("eval promote"),
        C::Corrections(CorrectionsCmd::Resolve { action, .. }) if action == "update" => {
            run::gated("corrections resolve --action update")
        }
        C::Calendar(cmd) => calendar::run(cmd).await,
        C::Entities(cmd) => entities::run(cmd).await,
        C::Related { story } => fixer::related(&story).await,
        C::Stories(cmd) => stories::run(cmd).await,
        C::Plan { run } => nose::plan(&run).await,
        C::Scores(cmd) => nose::scores(cmd).await,
        C::Stats => press::stats().await,
        C::Save { story, file } => render::save(&story, &file),
        C::Render { story } => render::render(&story).await,
        C::Check { story } => proof::check(&story).await,
        C::Brief { story } => fixer::brief(&story).await,
        C::Ai(cmd) => ai::run(cmd).await,
        C::Review(ReviewCmd::Weekly) => nose::review_weekly().await,
        C::Eval(EvalCmd::Run {
            suite,
            prompt_version,
        }) => eval::run(&suite, prompt_version.as_deref()).await,
        C::Eval(EvalCmd::Report { eval_run }) => eval::report(&eval_run).await,
        C::Eval(EvalCmd::Draft { pairs }) => eval::draft(pairs).await,
        C::Eval(EvalCmd::Export) => eval::export().await,
        C::Update { page } => update::run(&page).await,
        C::Home(cmd) => home::run(cmd).await,
        C::Corrections(cmd) => corrections::run(cmd).await,
    }
}

/// Commands that do real work in this build. Everything else is a stub.
#[cfg(test)]
pub const BUILT: &[&str] = &[
    "version",
    "db.migrate",
    "db.status",
    "components",
    "component",
    "schema",
    "jobs.list",
    "jobs.dead",
    "jobs.claim",
    "jobs.heartbeat",
    "jobs.complete",
    "jobs.fail",
    "jobs.retry",
    "ai.schema",
    "run.presets",
    "run.status",
    "run.lineup",
    "run.list",
    "standing.show",
    "standing.history",
    "service.run",
    "service.install",
    "service.uninstall",
    "service.stage",
    "service.trust-board",
    "service.start",
    "service.stop",
    "service.status",
    "board",
    "publish",
    "home.publish",
    "home.candidates",
    "home.save",
    "home.check",
    "home.preview",
    "home.show",
    "eval.run",
    "eval.report",
    "eval.promote",
    "eval.draft",
    "eval.export",
    "calendar.upcoming",
    "calendar.sync",
    "calendar.late",
    "entities.resolve",
    "entities.show",
    "entities.unresolved",
    "sources.list",
    "sources.show",
    "sources.health",
    "sources.probe",
    "sources.sync",
    "discover",
    "fetch",
    "parse",
    "plan",
    "prune",
    "stats",
    "scores.explain",
    "scores.weights",
    "scores.label",
    "scores.propose",
    "scores.adopt",
    "review.weekly",
    "stories.show",
    "stories.members",
    "stories.similar",
    "save",
    "render",
    "ai.input",
    "ai.accept",
    "ai.fallback",
    "check",
    "brief",
    "related",
    "update",
    "corrections.pull",
    "corrections.show",
    "corrections.resolve",
];

/// Dotted names of the commands that have a contract file.
#[cfg(test)]
pub fn schema_commands() -> Vec<String> {
    schema::commands()
}

/// Open the database from `DATABASE_URL` / `NEWS_DB_SCHEMA`; the schema must exist, so queries never
/// fall back to `public`.
pub async fn database(max: u32) -> NewsResult<(news_store::PgPool, news_store::DbConfig)> {
    let (pool, cfg) = open_database(max).await?;
    news_store::require_schema(&pool, &cfg.schema).await?;
    Ok((pool, cfg))
}

/// [`database`] without the schema check, for `db migrate` (which creates it) and `db status`.
pub async fn open_database(max: u32) -> NewsResult<(news_store::PgPool, news_store::DbConfig)> {
    let cfg = news_store::DbConfig::from_env()?;
    let pool = news_store::connect(&cfg, max).await?;
    Ok((pool, cfg))
}

/// Read a JSON file, or stdin for `-`.
pub fn read_json(path: &str) -> NewsResult<Value> {
    let text = if path == "-" {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)
            .map_err(|e| NewsError::usage(format!("cannot read stdin: {e}")))?;
        s
    } else {
        std::fs::read_to_string(path)
            .map_err(|e| NewsError::not_found(format!("cannot read {path}: {e}")))?
    };
    serde_json::from_str(&text)
        .map_err(|e| NewsError::validation(format!("{path} is not valid JSON: {e}")))
}
