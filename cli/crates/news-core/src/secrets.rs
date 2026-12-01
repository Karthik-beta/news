//! The write-API key guard (Bureau Design §9.3): only `news publish` and `news home publish` (Press)
//! read `NEWS_WRITE_API_KEY`, plus the one exception there, Errata's `pull` step inside a live run (the
//! api's report listing); the service's background pools never do.
//!
//! [`write_api_key`] is the only place in the workspace that names the variable. Every call is counted
//! ([`write_api_key_reads`]), so the sentinel test that runs the background pools can assert the count
//! stayed at zero. A process that runs no publishing step can call [`forbid_write_api_key`], after which
//! every read fails with `gated`.

use crate::error::NewsError;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const WRITE_API_KEY_VAR: &str = "NEWS_WRITE_API_KEY";

/// A secret Karthik enters in Board and the service reads from Windows Credential Manager when a step
/// needs it (ADR 0007 decision 11). Nothing secret crosses the Hotline or is stored in PostgreSQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Secret {
    /// The Credential Manager target is `news/<name>`.
    pub name: &'static str,
    pub label: &'static str,
    /// Who reads it (Technical Design, "Configuration and security").
    pub used_by: &'static str,
    /// The variable a source connector names for it (`with_secret`), resolved by [`source_key`];
    /// `None` for secrets no connector may ask for.
    pub source_env: Option<&'static str>,
}

/// The secrets Board offers.
pub const SECRETS: &[Secret] = &[
    Secret {
        name: "write-api-key",
        label: "Write API key",
        used_by: "Press, inside an authorised publish step; and Errata's pull step, inside a live run, for the report listing",
        source_env: None,
    },
    Secret {
        name: "cloudflare-analytics-token",
        label: "Cloudflare analytics token (read-only)",
        used_by: "Ticker's analytics pull",
        source_env: None,
    },
    Secret {
        name: "aws-access-key-id",
        label: "AWS access key id (read-only)",
        used_by: "Board's cloud views",
        source_env: None,
    },
    Secret {
        name: "aws-secret-access-key",
        label: "AWS secret access key (read-only)",
        used_by: "Board's cloud views",
        source_env: None,
    },
    Secret {
        name: "github-token",
        label: "GitHub fine-grained token",
        used_by: "Board's development views",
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

/// The Credential Manager target for a secret name.
pub fn target(name: &str) -> String {
    format!("news/{name}")
}

/// Reads a Credential Manager entry by target; the `news` binary installs `news_win::cred_read` at
/// start. Without one (tests, other platforms) only the environment is used.
pub type CredentialReader = fn(&str) -> Option<String>;

static READER: std::sync::OnceLock<CredentialReader> = std::sync::OnceLock::new();

pub fn set_credential_reader(f: CredentialReader) {
    let _ = READER.set(f);
}

/// A source's free API key, by the variable its connector names (`FRED_API_KEY`): Credential Manager
/// `news/<name>` first (where Board puts it, and the only copy the service sees: under the SCM its
/// environment has no such variables), then the environment (development and tests). Only registry
/// entries with a `source_env` resolve, so a connector can never ask for the write-API key or any
/// other variable. Never logged; never put in a child's environment.
pub fn source_key(var: &str) -> Option<String> {
    source_key_with(
        var,
        |t| READER.get().and_then(|read| read(t)),
        |v| std::env::var(v).ok(),
    )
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
    vault: impl Fn(&str) -> Option<String>,
    env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let s = SECRETS.iter().find(|s| s.source_env == Some(var))?;
    let set = |v: Option<String>| v.filter(|v| !v.trim().is_empty());
    set(vault(&target(s.name))).or_else(|| set(env(var)))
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

/// The write-API key. Only Press's G-tier commands and Errata's `pull` step (through Press's client)
/// may call this.
pub fn write_api_key() -> Result<String, NewsError> {
    // Credential Manager first (where Board puts it); the variable stays for tests and local scripts.
    read_with(|name| {
        READER
            .get()
            .and_then(|read| read(&target("write-api-key")))
            .or_else(|| std::env::var(name).ok())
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
    fn the_registry_has_unique_names_and_targets() {
        let mut names: Vec<_> = SECRETS.iter().map(|s| s.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), SECRETS.len());
        assert_eq!(target("write-api-key"), "news/write-api-key");
    }

    #[test]
    fn source_keys_come_from_the_vault_first_then_the_environment_and_nothing_else_resolves() {
        let vault = |t: &str| (t == "news/fred-api-key").then(|| "from-vault".to_owned());
        let env = |v: &str| Some(format!("env-{v}"));
        assert_eq!(
            source_key_with("FRED_API_KEY", vault, env).as_deref(),
            Some("from-vault")
        );
        assert_eq!(
            source_key_with("BLS_API_KEY", vault, env).as_deref(),
            Some("env-BLS_API_KEY")
        );
        // A blank vault entry falls through to the environment; blank in both is absent.
        let blank = |_: &str| Some(" ".to_owned());
        assert_eq!(
            source_key_with("BEA_API_KEY", blank, env).as_deref(),
            Some("env-BEA_API_KEY")
        );
        assert_eq!(source_key_with("BEA_API_KEY", blank, blank), None);
        // Only the source keys: never the write-API key or any other variable, wherever it is set.
        let any = |_: &str| Some("SENTINEL".to_owned());
        for var in [
            WRITE_API_KEY_VAR,
            "DATABASE_URL",
            "NEWS_CONTACT_EMAIL",
            "PATH",
        ] {
            assert_eq!(source_key_with(var, any, any), None, "{var}");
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
