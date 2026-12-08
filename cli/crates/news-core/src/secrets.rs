//! The write-API key guard (Bureau Design §9.3): only `news publish` and `news home publish` (Press)
//! read `NEWS_WRITE_API_KEY`, plus two exceptions, Errata's `pull` step inside a live run (the api's
//! report listing) and the Hotline's Board-only `home.rollback` (through `news_press::api::write_key`);
//! the service's background pools never do.
//!
//! [`write_api_key`] is the only place in the workspace that names the variable. Every call is counted
//! ([`write_api_key_reads`]), so the sentinel test that runs the background pools can assert the count
//! stayed at zero. A process that runs no publishing step can call [`forbid_write_api_key`], after which
//! every read fails with `gated`.

use crate::error::NewsError;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const WRITE_API_KEY_VAR: &str = "NEWS_WRITE_API_KEY";

/// A credential the Bureau service reads (ADR 0019 §9). Karthik types it into Board, which sends it
/// once in `credential.set`; the service keeps it in its admin-only vault
/// (`%ProgramFiles%\News\vault\<name>.bin`, DPAPI on top), which no unelevated process, Board
/// included, can read. Never stored in PostgreSQL, never logged, never in a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Secret {
    /// The vault file is `<name>.bin`; the Hotline contracts' `name` enum lists exactly these.
    pub name: &'static str,
    pub label: &'static str,
    /// Who reads it (Technical Design, "Configuration and security").
    pub used_by: &'static str,
    /// The variable a source connector names for it (`with_secret`), resolved by [`source_key`];
    /// `None` for secrets no connector may ask for.
    pub source_env: Option<&'static str>,
}

/// The credentials the service reads, all in the vault. Only these names ever become a vault path.
pub const SECRETS: &[Secret] = &[
    Secret {
        name: "write-api-key",
        label: "Write API key",
        used_by: "Press, inside an authorised publish step; Errata's pull step, inside a live run, for the report listing; and the home rollback Board asks for",
        source_env: None,
    },
    Secret {
        name: "fred-api-key",
        label: "FRED API key (free)",
        used_by: "Wire's FRED source",
        source_env: Some("FRED_API_KEY"),
    },
    Secret {
        name: "bls-api-key",
        label: "BLS registration key (free)",
        used_by: "Wire's BLS source",
        source_env: Some("BLS_API_KEY"),
    },
    Secret {
        name: "bea-api-key",
        label: "BEA API key (free)",
        used_by: "Wire's BEA source",
        source_env: Some("BEA_API_KEY"),
    },
    Secret {
        name: "openalex-api-key",
        label: "OpenAlex API key (free)",
        used_by: "Wire's OpenAlex source (shipped disabled)",
        source_env: Some("OPENALEX_API_KEY"),
    },
];

/// Credentials today's Board stored in Credential Manager that nothing reads (ADR 0019 §9.1). The
/// service's one-time migration deletes their `news/<name>` entries; Karthik revokes them at the
/// provider.
pub const RETIRED: &[&str] = &[
    "cloudflare-analytics-token",
    "aws-access-key-id",
    "aws-secret-access-key",
    "github-token",
];

/// The registry entry named `name`, or `None`: the only way a name from outside becomes a [`Secret`].
pub fn secret(name: &str) -> Option<&'static Secret> {
    SECRETS.iter().find(|s| s.name == name)
}

/// The Credential Manager target the old Board wrote, `news/<name>`: read only by the migration.
pub fn target(name: &str) -> String {
    format!("news/{name}")
}

/// Reads a credential by its registry name from the vault. The service installs its reader at start;
/// then only the vault is read, never the environment (Karthik's unelevated processes can set that).
/// Without one (the terminal CLI, tests) only the environment is read.
pub type CredentialReader = fn(&str) -> Option<String>;

static READER: std::sync::OnceLock<CredentialReader> = std::sync::OnceLock::new();

pub fn set_credential_reader(f: CredentialReader) {
    let _ = READER.set(f);
}

/// A source's free API key, by the variable its connector names (`FRED_API_KEY`): from the vault in
/// the service, from the environment elsewhere. Only registry entries with a `source_env` resolve, so
/// a connector can never ask for the write-API key or any other variable. Never logged; never put in
/// a child's environment.
pub fn source_key(var: &str) -> Option<String> {
    source_key_with(var, READER.get().copied(), |v| std::env::var(v).ok())
}

/// The only host a source key may be sent to (ADR 0019 §9.5): its connector's fixed API host, over
/// https on the default port. Compiled in, never read from the environment, Standing or PostgreSQL.
pub fn source_key_host(var: &str) -> Option<&'static str> {
    match var {
        "FRED_API_KEY" => Some("api.stlouisfed.org"),
        "BLS_API_KEY" => Some("api.bls.gov"),
        "BEA_API_KEY" => Some("apps.bea.gov"),
        "OPENALEX_API_KEY" => Some("api.openalex.org"),
        _ => None,
    }
}

fn source_key_with(
    var: &str,
    vault: Option<impl Fn(&str) -> Option<String>>,
    env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let s = SECRETS.iter().find(|s| s.source_env == Some(var))?;
    match vault {
        Some(read) => read(s.name),
        None => env(var),
    }
    .filter(|v| !v.trim().is_empty())
}

/// When this process last sent a credential to its provider, and how that went (ADR 0019 §9.2's
/// `last_used_at`, `last_ok_at`, `last_error_code`). Never a value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastUse {
    pub used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub ok_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The latest use's failure (`http_401`, `http_403`); cleared by a use that succeeds.
    pub error_code: Option<String>,
}

// shortcut: kept in the process's memory, so the service forgets it on restart; move it to
// PostgreSQL `credential_status` (ADR 0019 §9.2) when Board needs it across restarts.
static USES: std::sync::Mutex<Vec<(&'static str, LastUse)>> = std::sync::Mutex::new(Vec::new());

/// Record that the credential named `name` (a registry name, or a source's variable such as
/// `FRED_API_KEY`) was just sent. `outcome`: `Some(Ok)` the provider accepted it, `Some(Err(code))`
/// it refused it, `None` not known (a network failure, or a status that says nothing about the key).
pub fn note_use(name: &str, outcome: Option<Result<(), String>>) {
    let Some(s) = SECRETS
        .iter()
        .find(|s| s.name == name || s.source_env == Some(name))
    else {
        return;
    };
    let now = chrono::Utc::now();
    let mut uses = USES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let i = match uses.iter().position(|(n, _)| *n == s.name) {
        Some(i) => i,
        None => {
            uses.push((s.name, LastUse::default()));
            uses.len() - 1
        }
    };
    let u = &mut uses[i].1;
    u.used_at = Some(now);
    match outcome {
        Some(Ok(())) => (u.ok_at, u.error_code) = (Some(now), None),
        Some(Err(code)) => u.error_code = Some(code),
        None => {}
    }
}

/// What [`note_use`] recorded for the registry name `name` in this process.
pub fn last_use(name: &str) -> LastUse {
    USES.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, u)| u.clone())
        .unwrap_or_default()
}

/// The outcome an HTTP status says about the key sent with the request: accepted on a success or
/// 304, refused on 401 or 403, otherwise not known.
pub fn key_outcome(status: u16) -> Option<Result<(), String>> {
    match status {
        200..=299 | 304 => Some(Ok(())),
        401 | 403 => Some(Err(format!("http_{status}"))),
        _ => None,
    }
}

static FORBIDDEN: AtomicBool = AtomicBool::new(false);
static READS: AtomicUsize = AtomicUsize::new(0);

/// From now on, this process may not read the write-API key. Cannot be undone.
pub fn forbid_write_api_key() {
    FORBIDDEN.store(true, Ordering::SeqCst);
}

pub fn write_api_key_forbidden() -> bool {
    FORBIDDEN.load(Ordering::SeqCst)
}

/// How many times this process asked for the key (allowed or not).
pub fn write_api_key_reads() -> usize {
    READS.load(Ordering::SeqCst)
}

/// The write-API key. Only Press's G-tier commands, Errata's `pull` step and the Hotline's
/// `home.rollback` (both through Press's `write_key`) may call this.
pub fn write_api_key() -> Result<String, NewsError> {
    // The vault in the service; the variable for tests and local scripts.
    read_with(|name| match READER.get() {
        Some(read) => read("write-api-key"),
        None => std::env::var(name).ok(),
    })
}

fn read_with(lookup: impl Fn(&str) -> Option<String>) -> Result<String, NewsError> {
    READS.fetch_add(1, Ordering::SeqCst);
    if write_api_key_forbidden() {
        return Err(NewsError::gated(
            "this process may not read the write-API key (it runs no publishing step)",
        ));
    }
    lookup(WRITE_API_KEY_VAR)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| NewsError::precondition(format!("{WRITE_API_KEY_VAR} is not set")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_has_unique_names_and_only_registry_names_resolve() {
        let mut names: Vec<_> = SECRETS.iter().map(|s| s.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), SECRETS.len());
        assert_eq!(target("write-api-key"), "news/write-api-key");
        for n in RETIRED {
            assert!(secret(n).is_none(), "{n} is retired");
        }
        for bad in [
            "",
            "../write-api-key",
            "write-api-key.bin",
            "WRITE-API-KEY",
            "x",
        ] {
            assert!(secret(bad).is_none(), "{bad:?}");
        }
        // Every name is safe as a file name stem: lower-case letters, digits and dashes.
        for s in SECRETS {
            assert!(
                s.name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            );
            assert_eq!(secret(s.name), Some(s));
        }
    }

    #[test]
    fn source_keys_come_from_the_vault_when_installed_else_the_environment_and_nothing_else_resolves()
     {
        let vault = |n: &str| (n == "fred-api-key").then(|| "from-vault".to_owned());
        let env = |v: &str| Some(format!("env-{v}"));
        assert_eq!(
            source_key_with("FRED_API_KEY", Some(vault), env).as_deref(),
            Some("from-vault")
        );
        // With the vault installed the environment is never read.
        assert_eq!(source_key_with("BLS_API_KEY", Some(vault), env), None);
        let none: Option<fn(&str) -> Option<String>> = None;
        assert_eq!(
            source_key_with("BLS_API_KEY", none, env).as_deref(),
            Some("env-BLS_API_KEY")
        );
        // Blank is absent.
        let blank = |_: &str| Some(" ".to_owned());
        assert_eq!(source_key_with("BEA_API_KEY", Some(blank), env), None);
        assert_eq!(source_key_with("BEA_API_KEY", none, blank), None);
        // Only the source keys: never the write-API key or any other variable, wherever it is set.
        let any = |_: &str| Some("SENTINEL".to_owned());
        for var in [
            WRITE_API_KEY_VAR,
            "DATABASE_URL",
            "NEWS_CONTACT_EMAIL",
            "PATH",
        ] {
            assert_eq!(source_key_with(var, Some(any), any), None, "{var}");
            assert_eq!(source_key_with(var, none, any), None, "{var}");
        }
    }

    #[test]
    fn every_source_key_has_exactly_one_compiled_host() {
        for s in SECRETS {
            assert_eq!(
                source_key_host(s.source_env.unwrap_or(s.name)).is_some(),
                s.source_env.is_some(),
                "{}",
                s.name
            );
        }
        assert_eq!(source_key_host(WRITE_API_KEY_VAR), None);
    }

    #[test]
    fn a_use_records_when_and_how_it_went_by_name_or_variable() {
        assert_eq!(last_use("bea-api-key"), LastUse::default());
        note_use("BEA_API_KEY", None);
        let u = last_use("bea-api-key");
        assert!(u.used_at.is_some() && u.ok_at.is_none() && u.error_code.is_none());
        note_use("bea-api-key", key_outcome(401));
        assert_eq!(
            last_use("bea-api-key").error_code.as_deref(),
            Some("http_401")
        );
        note_use("BEA_API_KEY", key_outcome(200));
        let u = last_use("bea-api-key");
        assert!(u.ok_at.is_some() && u.error_code.is_none());
        // A status that says nothing about the key leaves the outcome alone.
        assert_eq!(key_outcome(500), None);
        assert_eq!(key_outcome(304), Some(Ok(())));
        // Names outside the registry are ignored.
        note_use("PATH", key_outcome(200));
        assert_eq!(last_use("PATH"), LastUse::default());
    }

    // One test owns the process-wide flag, so the order of its steps is fixed.
    #[test]
    fn reads_count_and_the_guard_blocks_after_forbid() {
        let sentinel = "sentinel-write-key";
        let before = write_api_key_reads();
        assert_eq!(read_with(|_| Some(sentinel.into())).unwrap(), sentinel);
        assert_eq!(
            read_with(|_| None).unwrap_err().code,
            crate::ErrorCode::Precondition
        );
        assert_eq!(write_api_key_reads(), before + 2);

        forbid_write_api_key();
        let err = read_with(|_| Some(sentinel.into())).unwrap_err();
        assert_eq!(err.code, crate::ErrorCode::Gated);
        assert!(!err.message.contains(sentinel));
        assert_eq!(write_api_key_reads(), before + 3);
    }
}
