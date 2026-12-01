//! The service's credential vault (ADR 0019 §9.2): `%ProgramFiles%\News\vault\<name>.bin`, one file
//! per credential, folder and files SYSTEM and Administrators only, each file DPAPI-protected (user
//! scope, entropy `news-vault/<name>`). Only the elevated service reads or writes it; Karthik's
//! unelevated processes (Board, terminals, Ghost's Low children) cannot even list it.
//!
//! Every function takes a `&'static Secret` from `news_core::secrets::SECRETS`, so a path is always
//! the vault folder plus a registry name plus `.bin`: nothing from the Hotline becomes a path.

use chrono::{DateTime, Utc};
use news_core::secrets::{RETIRED, SECRETS, Secret, target};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use zeroize::Zeroizing;

#[derive(Debug)]
pub struct Vault {
    dir: PathBuf,
}

impl Vault {
    /// The vault at `dir`, created if missing and (re)made SYSTEM and Administrators only. A link
    /// under that name is refused. Needs an elevated process.
    pub fn open(dir: &Path) -> io::Result<Self> {
        news_win::make_private_dir(dir)?;
        Ok(Self {
            dir: dir.to_owned(),
        })
    }

    /// `%ProgramFiles%\News\vault`, from the known-folder API (never the environment).
    pub fn installed() -> io::Result<Self> {
        Self::open(&news_win::install_paths()?.dir.join("vault"))
    }

    fn path(&self, s: &'static Secret) -> PathBuf {
        self.dir.join(format!("{}.bin", s.name))
    }

    fn entropy(s: &'static Secret) -> Vec<u8> {
        format!("news-vault/{}", s.name).into_bytes()
    }

    /// Store `value`, replacing what was there: written to a new admin-only file beside it, then
    /// renamed over it (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`, which replaces a link itself,
    /// never its target), so a failed write leaves the old value in place.
    pub fn set(&self, s: &'static Secret, value: &str) -> io::Result<()> {
        let blob = news_win::protect(value.as_bytes(), &Self::entropy(s))?;
        let tmp = self.dir.join(format!("{}.bin.new", s.name));
        news_win::write_admin_private(&tmp, &blob)?;
        std::fs::rename(&tmp, self.path(s)).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// `vault\.migrated`: written once the first migration moved everything, so Credential Manager is
    /// never read into the vault again. Any `news/<name>` entry found later was planted by a process
    /// running as Karthik (only Board's `credential.set` may set a credential): it is deleted unread.
    fn marker(&self) -> PathBuf {
        self.dir.join(".migrated")
    }

    /// Whether the first migration is done. A link or anything unreadable counts as done, so an error
    /// never reopens the import.
    fn migrated(&self) -> bool {
        !matches!(news_win::read_no_link(&self.marker()), Ok(None))
    }

    /// The value, or `None` when it is not set. A link or an undecryptable file is an error.
    pub fn get(&self, s: &'static Secret) -> io::Result<Option<Zeroizing<String>>> {
        let Some(blob) = news_win::read_no_link(&self.path(s))? else {
            return Ok(None);
        };
        let plain = news_win::unprotect(&blob, &Self::entropy(s))?;
        let text = std::str::from_utf8(&plain)
            .map_err(|_| io::Error::other("the stored value is not UTF-8"))?;
        Ok(Some(Zeroizing::new(text.to_owned())))
    }

    /// Remove it; a missing one is not an error.
    pub fn delete(&self, s: &'static Secret) -> io::Result<()> {
        match std::fs::remove_file(self.path(s)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// When it was last set, or `None` when it is not.
    pub fn changed_at(&self, s: &'static Secret) -> Option<DateTime<Utc>> {
        let m = std::fs::symlink_metadata(self.path(s)).ok()?;
        if !m.is_file() {
            return None;
        }
        m.modified().ok().map(DateTime::from)
    }

    /// The one-time move out of Windows Credential Manager (ADR 0019 §9.2), run at every start: until
    /// [`Self::marker`] exists, each registry entry's `news/<name>` is copied into the vault unless the
    /// vault already holds one, read back, and only then deleted from Credential Manager; the marker
    /// is written once every entry moved (one that could not stays where it was, for the next start).
    /// After that, entries are deleted unread. Each retired name's entry is always deleted. Returns one
    /// line per name it acted on, never a value.
    pub fn migrate(&self, cm: &dyn CredStore) -> Vec<String> {
        let mut said = Vec::new();
        if self.migrated() {
            for name in SECRETS
                .iter()
                .map(|s| s.name)
                .chain(RETIRED.iter().copied())
            {
                let t = target(name);
                if !cm.exists(&t) {
                    continue;
                }
                said.push(match cm.delete(&t) {
                    Ok(()) => format!(
                        "credential {name}: an entry appeared in Credential Manager after the migration; deleted, not imported (set credentials in Board)"
                    ),
                    Err(e) => format!(
                        "credential {name}: an entry appeared in Credential Manager after the migration and could not be deleted: {e}"
                    ),
                });
            }
            return said;
        }
        let mut all_moved = true;
        for s in SECRETS {
            let t = target(s.name);
            let Some(old) = cm.read(&t).map(Zeroizing::new) else {
                continue;
            };
            let moved = match self.get(s) {
                Ok(Some(_)) => Ok("the vault already holds one; the old copy is deleted"),
                Ok(None) => self.set(s, &old).and_then(|()| match self.get(s)? {
                    Some(back) if *back == *old => Ok("moved into the vault"),
                    _ => Err(io::Error::other(
                        "the vault did not read back what was written",
                    )),
                }),
                Err(e) => Err(e),
            };
            said.push(match moved.and_then(|m| cm.delete(&t).map(|()| m)) {
                Ok(m) => format!(
                    "credential {}: {m}, removed from Credential Manager",
                    s.name
                ),
                Err(e) => {
                    all_moved = false;
                    format!(
                        "credential {}: not moved, left in Credential Manager: {e}",
                        s.name
                    )
                }
            });
        }
        for name in RETIRED {
            let t = target(name);
            if !cm.exists(&t) {
                continue;
            }
            said.push(match cm.delete(&t) {
                Ok(()) => format!(
                    "credential {name}: nothing reads it; removed from Credential Manager (revoke it at its provider)"
                ),
                Err(e) => format!("credential {name}: could not remove it from Credential Manager: {e}"),
            });
        }
        if all_moved && let Err(e) = news_win::write_admin_private(&self.marker(), b"") {
            said.push(format!(
                "cannot record that the migration is done ({e}); it runs again at the next start"
            ));
        }
        said
    }
}

/// Windows Credential Manager as the migration uses it (a prefixed store in tests, so they never touch
/// Karthik's real `news/` entries).
pub trait CredStore {
    fn read(&self, target: &str) -> Option<String>;
    fn delete(&self, target: &str) -> io::Result<()>;
    /// Whether an entry exists, its value dropped (and wiped) at once.
    fn exists(&self, target: &str) -> bool {
        self.read(target).map(Zeroizing::new).is_some()
    }
}

/// The current user's Credential Manager.
pub struct Credman;

impl CredStore for Credman {
    fn read(&self, target: &str) -> Option<String> {
        news_win::cred_read(target)
    }
    fn delete(&self, target: &str) -> io::Result<()> {
        news_win::cred_delete(target)
    }
}

static INSTALLED: OnceLock<std::sync::Arc<Vault>> = OnceLock::new();

/// Make `vault` the one `news_core::secrets` reads from in this process (the service, at start):
/// from then on source keys and the write-API key come from it and never from the environment
/// (with `None`, from nowhere).
pub fn install_reader(vault: Option<std::sync::Arc<Vault>>) {
    if let Some(v) = vault {
        let _ = INSTALLED.set(v);
    }
    news_core::secrets::set_credential_reader(read_installed);
}

fn read_installed(name: &str) -> Option<String> {
    let s = news_core::secrets::secret(name)?;
    let v = INSTALLED.get()?.get(s);
    match v {
        Ok(v) => v.map(|v| v.as_str().to_owned()),
        Err(e) => {
            tracing::warn!(credential = s.name, error = %e, "cannot read a credential from the vault");
            None
        }
    }
}

#[cfg(all(test, windows))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;

    /// A fresh vault beside the test binary (under the target folder, never the system temp). The runner in CI is an elevated administrator;
    /// on an unelevated laptop terminal these tests skip (they need the right to set an owner).
    pub(crate) fn temp_vault(tag: &str) -> Option<(Vault, PathBuf)> {
        if !news_win::is_elevated() {
            assert!(
                std::env::var_os("CI").is_none(),
                "the vault tests need an elevated runner in CI"
            );
            eprintln!("skipped: not elevated");
            return None;
        }
        let base = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!("vault-{tag}-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&base).unwrap();
        let dir = base.join("vault");
        Some((Vault::open(&dir).unwrap(), base))
    }

    pub(crate) fn nanos() -> u128 {
        std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
    }

    fn fred() -> &'static Secret {
        news_core::secrets::secret("fred-api-key").unwrap()
    }

    #[test]
    fn a_value_round_trips_encrypted_in_an_admin_only_file() {
        let Some((v, _)) = temp_vault("roundtrip") else {
            return;
        };
        let sentinel = format!("sentinel-vault-{}", nanos());
        assert!(v.get(fred()).unwrap().is_none() && v.changed_at(fred()).is_none());
        v.set(fred(), &sentinel).unwrap();
        assert_eq!(v.get(fred()).unwrap().unwrap().as_str(), sentinel);
        assert!(v.changed_at(fred()).is_some());
        let raw = std::fs::read(v.dir.join("fred-api-key.bin")).unwrap();
        assert!(
            !raw.windows(sentinel.len())
                .any(|w| w == sentinel.as_bytes())
        );
        // Another credential's entropy does not open it: each file is bound to its name.
        let bls = news_core::secrets::secret("bls-api-key").unwrap();
        std::fs::copy(
            v.dir.join("fred-api-key.bin"),
            v.dir.join("bls-api-key.bin"),
        )
        .unwrap();
        assert!(v.get(bls).is_err());
        // Folder and file: SYSTEM and Administrators only, owner Administrators, nothing inherited.
        for p in [v.dir.clone(), v.dir.join("fred-api-key.bin")] {
            let sddl = news_win::dacl_sddl(&p).unwrap();
            assert!(sddl.starts_with("O:BAD:P"), "{sddl}");
            assert!(
                !sddl.contains(";BU)") && !sddl.contains(";AU)") && !sddl.contains(";WD)"),
                "{sddl}"
            );
            assert!(!sddl.contains(";S-1-5-21-"), "a user is in {sddl}");
        }
        v.delete(fred()).unwrap();
        v.delete(fred()).unwrap();
        assert!(v.get(fred()).unwrap().is_none());
    }

    #[test]
    fn links_are_refused_for_the_folder_and_for_a_file() {
        let Some((v, base)) = temp_vault("links") else {
            return;
        };
        // The vault folder itself as a link: refused, never made private through.
        let elsewhere = base.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        let linked = base.join("linked-vault");
        std::os::windows::fs::symlink_dir(&elsewhere, &linked).unwrap();
        assert!(Vault::open(&linked).is_err());
        // A credential file that is a link to a file someone else controls: refused, not read through.
        let planted = base.join("planted.bin");
        std::fs::write(
            &planted,
            news_win::protect(b"planted", b"news-vault/fred-api-key").unwrap(),
        )
        .unwrap();
        std::os::windows::fs::symlink_file(&planted, v.dir.join("fred-api-key.bin")).unwrap();
        assert!(v.get(fred()).is_err());
        // Setting replaces the link itself; the planted file is untouched.
        v.set(fred(), "new").unwrap();
        assert_eq!(v.get(fred()).unwrap().unwrap().as_str(), "new");
        assert!(
            std::fs::symlink_metadata(v.dir.join("fred-api-key.bin"))
                .unwrap()
                .is_file()
        );
        assert_eq!(
            news_win::unprotect(
                &std::fs::read(&planted).unwrap(),
                b"news-vault/fred-api-key"
            )
            .unwrap()
            .as_slice(),
            b"planted"
        );
    }

    /// The real Credential Manager under a test-only prefix, so a run on the laptop never touches
    /// Karthik's `news/` entries.
    struct Prefixed(String);
    impl Prefixed {
        fn map(&self, t: &str) -> String {
            t.replacen("news/", &self.0, 1)
        }
    }
    impl CredStore for Prefixed {
        fn read(&self, t: &str) -> Option<String> {
            news_win::cred_read(&self.map(t))
        }
        fn delete(&self, t: &str) -> io::Result<()> {
            news_win::cred_delete(&self.map(t))
        }
    }
    impl Drop for Prefixed {
        fn drop(&mut self) {
            for n in SECRETS
                .iter()
                .map(|s| s.name)
                .chain(RETIRED.iter().copied())
            {
                let _ = news_win::cred_delete(&format!("{}{n}", self.0));
            }
        }
    }

    #[test]
    fn migration_moves_service_credentials_deletes_every_credman_copy_and_logs_names_only() {
        let Some((v, _)) = temp_vault("migrate") else {
            return;
        };
        let cm = Prefixed(format!("news-test-{}-{}/", std::process::id(), nanos()));
        let sentinel = format!("sentinel-migrate-{}", nanos());
        let w = |name: &str, value: &str| {
            news_win::cred_write(&cm.map(&target(name)), value).unwrap();
        };
        w("fred-api-key", &format!("{sentinel}-fred"));
        w("write-api-key", &format!("{sentinel}-write"));
        w("github-token", &format!("{sentinel}-retired"));
        // Already in the vault: the vault's value wins, the old copy still goes.
        let bea = news_core::secrets::secret("bea-api-key").unwrap();
        v.set(bea, "vault-bea").unwrap();
        w("bea-api-key", &format!("{sentinel}-bea"));

        let said = v.migrate(&cm);
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(said.iter().all(|l| !l.contains(&sentinel)), "{said:?}");
        assert!(said.iter().any(|l| l.contains("credential github-token")));
        for n in [
            "fred-api-key",
            "write-api-key",
            "bea-api-key",
            "github-token",
        ] {
            assert!(
                cm.read(&target(n)).is_none(),
                "{n} is still in Credential Manager"
            );
        }
        assert_eq!(
            v.get(fred()).unwrap().unwrap().as_str(),
            format!("{sentinel}-fred")
        );
        assert_eq!(v.get(bea).unwrap().unwrap().as_str(), "vault-bea");
        // Nothing retired ever reaches the vault; a second start has nothing to do.
        assert!(!v.dir.join("github-token.bin").exists());
        assert!(v.dir.join(".migrated").is_file());
        assert!(v.migrate(&cm).is_empty());

        // After the migration nothing is imported again: a key planted in Credential Manager (any
        // process running as Karthik can write one) is deleted unread, also after a vault delete.
        let bls = news_core::secrets::secret("bls-api-key").unwrap();
        v.delete(fred()).unwrap();
        w("bls-api-key", &format!("{sentinel}-planted"));
        w("fred-api-key", &format!("{sentinel}-planted"));
        w("aws-access-key-id", &format!("{sentinel}-planted"));
        let said = v.migrate(&cm);
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(
            said.iter()
                .all(|l| l.contains("not imported") && !l.contains(&sentinel)),
            "{said:?}"
        );
        assert!(v.get(bls).unwrap().is_none() && v.get(fred()).unwrap().is_none());
        for n in ["bls-api-key", "fred-api-key", "aws-access-key-id"] {
            assert!(
                cm.read(&target(n)).is_none(),
                "{n} is still in Credential Manager"
            );
        }
    }

    #[test]
    fn a_failed_first_migration_writes_no_marker_and_a_linked_marker_counts_as_done() {
        let Some((v, base)) = temp_vault("marker") else {
            return;
        };
        struct Stuck;
        impl CredStore for Stuck {
            fn read(&self, t: &str) -> Option<String> {
                (t == "news/fred-api-key").then(|| "k".to_owned())
            }
            fn delete(&self, _: &str) -> io::Result<()> {
                Err(io::Error::other("cannot delete"))
            }
        }
        let said = v.migrate(&Stuck);
        assert!(said[0].contains("not moved"), "{said:?}");
        assert!(
            !v.dir.join(".migrated").exists(),
            "a failed move must be retried"
        );
        // A marker that is a link is never trusted to reopen the import: it counts as done.
        let elsewhere = base.join("elsewhere");
        std::fs::write(&elsewhere, b"").unwrap();
        std::os::windows::fs::symlink_file(&elsewhere, v.dir.join(".migrated")).unwrap();
        assert!(v.migrated());
    }

    #[test]
    fn setting_replaces_the_old_value_in_one_rename_and_leaves_no_temporary_file() {
        let Some((v, _)) = temp_vault("replace") else {
            return;
        };
        v.set(fred(), "old").unwrap();
        // A stale temporary file from a crash is replaced, not an obstacle.
        std::fs::write(v.dir.join("fred-api-key.bin.new"), b"stale").unwrap();
        v.set(fred(), "new").unwrap();
        assert_eq!(v.get(fred()).unwrap().unwrap().as_str(), "new");
        assert!(!v.dir.join("fred-api-key.bin.new").exists());
        let sddl = news_win::dacl_sddl(&v.dir.join("fred-api-key.bin")).unwrap();
        assert!(
            sddl.starts_with("O:BAD:P") && !sddl.contains(";BU)"),
            "{sddl}"
        );
    }
}
