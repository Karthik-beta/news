//! The terminal's read-only view of Chief (Bureau §6.4, ADR 0008 §11): `news run presets | status
//! [<run>] | lineup | list [--active]` and `news standing show [<key>] | history [<key>]`, run in this
//! process against PostgreSQL through the same functions the Hotline handlers call, so they work with
//! the service down and give identical JSON. Starts, gate answers, pause, resume, cancel and settings
//! changes have no CLI form: Board sends them over the Hotline.

use super::{Reply, database};
use crate::cli::{RunCmd, ServiceCmd, StandingCmd};
use news_core::shape::MAX_LIMIT;
use news_core::{NewsError, NewsResult};
use news_service::reads::{self, ReadCtx};
use serde_json::{Value, json};

async fn read(cmd: &str, args: Value, with_state: bool) -> NewsResult<Reply> {
    if cmd == "run.presets" {
        return Ok(Reply::new(news_chief::presets::catalogue_json()));
    }
    let (db, _) = database(2).await?;
    let state = if with_state {
        news_service::ping_state().await
    } else {
        news_chief::board::ServiceState::Down
    };
    let cx = ReadCtx {
        state,
        policy: None,
        stopper: None,
        now: chrono::Utc::now(),
    };
    let data = reads::read(&db, cmd, &args, &cx)
        .await
        .unwrap_or_else(|| Err(NewsError::internal(format!("{cmd} is not a read"))))?;
    Ok(Reply::new(data).default_limit(MAX_LIMIT))
}

pub async fn run(cmd: RunCmd) -> NewsResult<Reply> {
    match cmd {
        RunCmd::Presets => read("run.presets", json!({}), false).await,
        RunCmd::Status { run: None } => read("status", json!({}), true).await,
        RunCmd::Status { run: Some(r) } => read("run.show", json!({"run": r}), false).await,
        RunCmd::Lineup => read("lineup.list", json!({}), false).await,
        RunCmd::List { active } => {
            read(
                "run.list",
                json!({"active": active, "limit": MAX_LIMIT}),
                false,
            )
            .await
        }
    }
}

pub async fn standing(cmd: StandingCmd) -> NewsResult<Reply> {
    match cmd {
        StandingCmd::Show { key } => read("standing.get", json!({"prefix": key}), false).await,
        StandingCmd::History { key } => {
            read(
                "standing.history",
                json!({"key": key, "limit": MAX_LIMIT}),
                false,
            )
            .await
        }
    }
}

/// Why Redirection Guard is off, when it is: set once by `news service run`, before anything else.
static GUARD_OFF: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Pin the telemetry settings recorded in `database.env`'s text (see `news_store::TELEMETRY_VARS`).
fn pin_telemetry(text: &str) {
    news_telemetry::pin_settings(
        news_store::TELEMETRY_VARS
            .iter()
            .filter_map(|k| Some(((*k).to_owned(), news_store::dotenv_value(text, k)?))),
    );
}

/// Where PostgreSQL is, and warnings for the service log. Once `news service install` has recorded
/// the settings (`news_win::DB_FILE` in the admin-only install folder) only those are used: the
/// environment and the repository's `.env` can be written at the user's unelevated level, so they
/// must not choose the database the elevated service trusts (`.env` is read only to say when it
/// names another database). Without them the SCM's service refuses; a console run (`scm` false)
/// takes the environment, or, when `DATABASE_URL` is not set there, `DATABASE_URL` and
/// `NEWS_DB_SCHEMA` from the repository's `.env` (ADR 0007 decision 11: `.env` keeps the bootstrap
/// values). The recorded settings also pin the write API's origin (`news_press::api::pin_origin`).
/// Nothing else is read from the files and nothing is put in the process environment, so tool
/// children still never see it.
fn db_config(scm: bool) -> NewsResult<(news_store::DbConfig, Vec<String>)> {
    use news_store::{DbConfig, SCHEMA_VAR, URL_VAR, dotenv_value};
    let installed = news_win::install_paths()
        .ok()
        .and_then(|p| std::fs::read_to_string(p.dir.join(news_win::DB_FILE)).ok());
    if let Some(text) = installed {
        let cfg = DbConfig::from_lookup(|k| dotenv_value(&text, k))?;
        // The write API's origin likewise: the key goes wherever it points, so never from the environment.
        news_press::api::pin_origin(dotenv_value(&text, news_press::api::ORIGIN_VAR));
        // Where events and spans go, and the deployment tag, are the recorded ones too.
        pin_telemetry(&text);
        let dotenv = news::registry::service_root()
            .ok()
            .and_then(|r| std::fs::read_to_string(r.join(".env")).ok())
            .unwrap_or_default();
        let changed = [URL_VAR, SCHEMA_VAR].iter().any(|k| {
            let now = dotenv_value(&dotenv, k);
            now.is_some() && now != dotenv_value(&text, k)
        });
        let warnings = changed
            .then(|| {
                "The repository's .env names another database than `news service install` \
                 recorded; the service uses the recorded one. Run `news service install` again to \
                 use the new settings."
                    .to_owned()
            })
            .into_iter()
            .collect();
        return Ok((cfg, warnings));
    }
    if scm {
        return Err(NewsError::precondition(
            "the database settings `news service install` records are missing",
        )
        .with_hint(
            "run `news service install` again in the repository (it asks for administrator rights)",
        ));
    }
    if std::env::var(URL_VAR).is_ok_and(|v| !v.is_empty()) {
        return DbConfig::from_env().map(|c| (c, vec![]));
    }
    let path = news::registry::service_root()
        .map(|r| r.join(".env"))
        .map_err(|m| {
            NewsError::precondition(format!(
                "{URL_VAR} is not set and there is no repository .env to read it from: {m}"
            ))
        })?;
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if dotenv_value(&text, URL_VAR).is_none_or(|v| v.is_empty()) {
        return Err(NewsError::precondition(format!(
            "{URL_VAR} is not set in the environment or in {}",
            path.display()
        ))
        .with_hint("run `bun run setup` in the repository, then start the service again"));
    }
    DbConfig::from_lookup(|k| dotenv_value(&text, k)).map(|c| (c, vec![]))
}

/// Under the SCM, `NEWS_ROOT` and `NEWS_WORK_DIR` must not be set: they come from the user's
/// environment, which his unelevated processes can change, and would move the service's writes away
/// from the root it holds (the one `news service install` recorded).
fn refuse_root_settings() -> NewsResult<()> {
    match ["NEWS_ROOT", "NEWS_WORK_DIR"]
        .into_iter()
        .find(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
    {
        None => Ok(()),
        Some(var) => Err(NewsError::precondition(format!(
            "{var} is set in the service's environment; the service works only in the root \
             `news service install` recorded"
        ))
        .with_hint(format!(
            "remove {var} from your user environment variables, then start the service again"
        ))),
    }
}

/// Make the held `root`'s `work/` the elevated service's before anything is written there
/// (`news_win::secure_work`): `work/` and everything in it become admin-only, so the user's
/// unelevated processes can read it but plant nothing in it, and every link already in it is
/// removed. Unelevated there is nothing to protect. An error means the service must not start.
fn secure(root: &std::path::Path) -> Result<(), String> {
    if !news_win::is_elevated() {
        return Ok(());
    }
    let work = root.join("work");
    // shortcut: resets and walks every file at each start; if work/ grows big enough to slow
    // starts, skip the reset when work/ is already owned by Administrators with a protected list.
    news_win::secure_work(&work)
        .map_err(|e| format!("cannot make {} admin-only: {e}", work.display()))
}

/// Record (or clear) the note beside the last error, once `root` is held and secured; returns the
/// warnings for the service log.
fn prepare(root: &std::path::Path) -> NewsResult<Vec<String>> {
    news_win::clear_note(root);
    let warnings: Vec<String> = GUARD_OFF.get().cloned().flatten().into_iter().collect();
    if let Some(w) = warnings.first() {
        let _ = news_win::write_note(root, w);
    }
    Ok(warnings)
}

/// Run the Bureau service until `shutdown` resolves; `true` when it stopped for an update restart.
/// `warnings` go to the service log once it is connected.
async fn host(
    shutdown: impl std::future::Future<Output = ()>,
    scm: bool,
    mut warnings: Vec<String>,
) -> NewsResult<bool> {
    let (cfg, db_warnings) = db_config(scm)?;
    warnings.extend(db_warnings);
    let mut opts = news_service::host::Options::new(cfg, news::registry::resolve);
    opts.handlers = news::registry::step_handlers();
    opts.on_connect = Some(std::sync::Arc::new(move |db, job| {
        let mut w = news::registry::install_service_ai(db, job);
        w.extend(warnings.iter().cloned());
        w
    }));
    let update = opts.update.clone();
    news_service::host::run(opts, shutdown).await?;
    Ok(update.restart_requested())
}

/// The body the SCM runs: a runtime of its own, until Stop. A non-zero exit code makes the failure
/// actions restart the service (after an update, or after an error).
fn scm_body(mut stop: tokio::sync::watch::Receiver<bool>) -> u32 {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => return 1,
    };
    // The recorded settings first: the OTLP exporter reads where to send spans when it starts.
    if let Some(text) = news_win::install_paths()
        .ok()
        .and_then(|p| std::fs::read_to_string(p.dir.join(news_win::DB_FILE)).ok())
    {
        pin_telemetry(&text);
    }
    let _guard = news_telemetry::init_tracing();
    // The SCM keeps only the exit code; the message goes where Board's offline banner reads it, once
    // the root and its work/ are held. If they cannot be, nothing is written under them.
    let root = news_win::recorded_root();
    let _held = match root.as_deref().map(news_win::hold_work).transpose() {
        Ok(held) => held,
        Err(e) => {
            tracing::error!("the service refused to start: {e}");
            return news_win::LINK_EXIT_CODE;
        }
    };
    if let Some(r) = &root {
        // Nothing is written under the root until work/ is the service's.
        if let Err(e) = secure(r) {
            tracing::error!("the service refused to start: {e}");
            return news_win::LINK_EXIT_CODE;
        }
        news_win::clear_last_error(r);
    }
    let ran = refuse_root_settings()
        .and_then(|()| root.as_deref().map(prepare).transpose())
        .and_then(|warnings| {
            rt.block_on(host(
                async move {
                    let _ = stop.wait_for(|s| *s).await;
                },
                true,
                warnings.unwrap_or_default(),
            ))
        });
    match ran {
        Ok(true) => news_service::update::RESTART_EXIT_CODE,
        Ok(false) => 0,
        Err(e) => {
            let message = match &e.hint {
                Some(h) => format!("{} ({h})", e.message),
                None => e.message.clone(),
            };
            tracing::error!("the service stopped: {}", news_win::redact_urls(&message));
            if let Some(r) = &root {
                let _ = news_win::write_last_error(r, &message);
            }
            news_win::ERROR_EXIT_CODE
        }
    }
}

/// `news service ...`: run (the SCM entry, or a console with `--console`), and the Windows
/// administration of the service (`install`, `uninstall`, `start`, `stop`, `status`).
pub async fn service(cmd: ServiceCmd) -> NewsResult<Reply> {
    match cmd {
        ServiceCmd::Run { console } => {
            // The service runs elevated and writes under folders the user's unelevated processes
            // could prepare: a junction planted there by one must not redirect it. Older Windows
            // lacks the policy; the note says so in `news service status` and Board's service log.
            let off = news_win::refuse_untrusted_junctions().err().map(|e| {
                format!(
                    "Redirection Guard is off ({e}): the service would follow a junction an \
                     unelevated process made."
                )
            });
            if let Some(w) = &off {
                tracing::warn!("{w}");
            }
            let _ = GUARD_OFF.set(off);
            // Board, unelevated, checks the Hotline's server is the installed news.exe by reading
            // this process's image path; a service's process does not let its own account do that.
            if let Err(e) = news_win::current_user_sid()
                .and_then(|sid| news_win::let_user_identify_this_process(&sid))
            {
                tracing::warn!(
                    "Board cannot check that this process is the installed news.exe: {e}"
                );
            }
            if !console {
                // Started by the SCM this blocks until Stop; from a terminal it fails with 1063 and
                // the service runs in this console instead.
                let started = tokio::task::spawn_blocking(|| {
                    news_win::scm::dispatch(news_service::install::SERVICE_NAME, scm_body)
                })
                .await
                .map_err(|e| NewsError::internal(format!("service task failed: {e}")))?;
                match started {
                    Ok(()) => return Ok(Reply::new(json!({"stopped": true}))),
                    Err(e)
                        if e.raw_os_error() == Some(news_win::scm::NOT_STARTED_BY_SCM)
                            || e.kind() == std::io::ErrorKind::Unsupported => {}
                    Err(e) => {
                        return Err(NewsError::precondition(format!(
                            "cannot hand the process to the Service Control Manager: {e}"
                        )));
                    }
                }
            }
            let root = news::registry::service_root().ok();
            let _held = root
                .as_deref()
                .map(news_win::hold_work)
                .transpose()
                .map_err(|e| NewsError::precondition(format!("refusing to start: {e}")))?;
            // Elevated, a console run writes as the service does, so the same settings are refused.
            if news_win::is_elevated() {
                refuse_root_settings()?;
            }
            let warnings = match &root {
                Some(r) => {
                    secure(r)
                        .map_err(|e| NewsError::precondition(format!("refusing to start: {e}")))?;
                    prepare(r)?
                }
                None => vec![],
            };
            let restart = host(
                async {
                    let _ = tokio::signal::ctrl_c().await;
                },
                false,
                warnings,
            )
            .await?;
            Ok(Reply::new(json!({"stopped": true, "updated": restart})))
        }
        ServiceCmd::Install {
            dry_run,
            account,
            root,
            elevated,
            sid,
            new_password,
        } => {
            let root = root.or_else(|| news_critic::golden::find_root().ok());
            let mut v = news_service::install::install(&news_service::install::InstallArgs {
                dry_run,
                elevated,
                account,
                root: root.clone(),
                sid,
                new_password,
            })?;
            // The elevated half has returned; load the source registry as the user, or Edition
            // refuses to start ("no source is enabled").
            if let (false, false, Some(root)) = (dry_run, elevated, root) {
                v["sources_synced"] = match super::sources::sync_into(&root).await {
                    Ok(n) => json!(n),
                    Err(e) => json!(format!(
                        "not synced: {}; run `news sources sync` in the repository",
                        e.message
                    )),
                };
            }
            Ok(Reply::new(v))
        }
        ServiceCmd::Uninstall { elevated } => {
            Ok(Reply::new(news_service::install::uninstall(elevated)?))
        }
        ServiceCmd::Stage { path, elevated } => {
            Ok(Reply::new(news_service::install::stage(&path, elevated)?))
        }
        ServiceCmd::TrustBoard { github_app, rotate } => Ok(Reply::new(
            news_service::trust::trust_board(rotate, &github_app).await?,
        )),
        ServiceCmd::Start => Ok(Reply::new(news_service::install::start()?)),
        ServiceCmd::Stop => Ok(Reply::new(news_service::install::stop()?)),
        ServiceCmd::Status => Ok(Reply::new(news_service::install::status()?)),
    }
}

/// The CLI forms of G-tier commands: always `gated` (ADR 0008 §6.3). Chief runs G-tier work in
/// process, as the authorised step of a live run; no shell, agent or `claude -p` can run one.
pub fn gated(command: &str) -> NewsResult<Reply> {
    Err(NewsError::gated(format!(
        "`news {command}` runs only as the authorised step of a live run"
    ))
    .with_hint("start the preset from Board; Chief runs this step itself (Bureau §5.5)"))
}
