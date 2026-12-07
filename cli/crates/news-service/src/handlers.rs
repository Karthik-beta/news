//! The Hotline's command handlers (ADR 0008 §8.4). The server loop (`news_hotline::serve_conn`) has
//! already admitted the peer and validated the args; these run the command.

use crate::State;
use crate::docker;
use crate::log::LogRing;
use crate::reads::{self, ReadCtx};
use crate::update::{self, UpdateGate};
use crate::vault::Vault;
use chrono::{DateTime, Utc};
use news_chief::gates::{Answer, Decision, FormAnswer};
use news_chief::presets;
use news_chief::state::Status;
use news_chief::{Chief, IfBusy, RunStopper, StartPolicy, StartReq, Started};
use news_core::NewsError;
use news_hotline::{BoxFut, Bus, Peer, Refusal, Service};
use news_store::{PgPool, map_err};
use serde_json::{Map, Value, json};
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// What the handlers use once the database is up.
pub struct Core {
    pub db: PgPool,
    pub chief: Chief,
    pub policy: Arc<dyn StartPolicy>,
    pub stopper: Arc<dyn RunStopper>,
}

/// The Bureau service as the Hotline sees it.
pub struct Bureau {
    pub state: Arc<State>,
    pub reason: RwLock<Option<String>>,
    pub bus: Arc<Bus>,
    pub log: Arc<LogRing>,
    pub started_at: DateTime<Utc>,
    pub core: RwLock<Option<Arc<Core>>>,
    /// `service.update`: stops `ai` and `publish` claims, then asks the host to restart.
    pub update: Arc<UpdateGate>,
    /// `docker.*`: the Docker command line (a fake in tests).
    pub docker: Arc<dyn docker::Runner>,
    /// Caps the `hotline_refusals` rows and log lines one process can cause.
    pub refusals: RefusalLimit,
    /// `credential.*`: the admin-only vault (ADR 0019 §9.2); `None` when it could not be opened.
    pub vault: Option<Arc<Vault>>,
    /// `sources.probe`: one probe per source per 30 seconds, for the whole service.
    pub probes: crate::probe::Cooldown,
    /// The deployment this service was installed for (`NEWS_DEPLOYMENT`; `live` unless it says `local`).
    /// An agent client may answer gates only on `local` (ADR 0020).
    pub deployment: String,
    /// The write API's pinned origin (`NEWS_API_ORIGIN`): agent gate answers also need it on loopback.
    pub api_origin: Option<String>,
}

/// At most [`RefusalLimit::PER_MINUTE`] recorded H-tier refusals per client pid per minute (security
/// review on #10, finding 10): a same-user loop could otherwise grow `hotline_refusals` without end.
#[derive(Debug, Default)]
pub struct RefusalLimit(
    std::sync::Mutex<Option<(std::time::Instant, std::collections::HashMap<u32, u32>)>>,
);

impl RefusalLimit {
    pub const PER_MINUTE: u32 = 10;

    /// Whether to record one more refusal from `pid` at `now`.
    pub fn allow(&self, pid: u32, now: std::time::Instant) -> bool {
        let mut g = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (start, counts) = g.get_or_insert_with(|| (now, Default::default()));
        if now.duration_since(*start) >= Duration::from_secs(60) {
            (*start, *counts) = (now, Default::default());
        }
        let n = counts.entry(pid).or_insert(0);
        *n += 1;
        *n <= Self::PER_MINUTE
    }
}

impl Bureau {
    pub fn new(state: Arc<State>, bus: Arc<Bus>, log: Arc<LogRing>) -> Self {
        Self {
            state,
            reason: RwLock::new(None),
            bus,
            log,
            started_at: Utc::now(),
            core: RwLock::new(None),
            update: Arc::new(UpdateGate::default()),
            docker: docker::default_runner(),
            refusals: RefusalLimit::default(),
            vault: None,
            probes: Default::default(),
            deployment: news_telemetry::DEFAULT_DEPLOYMENT.to_owned(),
            api_origin: None,
        }
    }

    pub fn with_vault(mut self, vault: Option<Arc<Vault>>) -> Self {
        self.vault = vault;
        self
    }

    pub fn with_deployment(mut self, deployment: String) -> Self {
        self.deployment = deployment;
        self
    }

    pub fn with_api_origin(mut self, origin: Option<String>) -> Self {
        self.api_origin = origin;
        self
    }

    /// What an agent client may do beyond the frame layer's list (ADR 0020), and the record of what it
    /// did: gate answers only on the `local` deployment, and every H-tier command from an agent, sent
    /// or refused, is a log line and a `service` event naming the client `agent` (ids only: never a note).
    async fn as_agent(&self, cmd: &str, args: Value) -> Result<Value, NewsError> {
        let what = ["run", "gate", "round", "preset"]
            .iter()
            .filter_map(|k| {
                args.get(*k).map(|v| {
                    format!(
                        "{k}={}",
                        v.as_str().map_or_else(|| v.to_string(), str::to_owned)
                    )
                })
            })
            .collect::<Vec<_>>()
            .join(" ");
        // `local` alone is not enough: left set beside the live origin, approvals would publish for real.
        let local = self.deployment == "local"
            && self
                .api_origin
                .as_deref()
                .is_some_and(news_press::api::is_loopback);
        let out = if cmd.starts_with("gate.") && !local {
            Err(NewsError::gated("approvals on live are Board-only")
                .with_hint("gate answers from an agent are accepted only when the service's NEWS_DEPLOYMENT is local and its NEWS_API_ORIGIN is on this machine (127.0.0.1, localhost or [::1])")
                .with_text("Approvals on live are Board-only: an agent may answer gates only on the local deployment."))
        } else {
            self.dispatch(cmd, args).await
        };
        let (level, result) = match &out {
            Ok(_) => ("info", "ok".to_owned()),
            Err(e) => ("warn", format!("refused or failed ({})", e.code.as_str())),
        };
        let line = self.log.push(
            level,
            "agent",
            &format!("agent {cmd} {what}: {result}"),
            None,
        );
        self.bus.emit("service", line);
        out
    }

    /// `credential.set`, `credential.delete`, `credential.list` (ADR 0019 §9.3). A value is taken out
    /// of the args into a buffer zeroed on drop, written to the vault and never logged, echoed or put
    /// in an error or event; the log and the bus get the credential's name only.
    fn credential(&self, cmd: &str, mut args: Value) -> Result<Value, NewsError> {
        // Taken first, so the value is wiped on every path out, errors included.
        let value = match args.get_mut("value").map(Value::take) {
            Some(Value::String(v)) => Some(zeroize::Zeroizing::new(v)),
            _ => None,
        };
        let vault = self.vault.as_deref().ok_or_else(|| {
            NewsError::precondition("the service could not open its credential vault")
                .with_hint("the service log says why; it needs to run elevated, as installed")
        })?;
        if cmd == "credential.list" {
            let items: Vec<Value> = news_core::secrets::SECRETS
                .iter()
                .map(|s| {
                    let at = vault.changed_at(s);
                    let used = news_core::secrets::last_use(s.name);
                    json!({"name": s.name, "label": s.label, "used_by": s.used_by,
                           "set": at.is_some(), "changed_at": at,
                           "last_used_at": used.used_at, "last_ok_at": used.ok_at,
                           "last_error_code": used.error_code})
                })
                .collect();
            let set = items.iter().filter(|i| i["set"] == true).count();
            let text = format!("{set} of {} credentials set.", items.len());
            return Ok(json!({"items": items, "text": text}));
        }
        // The contract's enum held already; the registry decides again before any path is built.
        let s = news_core::secrets::secret(args["name"].as_str().unwrap_or_default())
            .ok_or_else(|| NewsError::usage("unknown credential"))?;
        let say = |what: &str| {
            let line = self.log.push(
                "info",
                "credential",
                &format!("credential {} {what}", s.name),
                None,
            );
            self.bus.emit("service", line);
        };
        if cmd == "credential.delete" {
            vault.delete(s).map_err(|e| {
                NewsError::internal(format!("cannot remove it from the vault: {e}"))
            })?;
            say("removed");
            return Ok(json!({"name": s.name, "set": false,
                             "text": format!("{} removed from the service's vault.", s.label)}));
        }
        let value = value.ok_or_else(|| NewsError::usage("credential.set needs a value"))?;
        vault
            .set(s, &value)
            .map_err(|e| NewsError::internal(format!("cannot write the vault: {e}")))?;
        drop(value);
        say("set");
        Ok(json!({"name": s.name, "set": true,
                  "changed_at": vault.changed_at(s).unwrap_or_else(Utc::now),
                  "text": format!("{} saved in the service's vault.", s.label)}))
    }

    pub fn with_update(mut self, gate: Arc<UpdateGate>) -> Self {
        self.update = gate;
        self
    }

    pub fn with_docker(mut self, runner: Arc<dyn docker::Runner>) -> Self {
        self.docker = runner;
        self
    }

    /// `docker.status`, `docker.start`, `docker.stop`: the blocking command line runs off the reactor.
    async fn docker_cmd(&self, cmd: &str, args: &Value) -> Result<Value, NewsError> {
        let runner = self.docker.clone();
        let (cmd, name) = (
            cmd.to_owned(),
            args["container"].as_str().unwrap_or_default().to_owned(),
        );
        tokio::task::spawn_blocking(move || match cmd.as_str() {
            "docker.status" => Ok(docker::status(runner.as_ref())),
            other => docker::control(runner.as_ref(), &name, other == "docker.start"),
        })
        .await
        .map_err(|e| NewsError::internal(format!("docker task failed: {e}")))?
    }

    /// `service.update`: see [`crate::update`].
    async fn start_update(&self) -> Result<Value, NewsError> {
        let core = self.core()?;
        let paths = news_win::install_paths()
            .map_err(|e| NewsError::internal(format!("cannot find the install folder: {e}")))?;
        let running = std::env::current_exe()
            .map_err(|e| NewsError::internal(format!("cannot find this binary: {e}")))?;
        if !news_win::same_image(&running.to_string_lossy(), &paths.exe.to_string_lossy()) {
            return Err(NewsError::precondition(format!(
                "this service runs {}, not the installed {}: only the installed service updates itself",
                running.display(),
                paths.exe.display()
            ))
            .with_hint("run `news service install` (asks for administrator)"));
        }
        let (exe, staged) = (paths.exe, paths.staged);
        // Refused when the staged build has no recorded hash or does not match it.
        update::verify_staged(&staged)?;
        let waiting = update::in_flight(&core.db).await?;
        if self.update.begin() {
            let (gate, log, bus, db) = (
                self.update.clone(),
                self.log.clone(),
                self.bus.clone(),
                core.db.clone(),
            );
            tokio::spawn(async move {
                let say = |level: &str, msg: &str| {
                    bus.emit("service", log.push(level, "update", msg, None))
                };
                say("info", "update requested: waiting for a safe point");
                match update::finish(&db, &gate, &exe, &staged, Duration::from_secs(1)).await {
                    Ok(()) => say("info", "binary swapped: restarting the service"),
                    Err(e) => say("error", &format!("update failed: {}", e.message)),
                }
            });
        }
        let state = if waiting.is_empty() {
            "restarting"
        } else {
            "waiting_for_safe_point"
        };
        let text = update::text(&waiting);
        Ok(json!({"state": state, "waiting_on": waiting, "text": text}))
    }

    pub fn set_core(&self, core: Option<Arc<Core>>) {
        *self.core.write().unwrap_or_else(|p| p.into_inner()) = core;
    }

    pub fn set_reason(&self, r: Option<String>) {
        *self.reason.write().unwrap_or_else(|p| p.into_inner()) = r;
    }

    fn core(&self) -> Result<Arc<Core>, NewsError> {
        self.core
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .ok_or_else(|| NewsError::upstream("the Bureau service is not connected to PostgreSQL"))
    }

    async fn ping(&self) -> Value {
        let state = self.state.get();
        let (version, tz) = match self.core() {
            Ok(c) => match news_standing::current(&c.db).await {
                Ok(s) => (
                    Some(s.version),
                    news_standing::time_zone(&s).name().to_owned(),
                ),
                Err(_) => (None, "UTC".to_owned()),
            },
            Err(_) => (None, "UTC".to_owned()),
        };
        let reason = self
            .reason
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        json!({"service": "bureau", "state": state.as_str(), "reason": reason,
               "version": news_core::VERSION, "build": build(), "protocol": news_hotline::PROTOCOL,
               "pid": std::process::id(), "started_at": self.started_at,
               "settings_version": version, "time_zone": tz, "commands": commands(),
               "text": format!("Bureau service {}{}", state.as_str(),
                               reason.map(|r| format!(": {r}")).unwrap_or_default())})
    }

    async fn dispatch(&self, cmd: &str, args: Value) -> Result<Value, NewsError> {
        match cmd {
            "service.ping" => return Ok(self.ping().await),
            "service.log" => {
                return Ok(self.log.read(
                    args["after_seq"].as_u64().unwrap_or(0),
                    args["limit"].as_u64().unwrap_or(200) as usize,
                    args["level"].as_str(),
                ));
            }
            "docker.status" | "docker.start" | "docker.stop" => {
                return self.docker_cmd(cmd, &args).await;
            }
            "service.update" => return self.start_update().await,
            "credential.set" | "credential.delete" | "credential.list" => {
                return self.credential(cmd, args);
            }
            _ => {}
        }
        let core = self.core()?;
        if cmd == "sources.probe" {
            let source = args["source"].as_str().unwrap_or_default();
            return crate::probe::hotline(&core.db, source, &self.probes).await;
        }
        let now = core.chief.now();
        let cx = ReadCtx {
            state: self.state.get(),
            policy: Some(core.policy.as_ref()),
            stopper: Some(core.stopper.as_ref()),
            now,
        };
        if let Some(r) = reads::read(&core.db, cmd, &args, &cx).await {
            return r;
        }
        h_command(&core, cmd, &args, &self.bus).await
    }
}

/// `version+build` of this binary; Board compares it with its own after an update.
pub fn build() -> String {
    format!(
        "{}+{}",
        news_core::VERSION,
        option_env!("NEWS_BUILD_COMMIT").unwrap_or("dev")
    )
}

/// `service.ping`'s `commands`: the command table the server answers from (the contracts this binary
/// embeds; the `hotline_contract` test proves each has a handler), sorted. Board gates features on it.
fn commands() -> Vec<String> {
    let mut v: Vec<String> = news_hotline::contracts()
        .commands()
        .map(|c| c.name.clone())
        .collect();
    v.sort();
    v
}

fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn steps_of(preset: &str) -> Vec<Value> {
    presets::preset(preset).map_or_else(Vec::new, |p| {
        p.steps
            .iter()
            .enumerate()
            .map(|(i, s)| json!({"seq": i + 1, "id": s.id, "title": s.title, "kind": s.kind.as_str()}))
            .collect()
    })
}

/// The H-tier commands (only Board reaches them).
pub async fn h_command(
    core: &Core,
    cmd: &str,
    args: &Value,
    bus: &Bus,
) -> Result<Value, NewsError> {
    let chief = &core.chief;
    let run = args["run"].as_str().unwrap_or_default();
    match cmd {
        "run.start" => {
            let preset = args["preset"].as_str().unwrap_or_default();
            let if_busy = if args["if_busy"] == "queue" {
                IfBusy::Queue
            } else {
                IfBusy::Offer
            };
            let out = chief
                .start(StartReq::board(preset, obj(&args["args"]), if_busy))
                .await?;
            let (status, position) = match &out {
                Started::Running(_) => ("running", Value::Null),
                Started::Queued { position, .. } => ("queued", json!(position)),
                Started::Skipped { .. } => {
                    return Err(NewsError::internal("a Board start was skipped"));
                }
            };
            let r = out.run();
            let name = presets::preset(preset).map_or(preset, |p| p.name);
            Ok(
                json!({"run_id": r.run_id, "short_id": r.short_id, "preset": r.preset, "status": status,
                "position": position, "steps": steps_of(preset),
                "text": match status {
                    "running" => format!("{name} {} started.", r.short_id),
                    _ => format!("{name} {} queued, position {position}.", r.short_id),
                }}),
            )
        }
        "run.start_after_pause" => {
            let preset = args["preset"].as_str().unwrap_or_default();
            let (held, new, pos) = chief
                .start_after_pause(
                    preset,
                    obj(&args["args"]),
                    args["pause_run"].as_str().unwrap_or_default(),
                )
                .await?;
            Ok(
                json!({"paused": {"run_id": held.run_id, "short_id": held.short_id, "status": "pausing"},
                      "started": {"run_id": new.run_id, "short_id": new.short_id, "preset": new.preset,
                                  "status": "queued", "position": pos},
                      "text": format!("{} is pausing after its work in flight; {} {} starts when it has stopped.",
                                      held.short_id, new.preset, new.short_id)}),
            )
        }
        "gate.approve" | "gate.changes" | "gate.reject" => {
            let decision = match cmd {
                "gate.approve" => Decision::Approved,
                "gate.changes" => Decision::Changes,
                _ => Decision::Rejected,
            };
            let a = Answer {
                run,
                gate: args["gate"].as_str().unwrap_or_default(),
                round: args["round"].as_i64().unwrap_or(0) as i16,
                subject_sha: args["subject_sha"].as_str().unwrap_or_default(),
                decision,
                note: args["note"].as_str(),
            };
            let (r, status) = chief.answer(a.clone()).await?;
            Ok(
                json!({"decision": decision.as_str(), "run_id": r.run_id, "short_id": r.short_id,
                      "gate": a.gate, "round": a.round, "subject_sha": a.subject_sha,
                      "run_status": status.as_str(),
                      "text": format!("Gate {} of {} {}; the run is {}.", a.gate, r.short_id, decision.as_str(), status.as_str())}),
            )
        }
        "run.pause" => {
            let (r, mode, stalled) = chief.pause(run).await?;
            Ok(
                json!({"run_id": r.run_id, "short_id": r.short_id, "status": "pausing",
                "stop_mode": mode.as_str(), "stalled": stalled,
                "text": if stalled {
                    format!("{} has stalled: it is being stopped now.", r.short_id)
                } else {
                    format!("{} pauses once its work in flight has finished.", r.short_id)
                }}),
            )
        }
        "run.resume" => {
            let (r, to, pos) = chief.resume(run).await?;
            Ok(
                json!({"run_id": r.run_id, "short_id": r.short_id, "status": to.as_str(), "position": pos,
                "text": match to {
                    Status::Queued => format!("{} queued for the heavy slot, position {}.", r.short_id, pos.unwrap_or(1)),
                    _ => format!("{} resumed.", r.short_id),
                }}),
            )
        }
        "run.cancel" => {
            let (r, to, wrap) = chief.cancel(run).await?;
            Ok(
                json!({"run_id": r.run_id, "short_id": r.short_id, "status": to.as_str(), "wrap": wrap,
                "text": match to {
                    Status::Cancelled => format!("{} cancelled.", r.short_id),
                    _ => format!("{} is stopping; it ends cancelled when its work has stopped.", r.short_id),
                }}),
            )
        }
        "lineup.cancel" => {
            let (r, wrap) = chief.lineup_cancel(run).await?;
            Ok(
                json!({"run_id": r.run_id, "short_id": r.short_id, "status": "cancelled", "wrap": wrap,
                      "text": format!("{} removed from the Lineup.", r.short_id)}),
            )
        }
        "form.submit" => {
            let a = FormAnswer {
                run,
                form: args["form"].as_str().unwrap_or_default(),
                round: args["round"].as_i64().unwrap_or(0),
                form_sha: args["form_sha"].as_str().unwrap_or_default(),
                answer: args["answer"].clone(),
            };
            let (r, status) = chief.submit_form(a.clone()).await?;
            Ok(
                json!({"run_id": r.run_id, "short_id": r.short_id, "form": a.form, "round": a.round,
                      "run_status": status.as_str(),
                      "text": format!("Form {} of {} submitted; the run is {}.", a.form, r.short_id, status.as_str())}),
            )
        }
        "eval.label" => {
            let item = args["item"].as_str().unwrap_or_default();
            match args["kind"].as_str() {
                Some("judge") => {
                    let judge = args["judge"].as_str().unwrap_or_default();
                    news_critic::labels::label_judge(&core.db, judge, item, args["pass"] == true)
                        .await
                }
                _ => news_critic::labels::label_pair(&core.db, item, args["same"] == true).await,
            }
        }
        "huddle.answer" => {
            let labels = news_nose::huddle::parse_labels(args)?;
            let stored = news_nose::huddle::store_labels(&core.db, run, &labels).await?;
            Ok(json!({"stored": stored, "text": format!("{stored} answers stored.")}))
        }
        "home.rollback" => {
            let version = args["version"].as_i64().unwrap_or(0) as i32;
            let origin = news_press::api::origin()?;
            let api = news_home::api::HttpWriteApi::new(&origin)?;
            let out = news_home::rollback::rollback(
                &core.db,
                version,
                &api,
                news_press::api::write_key,
                news_home::api::Retry::default(),
            )
            .await?;
            let live = out["live_version"].as_i64().unwrap_or(0);
            let text = if out["already_live"] == true {
                format!("Curation v{live} is already live.")
            } else {
                format!("Curation v{live} is live again.")
            };
            let mut data = out;
            data["text"] = json!(text);
            Ok(data)
        }
        "standing.set" => {
            let base = args["base_version"].as_i64().unwrap_or(0) as i32;
            let changes: Vec<(String, Value)> = args["changes"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .map(|c| {
                            (
                                c["key"].as_str().unwrap_or_default().to_owned(),
                                c["value"].clone(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let check = |s: &news_standing::Schedule| -> Result<(), NewsError> {
                let p = presets::preset(&s.preset).ok_or_else(|| {
                    NewsError::validation(format!("unknown preset {:?}", s.preset))
                })?;
                p.resolve_args(&s.args).map(|_| ())
            };
            let r =
                news_standing::set(&core.db, base, &changes, args["note"].as_str(), &check).await?;
            bus.emit(
                "standing",
                json!({"version": r.version, "who": "board", "changes": r.changes}),
            );
            Ok(
                json!({"version": r.version, "created_at": r.created_at, "changes": r.changes,
                      "text": news_standing::set_text(&r)}),
            )
        }
        _ => Err(NewsError::usage(format!("unknown command {cmd:?}"))),
    }
}

impl Service for Bureau {
    fn handle<'a>(
        &'a self,
        cmd: &'a str,
        args: Value,
        peer: &'a Peer,
    ) -> BoxFut<'a, Result<Value, NewsError>> {
        // Only the H commands: an agent's reads are the terminal's, and are not recorded.
        let h = news_hotline::contracts()
            .command(cmd)
            .is_some_and(|c| c.tier == news_hotline::Tier::H);
        if h && peer.client == news_hotline::Client::Agent {
            return Box::pin(self.as_agent(cmd, args));
        }
        Box::pin(self.dispatch(cmd, args))
    }

    fn ready(&self) -> bool {
        self.state.get() == news_chief::board::ServiceState::Up
    }

    fn refused<'a>(&'a self, cmd: &'a str, peer: &'a Peer, refusal: Refusal) -> BoxFut<'a, ()> {
        Box::pin(async move {
            // The refusal itself still goes back to the peer; only the record is limited.
            if !self.refusals.allow(peer.pid, std::time::Instant::now()) {
                return;
            }
            let line = self.log.push(
                "warn",
                "hotline",
                &format!("refused {cmd} from pid {} ({})", peer.pid, refusal.as_str()),
                None,
            );
            self.bus.emit("service", line);
            if let Ok(core) = self.core() {
                let r = sqlx::query(
                    "insert into hotline_refusals (cmd, refusal, pid, image) values ($1, $2, $3, $4)",
                )
                .bind(cmd)
                .bind(refusal.as_str())
                .bind(peer.pid as i32)
                .bind(&peer.image)
                .execute(&core.db)
                .await
                .map_err(map_err);
                if let Err(e) = r {
                    tracing::warn!(error = %e, "could not record a Hotline refusal");
                }
            }
        })
    }

    fn bus(&self) -> &Bus {
        &self.bus
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// ADR 0019 §9.7: a sentinel set through the real handler, over the real server loop, is in the
    /// vault and nowhere else: not in any reply, error, log line or event. Windows and elevated only.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_credential_crosses_once_and_is_never_echoed_logged_or_put_in_an_error() {
        use news_hotline::{Peer, call, serve_conn};
        let Some((vault, base)) = crate::vault::tests::temp_vault("handler") else {
            return;
        };
        let vault = Arc::new(vault);
        let state = Arc::new(State::default());
        state.set(news_chief::board::ServiceState::Up);
        let bus = Arc::new(Bus::default());
        let (_, mut events) = bus.subscribe();
        let log = Arc::new(LogRing::default());
        let bureau =
            Arc::new(Bureau::new(state, bus.clone(), log.clone()).with_vault(Some(vault.clone())));
        let sentinel = format!("sentinel-cred-{}", crate::vault::tests::nanos());
        let mut replies = Vec::new();
        let mut send = async |peer: Peer, cmd: &str, args: Value| {
            let (mut client, server) = tokio::io::duplex(1 << 21);
            let svc: Arc<dyn Service> = bureau.clone();
            let h = tokio::spawn(serve_conn(server, peer, svc));
            let env = call(&mut client, "t-1", cmd, args).await.unwrap();
            drop(client);
            let _ = h.await;
            if env["ok"] == true {
                news_hotline::contracts()
                    .check_output(cmd, &env["data"])
                    .unwrap();
            }
            replies.push(env.to_string());
            env
        };
        let fred = json!({"name": "fred-api-key", "value": sentinel});
        let env = send(Peer::board(), "credential.set", fred.clone()).await;
        assert_eq!(env["data"]["set"], true, "{env}");
        let fred_s = news_core::secrets::secret("fred-api-key").unwrap();
        assert_eq!(vault.get(fred_s).unwrap().unwrap().as_str(), sentinel);
        // From anything but Board: gated, nothing changes.
        let terminal = Peer {
            client: news_hotline::Client::Other(news_hotline::Refusal::NotBoard),
            ..Peer::board()
        };
        let other = json!({"name": "fred-api-key", "value": format!("{sentinel}-terminal")});
        let env = send(terminal.clone(), "credential.set", other).await;
        assert_eq!(env["error"]["code"], "gated");
        assert_eq!(vault.get(fred_s).unwrap().unwrap().as_str(), sentinel);
        // Names outside the registry never reach a path; bad values are refused without quoting them.
        for (name, value) in [
            ("../fred-api-key", sentinel.clone()),
            ("github-token", sentinel.clone()),
            ("fred-api-key", format!("{sentinel}\n")),
            ("fred-api-key", format!("{sentinel}{}", "x".repeat(4096))),
        ] {
            let env = send(
                Peer::board(),
                "credential.set",
                json!({"name": name, "value": value}),
            )
            .await;
            assert_eq!(env["error"]["code"], "usage", "{env}");
        }
        assert!(!base.join("vault").join("github-token.bin").exists());
        // The Runner sent the key and FRED refused it: the list says when and why, never the value.
        news_core::secrets::note_use("FRED_API_KEY", news_core::secrets::key_outcome(403));
        let env = send(terminal, "credential.list", json!({})).await;
        let fred_row = env["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "fred-api-key")
            .unwrap()
            .clone();
        assert_eq!(fred_row["set"], true);
        assert!(fred_row["last_used_at"].is_string(), "{fred_row}");
        assert_eq!(fred_row["last_error_code"], "http_403");
        let env = send(
            Peer::board(),
            "credential.delete",
            json!({"name": "fred-api-key"}),
        )
        .await;
        assert_eq!(env["data"]["set"], false);
        assert!(vault.get(fred_s).unwrap().is_none());

        let all_log = log.read(0, 10_000, None).to_string();
        let mut all_events = String::new();
        while let Ok(e) = events.try_recv() {
            all_events += &e.data.to_string();
        }
        assert!(all_log.contains("credential fred-api-key set"), "{all_log}");
        for (what, text) in [
            ("replies", replies.join("\n")),
            ("log", all_log),
            ("events", all_events),
        ] {
            assert!(
                !text.contains("sentinel-cred-"),
                "the value is in the {what}: {text}"
            );
        }
    }

    /// ADR 0020 over the real server loop: an agent answers gates only on the local deployment with
    /// the write API on loopback, its credentials, Standing and service commands never get past the
    /// frame layer, and each H command it sends is a log line naming the client. No database: past the
    /// guards a command reaches the missing PostgreSQL and says so.
    #[tokio::test]
    async fn an_agent_answers_gates_only_locally_and_every_h_command_is_logged() {
        use news_hotline::{Peer, call, serve_conn};
        let sha = "0".repeat(64);
        let gate = json!({"run": "r_abcd1234", "gate": "plan", "round": 1, "subject_sha": sha});
        let start = json!({"preset": "edition", "args": {}});
        for (deployment, origin, answered) in [
            ("live", Some("https://api.example.com"), false),
            ("live", Some("http://127.0.0.1:8788"), false),
            ("local", Some("http://127.0.0.1:8788"), true),
            ("local", Some("http://localhost:8788"), true),
            ("local", Some("http://[::1]:8788"), true),
            // `local` left set after `.env` moved to the live origin: still Board-only.
            ("local", Some("https://api.example.com"), false),
            ("local", Some("http://localhost@api.example.com"), false),
            ("local", None, false),
        ] {
            let state = Arc::new(State::default());
            state.set(news_chief::board::ServiceState::Up);
            let log = Arc::new(LogRing::default());
            let bureau = Arc::new(
                Bureau::new(state, Arc::new(Bus::default()), log.clone())
                    .with_deployment(deployment.to_owned())
                    .with_api_origin(origin.map(str::to_owned)),
            );
            let send = async |peer: Peer, cmd: &str, args: Value| {
                let (mut client, server) = tokio::io::duplex(1 << 20);
                let svc: Arc<dyn Service> = bureau.clone();
                let h = tokio::spawn(serve_conn(server, peer, svc));
                let env = call(&mut client, "t-1", cmd, args).await.unwrap();
                drop(client);
                let _ = h.await;
                env
            };
            let env = send(Peer::agent(), "gate.approve", gate.clone()).await;
            if answered {
                assert_eq!(
                    env["error"]["code"], "upstream_unavailable",
                    "{origin:?}: {env}"
                );
            } else {
                assert_eq!(
                    env["error"]["code"], "gated",
                    "{deployment} {origin:?}: {env}"
                );
                assert_eq!(env["error"]["message"], "approvals on live are Board-only");
            }
            // Starting a run is allowed on live too; here it reaches the missing database.
            let env = send(Peer::agent(), "run.start", start.clone()).await;
            assert_eq!(env["error"]["code"], "upstream_unavailable", "{env}");
            // Board is not limited by the deployment.
            let env = send(Peer::board(), "gate.approve", gate.clone()).await;
            assert_eq!(env["error"]["code"], "upstream_unavailable", "{env}");
            // Never for an agent: credentials, Standing, the service.
            for (cmd, args) in [
                ("credential.delete", json!({"name": "fred-api-key"})),
                (
                    "standing.set",
                    json!({"base_version": 1, "changes": [{"key": "chief.stall_minutes", "value": 30}]}),
                ),
                ("service.update", json!({})),
                ("lineup.cancel", json!({"run": "r_abcd1234"})),
            ] {
                let env = send(Peer::agent(), cmd, args).await;
                assert_eq!(env["error"]["code"], "gated", "{cmd}: {env}");
                assert_eq!(env["error"]["details"]["refusal"], "not_board", "{cmd}");
            }
            let text = log.read(0, 100, None).to_string();
            assert!(text.contains("agent gate.approve"), "{deployment}: {text}");
            assert!(text.contains("agent run.start preset=edition"), "{text}");
            // Board's own call is not an agent action.
            assert_eq!(text.matches("agent gate.approve").count(), 1, "{text}");
            assert!(!text.contains("agent standing.set"), "{text}");
        }
    }

    #[test]
    fn refusals_are_recorded_ten_a_minute_per_pid() {
        let l = RefusalLimit::default();
        let t0 = std::time::Instant::now();
        assert!((0..10).all(|_| l.allow(7, t0)));
        assert!(!l.allow(7, t0 + Duration::from_secs(59)));
        // Another process has its own count; a new minute starts afresh.
        assert!(l.allow(8, t0));
        assert!(l.allow(7, t0 + Duration::from_secs(60)));
    }
}
