//! `news service install|uninstall|stage|start|stop|status` (ADR 0007 decision 12, spike item 1).
//!
//! Karthik runs `install` in his own terminal. Windows needs an administrator token to create a
//! service, so a terminal without one re-launches `news.exe` through the UAC prompt. The elevated copy
//! checks that the account resolves to his own SID, asks for his Windows password at a no-echo prompt
//! (the agent never handles it), copies the binary to `%ProgramFiles%\News\news.exe` in a folder only
//! administrators can write, grants his account the "Log on as a service" right, registers that path
//! under his own account with a delayed automatic start, restart on failure and only the privileges
//! the service needs, lets his account start and stop it (so Board's "Start service" needs no
//! elevation). It adds no log-on entry or Start menu shortcut: the WinUI Board brings its own, and the
//! service removes the egui Board's old ones once at start (ADR 0019 §12).
//! `--dry-run` prints the plan and changes nothing. Running `install` again updates the registration and the installed binary, which
//! keeps the stored password when the service already logs on as his account; after changing his
//! Windows password he runs `install --new-password`.
//!
//! `stage <path>` is the other elevated step: it copies a new build to `news.exe.new` in the same
//! folder and records its SHA-256 beside it, for `service.update` to verify before the swap.

use crate::update;
use news_core::NewsError;
use news_win::{InstallPaths, ServiceSpec};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The service's name in the SCM.
pub const SERVICE_NAME: &str = news_win::SERVICE_NAME;

pub const DISPLAY_NAME: &str = "News Bureau";

/// The file in the install folder that holds the repository root, for the service to read.
const ROOT_FILE: &str = news_win::ROOT_FILE;

pub const DESCRIPTION: &str =
    "News Bureau: Chief, Rota and the Dispatch workers. Controlled from Board.";

/// The service account: `.\user` for a local account (a Microsoft account is local too), or
/// `DOMAIN\user` on a domain.
pub fn account_for(user: &str, domain: &str, computer: &str) -> String {
    if domain.is_empty() || domain.eq_ignore_ascii_case(computer) {
        format!(r".\{user}")
    } else {
        format!(r"{domain}\{user}")
    }
}

/// The invoking user's account from the environment.
pub fn default_account() -> Option<String> {
    let user = std::env::var("USERNAME").ok().filter(|u| !u.is_empty())?;
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
    Some(account_for(&user, &domain, &computer))
}

/// The install folder: `%ProgramFiles%\News` (off Windows, the usual path, for `--dry-run`).
pub fn install_paths() -> InstallPaths {
    news_win::install_paths()
        .unwrap_or_else(|_| InstallPaths::under(Path::new(r"C:\Program Files")))
}

/// The repository root `install` recorded (the service starts in `C:\Windows\System32`, so it cannot
/// find one from its working directory), if any.
pub fn recorded_root() -> Option<PathBuf> {
    news_win::root_in(&install_paths().dir)
}

/// `exe` is the installed binary, never the one `install` was run from.
pub fn spec(exe: &Path, account: &str) -> ServiceSpec {
    ServiceSpec {
        name: SERVICE_NAME.to_owned(),
        display_name: DISPLAY_NAME.to_owned(),
        description: DESCRIPTION.to_owned(),
        exe: exe.to_path_buf(),
        args: vec!["service".to_owned(), "run".to_owned()],
        account: account.to_owned(),
    }
}

/// What `install` would do; never includes a password.
pub fn plan(spec: &ServiceSpec, source: &Path, root: Option<&Path>) -> Value {
    json!({
        "dry_run": true,
        "service": spec.name,
        "display_name": spec.display_name,
        "copy_from": source,
        "binary": spec.exe,
        "repo_root": root,
        "tools": found_tools().into_iter().map(|(n, p)| (n.to_owned(), json!(p))).collect::<serde_json::Map<_, _>>(),
        "arguments": spec.args.join(" "),
        "account": spec.account,
        "start": "automatic (delayed)",
        "on_failure": "restart after 5 s, then 60 s, then 60 s; reset after a day",
        "also_restarts_after": "an update (the service exits with a code of its own)",
        "privileges": "SeChangeNotifyPrivilege only",
        "steps": [
            "re-launch elevated (Windows asks for permission) unless already elevated",
            "check that the account resolves to the SID of the user who ran install",
            "ask for the account's Windows password at a prompt that does not echo; it goes to the SCM only; \
             skipped when the service already logs on as this account, unless --new-password",
            "copy this news.exe to the binary path, in a folder only administrators can write",
            "grant the account the 'Log on as a service' right",
            "create the service, or update it when it exists (--new-password changes the stored password)",
            "keep only SeChangeNotifyPrivilege in the service's token",
            "let the account query, start and stop the service without elevation",
            "record the repository root (repo_root) in the install folder, for Audit to read",
            "copy DATABASE_URL and NEWS_DB_SCHEMA from the repository's .env into the install \
             folder, readable only by administrators: the service uses only that copy, so run \
             install again after changing them",
            "record where docker, bun and claude are (absolute paths found on PATH now; claude also \
             in %USERPROFILE%\\.local\\bin) in the install folder: the service runs those, never a \
             PATH lookup",
            "back as the user: load the repository's data/sources registry into the database \
             (news sources sync; new sources only, never re-enables one you turned off)",
        ],
        "text": format!(
            "Would copy {} to {} and register service {} under {} (delayed automatic start, restart \
             on failure). Nothing was changed.",
            source.display(),
            spec.exe.display(),
            spec.name,
            spec.account
        ),
    })
}

/// What Karthik passes on the command line.
#[derive(Debug, Clone, Default)]
pub struct InstallArgs {
    pub dry_run: bool,
    /// Set by the elevated re-launch: pause at the end so its window can be read.
    pub elevated: bool,
    pub account: Option<String>,
    /// The News repository Audit reads, recorded in the install folder (the caller defaults it to the
    /// repository `install` was run from). Absolute, with `pipeline/eval/`.
    pub root: Option<PathBuf>,
    /// The invoking user's SID, passed to the elevated copy (which may run under another token).
    pub sid: Option<String>,
    /// Ask for the Windows password even when the service already logs on as this account (after
    /// Karthik changes his Windows password).
    pub new_password: bool,
}

/// A reinstall over a service that already logs on as `account` keeps the password the SCM holds; a
/// first install, another account, or `--new-password` asks for it.
fn needs_password(new_password: bool, installed_as: Option<&str>, account: &str) -> bool {
    new_password || !installed_as.is_some_and(|a| a.eq_ignore_ascii_case(account))
}

/// Why `news.exe.old` cannot be cleared: it is still running (an open Board window, a `news` process).
fn old_build_in_use(old: &Path, e: &std::io::Error) -> String {
    format!(
        "cannot remove {} ({e}): the previous build is still running, most likely an open Board window or a `news` process; close it and run install again",
        old.display()
    )
}

fn io(what: &str, e: std::io::Error) -> NewsError {
    let hint = match e.raw_os_error() {
        Some(5) => " (access denied: run it again and accept the administrator prompt)",
        Some(1069 | 1326) => " (the account name or password was rejected)",
        Some(1332) => " (no account has that name)",
        _ => "",
    };
    NewsError::precondition(format!("{what}: {e}{hint}"))
}

fn this_exe() -> Result<PathBuf, NewsError> {
    std::env::current_exe().map_err(|e| NewsError::internal(format!("cannot find news.exe: {e}")))
}

/// The elevated window stays open until Enter, so its result can be read.
fn pause_if(elevated: bool, result: &Result<Value, NewsError>) {
    if elevated {
        match result {
            Ok(_) => println!("\nDone. Press Enter to close this window."),
            Err(e) => println!("\nFailed: {}\nPress Enter to close this window.", e.message),
        }
        let mut s = String::new();
        let _ = std::io::stdin().read_line(&mut s);
    }
}

pub fn install(a: &InstallArgs) -> Result<Value, NewsError> {
    let source = this_exe()?;
    let account = a
        .account
        .clone()
        .or_else(default_account)
        .ok_or_else(|| NewsError::usage("cannot tell the account name; pass --account"))?;
    // It goes on the elevated command line and to LookupAccountNameW.
    if !news_win::is_clean_account(&account) {
        return Err(NewsError::usage(
            "the account name is empty, too long, or has a quote or a control character",
        ));
    }
    let root = check_root(a.root.as_deref())?;
    let paths = install_paths();
    let spec = spec(&paths.exe, &account);
    if a.dry_run {
        return Ok(plan(&spec, &source, root));
    }
    if !cfg!(windows) {
        return Err(NewsError::precondition(
            "the Bureau service is a Windows service",
        ));
    }
    let sid = match &a.sid {
        Some(s) => s.clone(),
        None => news_win::current_user_sid().map_err(|e| io("cannot read your account", e))?,
    };
    if !news_win::is_elevated() {
        if !news_win::is_user_sid(&sid) {
            return Err(NewsError::precondition(format!(
                "{sid} is not a local, Microsoft or domain account (S-1-5-21-...)"
            )));
        }
        println!("Windows will ask for permission to continue as administrator.");
        let mut args =
            format!("service install --elevated --account \"{account}\" --sid \"{sid}\"");
        if let Some(r) = root {
            args += &format!(" --root \"{}\"", r.display());
        }
        if a.new_password {
            args += " --new-password";
        }
        let code = news_win::relaunch_elevated(&source, &args)
            .map_err(|e| io("could not start the elevated install", e))?;
        if code != 0 {
            return Err(NewsError::precondition(format!(
                "the elevated install ended with code {code}; its window showed why"
            )));
        }
        return Ok(
            json!({"installed": true, "service": SERVICE_NAME, "account": account,
            "binary": paths.exe,
            "text": format!("{SERVICE_NAME} is installed under {account}, running {}. Start it from \
                             Board, or with `news service start`.", paths.exe.display())}),
        );
    }
    let result = install_elevated(&spec, &sid, &source, &paths, root, a.new_password);
    pause_if(a.elevated, &result);
    result
}

/// `--root` must be an absolute folder holding `pipeline/eval/`, and fit in the elevated command line.
fn check_root(root: Option<&Path>) -> Result<Option<&Path>, NewsError> {
    let Some(r) = root else { return Ok(None) };
    if !r.is_absolute() || !r.join("pipeline/eval").is_dir() || r.to_string_lossy().contains('"') {
        return Err(NewsError::usage(format!(
            "{} is not an absolute path to the News repository (no pipeline/eval/ in it)",
            r.display()
        )));
    }
    Ok(Some(r))
}

/// Write the root into the admin-only install folder, so only an administrator can change it.
fn record_root(root: &Path, p: &InstallPaths) -> Result<(), NewsError> {
    let f = p.dir.join(ROOT_FILE);
    std::fs::write(&f, root.to_string_lossy().as_bytes())
        .map_err(|e| io(&format!("cannot write {}", f.display()), e))?;
    news_win::make_admin_only(&f, false)
        .map_err(|e| io(&format!("cannot restrict {}", f.display()), e))
}

/// The `.env` lines of the settings the service takes only from its install folder (`DATABASE_URL`,
/// and `NEWS_DB_SCHEMA`, the write API's `NEWS_API_ORIGIN` and the telemetry settings
/// ([`news_store::TELEMETRY_VARS`]) when set), from the repository's `.env` text.
pub fn db_settings(dotenv: &str) -> Result<String, NewsError> {
    use news_store::{SCHEMA_VAR, URL_VAR, dotenv_value};
    let mut out = String::new();
    let keys = [URL_VAR, SCHEMA_VAR, news_press::api::ORIGIN_VAR]
        .into_iter()
        .chain(news_store::TELEMETRY_VARS);
    for key in keys {
        let Some(v) = dotenv_value(dotenv, key).filter(|v| !v.is_empty()) else {
            continue;
        };
        let q = if v.contains('"') { '\'' } else { '"' };
        out += &format!("{key}={q}{v}{q}\n");
        if dotenv_value(&out, key).as_deref() != Some(v.as_str()) {
            return Err(NewsError::usage(format!(
                "{key} in .env holds both quote characters; it cannot be recorded"
            )));
        }
    }
    if dotenv_value(&out, URL_VAR).is_none() {
        return Err(
            NewsError::precondition(format!("{URL_VAR} is not set in .env"))
                .with_hint("run `bun run setup` in the repository, then install again"),
        );
    }
    // ADR 0020: agents answer gates on `local`, so `local` must never sit beside a live write API.
    let local = news_telemetry::deployment(&|k| dotenv_value(&out, k)) == "local";
    let origin = dotenv_value(&out, news_press::api::ORIGIN_VAR);
    if local && origin.is_some_and(|o| !news_press::api::is_loopback(&o)) {
        return Err(NewsError::usage(
            "NEWS_DEPLOYMENT is local in .env but NEWS_API_ORIGIN is not on this machine",
        )
        .with_hint(
            "for the live write API set NEWS_DEPLOYMENT=live in .env (or remove it); for the local \
             mock set NEWS_API_ORIGIN to its loopback origin (http://127.0.0.1:8788); then run \
             `news service install` again",
        ));
    }
    Ok(out)
}

/// Copy the database settings from `root`'s `.env` into the install folder, readable only by
/// administrators (the URL holds a password): the service reads only this copy, since `.env` can be
/// changed at the user's unelevated level. Returns the URL with its password hidden, to show.
fn record_db(root: &Path, p: &InstallPaths) -> Result<String, NewsError> {
    let env = root.join(".env");
    let text = std::fs::read_to_string(&env)
        .map_err(|e| io(&format!("cannot read {}", env.display()), e))?;
    let settings = db_settings(&text)?;
    let f = p.dir.join(news_win::DB_FILE);
    news_win::write_admin_private(&f, settings.as_bytes())
        .map_err(|e| io(&format!("cannot write {}", f.display()), e))?;
    let url = news_store::dotenv_value(&settings, news_store::URL_VAR).unwrap_or_default();
    Ok(news_win::redact_urls(&url))
}

/// The absolute paths of the tools the service runs (docker, bun, claude), found on PATH now.
pub fn found_tools() -> Vec<(&'static str, PathBuf)> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    find_tools(
        &std::env::var_os("PATH").unwrap_or_default(),
        home.as_deref(),
    )
}

/// Each tool on `path`; `claude` also in its native install folder under `home` (`.local\bin`), which
/// the elevated install's PATH may not have.
fn find_tools(path: &std::ffi::OsStr, home: Option<&Path>) -> Vec<(&'static str, PathBuf)> {
    let native = |t: &str| {
        let file = if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        };
        home.filter(|h| t == "claude" && h.is_absolute())
            .map(|h| h.join(".local").join("bin").join(file))
            .filter(|p| p.is_file())
    };
    news_win::TOOLS
        .iter()
        .filter_map(|t| Some((*t, news_win::find_on_path(t, path).or_else(|| native(t))?)))
        .collect()
}

/// What `install` and `stage` print for each tool they did not find: the service cannot run it.
fn missing_tools(found: &[(&str, PathBuf)]) -> Vec<String> {
    news_win::TOOLS
        .iter()
        .filter(|t| !found.iter().any(|(n, _)| n == *t))
        .map(|t| match *t {
            "claude" => {
                "Warning: claude was not found on PATH or in %USERPROFILE%\\.local\\bin, so the \
                         service will run no AI jobs (Ghost is off). Install Claude Code, then run \
                         `news service install` again."
                    .to_owned()
            }
            t => format!(
                "Warning: {t} was not found on PATH; the service cannot run it until \
                 `news service install` is run again where it is."
            ),
        })
        .collect()
}

/// Write the tools' paths into the admin-only install folder (security review on #10, finding 1):
/// the service never looks a tool up on PATH, which any process running as Karthik can change.
fn record_tools(p: &InstallPaths) -> Result<Value, NewsError> {
    let found = found_tools();
    for w in missing_tools(&found) {
        println!("{w}");
    }
    let f = p.dir.join(news_win::TOOLS_FILE);
    std::fs::write(&f, news_win::tools_text(&found))
        .map_err(|e| io(&format!("cannot write {}", f.display()), e))?;
    news_win::make_admin_only(&f, false)
        .map_err(|e| io(&format!("cannot restrict {}", f.display()), e))?;
    Ok(found
        .into_iter()
        .map(|(n, p)| (n.to_owned(), json!(p)))
        .collect())
}

/// The elevated install's check of what the command line said: the SID is a user account's, and the
/// account name resolves (`LookupAccountNameW`) to that same SID.
pub fn check_account(account: &str, sid: &str) -> Result<(), NewsError> {
    if !news_win::is_user_sid(sid) {
        return Err(NewsError::usage(format!(
            "{sid:?} is not a local, Microsoft or domain account SID (S-1-5-21-...)"
        )));
    }
    if !news_win::is_clean_account(account) {
        return Err(NewsError::usage(
            "the account name is empty, too long, or has a quote or a control character",
        ));
    }
    let resolved = news_win::account_sid(account)
        .map_err(|e| io(&format!("cannot look up the account {account}"), e))?;
    if resolved != sid {
        return Err(NewsError::precondition(format!(
            "the account {account} is {resolved}, not the user who ran install ({sid})"
        ))
        .with_hint("pass --account with your own account, or leave it out"));
    }
    Ok(())
}

/// Copy `source` to the installed path, in a folder whose access list is set to administrators-only
/// first. A build staged before this install is dropped: only `news service stage` puts one there.
fn install_binary(source: &Path, p: &InstallPaths) -> Result<(), NewsError> {
    std::fs::create_dir_all(&p.dir)
        .map_err(|e| io(&format!("cannot create {}", p.dir.display()), e))?;
    news_win::make_admin_only(&p.dir, true)
        .map_err(|e| io(&format!("cannot restrict {}", p.dir.display()), e))?;
    for f in [&p.staged, &p.staged_hash] {
        match std::fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(io(&format!("cannot remove {}", f.display()), e));
            }
            _ => {}
        }
    }
    if !news_win::same_image(&source.to_string_lossy(), &p.exe.to_string_lossy()) {
        if p.exe.exists() {
            // A running service's image cannot be overwritten, but it can be renamed aside.
            let old = p.dir.join("news.exe.old");
            match std::fs::remove_file(&old) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(NewsError::precondition(old_build_in_use(&old, &e)));
                }
                _ => {}
            }
            std::fs::rename(&p.exe, &old)
                .map_err(|e| io(&format!("cannot move the old {} aside", p.exe.display()), e))?;
        }
        std::fs::copy(source, &p.exe)
            .map_err(|e| io(&format!("cannot copy news.exe to {}", p.exe.display()), e))?;
    }
    news_win::make_admin_only(&p.exe, false)
        .map_err(|e| io(&format!("cannot restrict {}", p.exe.display()), e))
}

fn install_elevated(
    spec: &ServiceSpec,
    sid: &str,
    source: &Path,
    paths: &InstallPaths,
    root: Option<&Path>,
    new_password: bool,
) -> Result<Value, NewsError> {
    check_account(&spec.account, sid)?;
    let installed_as = news_win::scm::logon_account(&spec.name)
        .map_err(|e| io("cannot read the installed service", e))?;
    // NUL-terminated UTF-16 in one buffer, zeroed when it is dropped (on every path out of here).
    let password = if needs_password(new_password, installed_as.as_deref(), &spec.account) {
        let p = news_win::read_password(&format!(
            "Windows password for {} (typed here; News never stores it): ",
            spec.account
        ))
        .map_err(|e| io("cannot read the password", e))?;
        if p.first().is_none_or(|&c| c == 0) {
            return Err(NewsError::usage(
                "the password is empty; a service cannot log on without one (turn off \"only allow \
                 Windows Hello sign-in\" in Settings, Accounts, Sign-in options, for the install)",
            ));
        }
        Some(p)
    } else {
        println!(
            "{} already logs on as {}: keeping its stored password (--new-password changes it).",
            spec.name, spec.account
        );
        None
    };
    install_binary(source, paths)?;
    let database = match root {
        Some(r) => {
            record_root(r, paths)?;
            Some(record_db(r, paths)?)
        }
        None => None,
    };
    let tools = record_tools(paths)?;
    news_win::grant_service_logon(sid).map_err(|e| io("cannot grant 'Log on as a service'", e))?;
    news_win::scm::install(spec, password.as_ref().map(|p| p.as_slice()))
        .map_err(|e| io("cannot register the service", e))?;
    drop(password);
    news_win::allow_user_to_control(&spec.name, sid)
        .map_err(|e| io("cannot set the service's access list", e))?;
    Ok(
        json!({"installed": true, "service": spec.name, "account": spec.account, "binary": spec.exe,
        "tools": tools, "database": database,
        "text": format!("{} is installed under {}, running {}, with the database in .env now ({}). \
                         Start it from Board, or with `news service start` (restart it if it was \
                         running). Run install again after changing the database in .env.",
                        spec.name, spec.account, spec.exe.display(),
                        database.as_deref().unwrap_or("none: no repository root was given"))}),
    )
}

/// `news service stage <path>`: copy a new build into the install folder as `news.exe.new` and
/// record its SHA-256 beside it, elevated, for `service.update` to verify before the swap.
pub fn stage(path: &Path, elevated: bool) -> Result<Value, NewsError> {
    if !cfg!(windows) {
        return Err(NewsError::precondition(
            "the Bureau service is a Windows service",
        ));
    }
    // Absolute, because the elevated copy starts in another folder.
    let source = std::fs::canonicalize(path)
        .map_err(|e| NewsError::usage(format!("cannot read {}: {e}", path.display())))?;
    if !source.is_file() {
        return Err(NewsError::usage(format!(
            "{} is not a file",
            source.display()
        )));
    }
    if !news_win::is_elevated() {
        let shown = source.to_string_lossy();
        if shown.contains('"') {
            return Err(NewsError::usage("the path has a quote"));
        }
        println!("Windows will ask for permission to continue as administrator.");
        let code = news_win::relaunch_elevated(
            &this_exe()?,
            &format!("service stage --elevated \"{shown}\""),
        )
        .map_err(|e| io("could not start the elevated stage", e))?;
        if code != 0 {
            return Err(NewsError::precondition(format!(
                "the elevated stage ended with code {code}; its window showed why"
            )));
        }
        let p = install_paths();
        let hash = std::fs::read_to_string(&p.staged_hash)
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        return Ok(staged_reply(&p, &hash));
    }
    let result = stage_elevated(&source);
    pause_if(elevated, &result);
    result
}

fn staged_reply(p: &InstallPaths, hash: &str) -> Value {
    json!({"staged": p.staged, "sha256": hash,
        "text": format!("Staged {} (SHA-256 {hash}). Update the service from Board.", p.staged.display())})
}

fn stage_elevated(source: &Path) -> Result<Value, NewsError> {
    let p = news_win::install_paths().map_err(|e| io("cannot find the install folder", e))?;
    if !p.exe.is_file() {
        return Err(
            NewsError::precondition(format!("{} is not installed", p.exe.display()))
                .with_hint("run `news service install` first"),
        );
    }
    // Check the folder is still administrators-only by setting it again.
    news_win::make_admin_only(&p.dir, true)
        .map_err(|e| io(&format!("cannot restrict {}", p.dir.display()), e))?;
    match std::fs::remove_file(&p.staged_hash) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(io("cannot remove the old hash", e));
        }
        _ => {}
    }
    std::fs::copy(source, &p.staged)
        .map_err(|e| io(&format!("cannot copy to {}", p.staged.display()), e))?;
    news_win::make_admin_only(&p.staged, false)
        .map_err(|e| io(&format!("cannot restrict {}", p.staged.display()), e))?;
    // Hash the copy in the admin-only folder, not the source, which the user can still change.
    let hash = update::record_staged_hash(&p.staged)
        .map_err(|e| io("cannot record the staged build's hash", e))?;
    news_win::make_admin_only(&p.staged_hash, false)
        .map_err(|e| io(&format!("cannot restrict {}", p.staged_hash.display()), e))?;
    // The staged build may run tools the installed one did not (claude, since #99): record them again.
    record_tools(&p)?;
    Ok(staged_reply(&p, &hash))
}

pub fn uninstall(elevated: bool) -> Result<Value, NewsError> {
    if !cfg!(windows) {
        return Err(NewsError::precondition(
            "the Bureau service is a Windows service",
        ));
    }
    if !news_win::is_elevated() {
        let code = news_win::relaunch_elevated(&this_exe()?, "service uninstall --elevated")
            .map_err(|e| io("could not start the elevated uninstall", e))?;
        if code != 0 {
            return Err(NewsError::precondition(format!(
                "the elevated uninstall ended with code {code}"
            )));
        }
        return Ok(json!({"uninstalled": true, "text": format!("{SERVICE_NAME} is removed.")}));
    }
    let r = news_win::scm::uninstall(SERVICE_NAME)
        .map_err(|e| io("cannot remove the service", e))
        .map(|()| {
            // Best effort: a binary still running (this one, say) stays until it exits.
            let dir = install_paths().dir;
            let text = match std::fs::remove_dir_all(&dir) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => format!(
                    "{SERVICE_NAME} is removed. {} could not be deleted ({e}); delete it once \
                     nothing runs from it.",
                    dir.display()
                ),
                _ => format!("{SERVICE_NAME} is removed."),
            };
            json!({"uninstalled": true, "text": text})
        });
    pause_if(elevated, &r);
    r
}

pub fn start() -> Result<Value, NewsError> {
    news_win::scm::start(SERVICE_NAME).map_err(|e| io("cannot start the service", e))?;
    Ok(json!({"text": format!("{SERVICE_NAME} is starting.")}))
}

pub fn stop() -> Result<Value, NewsError> {
    news_win::scm::stop(SERVICE_NAME).map_err(|e| io("cannot stop the service", e))?;
    Ok(json!({"text": format!("{SERVICE_NAME} is stopping.")}))
}

/// The SCM's view, with a readable reason when the last stop was an error.
pub fn status() -> Result<Value, NewsError> {
    let st = news_win::scm::status(SERVICE_NAME).map_err(|e| io("cannot query the service", e))?;
    Ok(match st {
        None => {
            json!({"installed": false, "text": format!("{SERVICE_NAME} is not installed. Run `news service install`.")})
        }
        Some(s) => {
            let root = recorded_root();
            let reason = s
                .exit_code
                .map(|c| news_win::explain_service_exit(c, root.as_deref()));
            let note = root.as_deref().and_then(news_win::read_note);
            let mut text = match &reason {
                Some(r) if !s.running => format!("{SERVICE_NAME} is {}. Last error: {r}", s.state),
                _ => format!("{SERVICE_NAME} is {}.", s.state),
            };
            if let Some(n) = note.as_deref().filter(|_| s.running) {
                text += &format!(" Note: {n}");
            }
            json!({"installed": true, "state": s.state, "running": s.running, "pid": s.pid,
            "last_error": reason, "note": note, "text": text})
        }
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn old_build_in_use_says_what_to_close() {
        let e = std::io::Error::from_raw_os_error(5);
        let m = old_build_in_use(Path::new("news.exe.old"), &e);
        assert!(
            m.contains("news.exe.old") && m.contains("still running"),
            "{m}"
        );
        assert!(
            m.contains("Board window") && m.contains("run install again"),
            "{m}"
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn claude_is_found_in_its_native_folder_and_a_missing_tool_is_a_warning() {
        let home = std::env::temp_dir().join(format!("news-tools-{}", std::process::id()));
        let bin = home.join(".local").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let none = std::ffi::OsString::new();
        // Not on PATH, not installed natively: nothing found, and each tool is named in a warning.
        assert!(find_tools(&none, Some(&home)).is_empty());
        let warnings = missing_tools(&[]);
        assert_eq!(warnings.len(), news_win::TOOLS.len());
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("claude") && w.contains("Ghost is off")),
            "{warnings:?}"
        );
        // The native install (`%USERPROFILE%\.local\bin`) is found without PATH, and only for claude.
        let exe = |n: &str| {
            if cfg!(windows) {
                format!("{n}.exe")
            } else {
                n.to_owned()
            }
        };
        std::fs::write(bin.join(exe("claude")), "").unwrap();
        std::fs::write(bin.join(exe("bun")), "").unwrap();
        let found = find_tools(&none, Some(&home));
        assert_eq!(found, [("claude", bin.join(exe("claude")))]);
        assert!(!missing_tools(&found).iter().any(|w| w.contains("claude")));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_account_is_local_unless_the_domain_differs_from_the_computer() {
        assert_eq!(account_for("Admin", "LAPTOP", "laptop"), r".\Admin");
        assert_eq!(account_for("Admin", "", "LAPTOP"), r".\Admin");
        assert_eq!(account_for("kp", "CORP", "LAPTOP"), r"CORP\kp");
    }

    #[test]
    fn a_reinstall_under_the_same_account_keeps_the_stored_password() {
        assert!(needs_password(false, None, r".\Admin"), "first install");
        assert!(!needs_password(false, Some(r".\Admin"), r".\Admin"));
        assert!(
            !needs_password(false, Some(r".\admin"), r".\Admin"),
            "names are case-insensitive"
        );
        assert!(
            needs_password(false, Some("LocalSystem"), r".\Admin"),
            "another account"
        );
        assert!(
            needs_password(false, Some(r"LAPTOP\Admin"), r".\Admin"),
            "the same account written another way still asks"
        );
        assert!(
            needs_password(true, Some(r".\Admin"), r".\Admin"),
            "--new-password"
        );
    }

    #[test]
    fn the_dry_run_names_the_plan_and_never_a_password() {
        let s = spec(Path::new(r"C:\news\news.exe"), r".\Admin");
        let v = plan(
            &s,
            Path::new(r"C:\src\news\cli\target\release\news.exe"),
            None,
        );
        assert_eq!(s.args, ["service", "run"]);
        assert!(v["steps"].to_string().contains("repository root"));
        assert_eq!(v["account"], r".\Admin");
        assert_eq!(v["dry_run"], true);
        let text = v.to_string().to_lowercase();
        assert!(text.contains("log on as a service"));
        assert!(!text.contains("\"password\""));
        // No log-on entry or Start shortcut is created (ADR 0019 §12).
        assert!(!text.contains("log-on entry") && !text.contains("start menu"));
    }

    #[test]
    fn the_database_settings_are_copied_from_dotenv_and_nothing_else() {
        let env = "# local\nAPI_KEY=secret\nDATABASE_URL=postgres://news:pw@localhost:5433/news\n\
                   NEWS_DB_SCHEMA='news_dev'\n";
        let got = db_settings(env).unwrap();
        assert_eq!(
            got,
            "DATABASE_URL=\"postgres://news:pw@localhost:5433/news\"\nNEWS_DB_SCHEMA=\"news_dev\"\n"
        );
        // The write API's origin is recorded too: the service ignores it in its environment.
        let with_origin = db_settings(&format!("{env}NEWS_API_ORIGIN=https://api.example.com\n"));
        assert!(
            with_origin
                .unwrap()
                .ends_with("NEWS_API_ORIGIN=\"https://api.example.com\"\n")
        );
        // So are where events and spans go and the deployment tag (`local` for the mock deployment), nothing else.
        let with_telemetry = db_settings(&format!(
            "{env}NEWS_CH_HTTP=http://127.0.0.1:8123\nNEWS_OTEL_HTTP=http://127.0.0.1:4318\nNEWS_DEPLOYMENT=local\nNEWS_PG_PASSWORD=x\n"
        ))
        .unwrap();
        assert!(with_telemetry.contains("NEWS_CH_HTTP=\"http://127.0.0.1:8123\"\n"));
        assert!(with_telemetry.contains("NEWS_OTEL_HTTP=\"http://127.0.0.1:4318\"\n"));
        assert!(with_telemetry.contains("NEWS_DEPLOYMENT=\"local\"\n"));
        assert!(!with_telemetry.contains("NEWS_PG_PASSWORD"));
        // `local` goes only with a loopback write API (ADR 0020): never `local` on the live origin.
        let local = |origin: &str| {
            db_settings(&format!(
                "{env}NEWS_DEPLOYMENT=local\nNEWS_API_ORIGIN={origin}\n"
            ))
        };
        assert!(local("http://127.0.0.1:8788").is_ok());
        assert!(local("http://[::1]:8788").is_ok());
        let err = local("https://api.example.com").unwrap_err();
        assert!(err.message.contains("NEWS_DEPLOYMENT"), "{}", err.message);
        assert!(err.hint.unwrap_or_default().contains("NEWS_API_ORIGIN"));
        assert!(
            db_settings(&format!(
                "{env}NEWS_DEPLOYMENT=live\nNEWS_API_ORIGIN=https://api.example.com\n"
            ))
            .is_ok()
        );
        assert!(db_settings("NEWS_DB_SCHEMA=x\n").is_err(), "no URL");
        assert!(db_settings("DATABASE_URL=\n").is_err(), "an empty URL");
        let quoted = db_settings("DATABASE_URL='postgres://n:p\"w@h/d'\n").unwrap();
        assert_eq!(quoted, "DATABASE_URL='postgres://n:p\"w@h/d'\n");
        assert_eq!(
            news_store::dotenv_value(&quoted, "DATABASE_URL").unwrap(),
            "postgres://n:p\"w@h/d"
        );
    }

    #[test]
    fn a_dry_run_changes_nothing_and_needs_no_elevation() {
        let v = install(&InstallArgs {
            dry_run: true,
            account: Some(r".\Test".into()),
            ..InstallArgs::default()
        })
        .unwrap();
        assert!(v["text"].as_str().unwrap().contains("Nothing was changed"));
        // The service is registered at the admin-only install path, not where `install` ran from.
        let installed = install_paths().exe;
        assert!(installed.ends_with(Path::new("News").join("news.exe")));
        assert_eq!(v["binary"], json!(installed));
        assert_eq!(v["copy_from"], json!(std::env::current_exe().unwrap()));
        assert_ne!(v["binary"], v["copy_from"]);
    }

    #[test]
    fn an_account_that_could_break_the_command_line_is_refused_before_anything_runs() {
        for bad in ["Admin\" --sid \"S-1-5-18", "a\nb", ""] {
            let e = install(&InstallArgs {
                dry_run: true,
                account: Some(bad.into()),
                ..InstallArgs::default()
            })
            .unwrap_err();
            assert_eq!(e.code, news_core::ErrorCode::Usage, "{bad:?}");
        }
    }

    #[test]
    fn the_elevated_install_takes_only_a_user_sid_that_the_account_resolves_to() {
        for bad in ["S-1-5-18", "S-1-5-21-1-2-3-4)(A;;GA;;;WD)", "S-1-1-0"] {
            assert_eq!(
                check_account(r".\Admin", bad).unwrap_err().code,
                news_core::ErrorCode::Usage,
                "{bad}"
            );
        }
        assert!(check_account("a\"b", "S-1-5-21-1-2-3-1001").is_err());
        #[cfg(windows)]
        {
            let me = news_win::current_user_sid().unwrap();
            let user = std::env::var("USERNAME").unwrap();
            check_account(&format!(r".\{user}"), &me).unwrap();
            // Our own name with someone else's SID: refused.
            let e = check_account(&user, "S-1-5-21-1-2-3-1001").unwrap_err();
            assert_eq!(e.code, news_core::ErrorCode::Precondition, "{}", e.message);
        }
    }

    #[test]
    fn stage_needs_a_file() {
        if cfg!(windows) {
            let e = stage(Path::new("no-such-build-7f3a9c.exe"), false).unwrap_err();
            assert_eq!(e.code, news_core::ErrorCode::Usage);
        } else {
            assert!(stage(Path::new("x"), false).is_err());
        }
    }
}
