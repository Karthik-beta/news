//! Every Win32 call of the Bureau service, behind safe functions (ADR 0008 §2, §8.2). The only crate
//! allowed `unsafe`: each unsafe function carries `#[allow(unsafe_code)]` and each block a `// SAFETY:`
//! comment. Off Windows every function returns `Unsupported`, so the workspace builds and tests on
//! Linux CI.
//!
//! What is here: the Hotline pipe (`D:P(A;;GA;;;<sid>)`, first instance only, remote clients
//! rejected), the facts about a connected client (pid, user, integrity, image path, command line,
//! membership of the root marker job), the client's check of the server's image, and Job Objects (the
//! root marker job with kill-on-close and no breakaway, nested per-run jobs, terminate, emptiness, and
//! adopting a suspended child: Ghost's spawn marker, #18), and Low-integrity processes
//! (`spawn_low_suspended`) with Low-labelled work folders (`label_low`), and tool children (`tool`:
//! docker and bun at Medium integrity, recorded paths, an allow-listed environment).

#[cfg(not(windows))]
use std::io;

/// Facts about a connected Hotline client, read from the kernel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerFacts {
    pub pid: u32,
    /// The client's user SID, or `None` when its token cannot be opened (another user).
    pub sid: Option<String>,
    /// Mandatory integrity RID: 0x1000 Low, 0x2000 Medium, 0x3000 High, 0x4000 System.
    pub integrity_rid: u32,
    pub image: String,
    pub argv: Vec<String>,
    pub in_marker_job: bool,
    /// From the client's token: `None` for a process without package identity.
    pub package_family: Option<String>,
    pub package_full_name: Option<String>,
}

/// A client's image opened for the packaged-Board check (ADR 0019 §6.2 ii): not through a final link
/// (`FILE_FLAG_OPEN_REPARSE_POINT`), shared for reading only so it cannot be written while held.
#[derive(Debug)]
pub struct OpenedImage {
    pub file: std::fs::File,
    /// `GetFinalPathNameByHandleW` of the open handle, without `\\?\`.
    pub final_path: std::path::PathBuf,
    /// The name opened is itself a reparse point (a link).
    pub is_link: bool,
    pub volume: u64,
    pub file_id: u128,
}

/// What `WinVerifyTrust` said about a file's embedded Authenticode signature (ADR 0019 §6.2 iii).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authenticode {
    /// `WinVerifyTrust`'s result: 0, or an HRESULT such as `CERT_E_UNTRUSTEDROOT`.
    pub status: i32,
    /// Primary plus secondary signatures.
    pub signatures: u32,
    /// The DER of the first signer's leaf certificate, from the same call's provider data.
    pub leaf: Option<Vec<u8>>,
}

/// `WinVerifyTrust`'s result for a good signature whose root this machine does not trust: the only
/// result other than success the Board check accepts, since the leaf is pinned.
pub const CERT_E_UNTRUSTEDROOT: i32 = 0x800B_0109_u32 as i32;
/// `WinVerifyTrust`'s result for a file changed after signing.
pub const TRUST_E_BAD_DIGEST: i32 = 0x8009_6010_u32 as i32;
/// `WinVerifyTrust`'s result for a file with no signature.
pub const TRUST_E_NOSIGNATURE: i32 = 0x800B_0100_u32 as i32;

/// A new self-signed code-signing certificate and its private key, in memory only.
pub struct SigningCert {
    pub der: Vec<u8>,
    pub sha1: [u8; 20],
    /// PKCS #12 with the private key, encrypted with `password`.
    pub pfx: zeroize::Zeroizing<Vec<u8>>,
    pub password: zeroize::Zeroizing<String>,
}

/// SDDL for the Hotline: a protected DACL with one ACE, full access for one SID.
pub fn sddl_for(sid: &str) -> String {
    format!("D:P(A;;GA;;;{sid})")
}

/// Case-insensitive comparison of two image paths (Windows paths are case-insensitive).
pub fn same_image(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The service's name in the SCM.
pub const SERVICE_NAME: &str = "NewsBureau";

/// The installed binary and its staging files: one folder under Program Files that only
/// administrators (and SYSTEM) can write, so no build step or agent running as Karthik can change the
/// binary the service runs (ADR 0007 decision 12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPaths {
    /// `%ProgramFiles%\News`
    pub dir: std::path::PathBuf,
    /// `news.exe`: what the SCM, Board's log-on entry and the Hotline's image check use.
    pub exe: std::path::PathBuf,
    /// `news.exe.new`: a build staged by `news service stage`.
    pub staged: std::path::PathBuf,
    /// `news.exe.new.sha256`: the staged build's SHA-256, written by the same elevated step.
    pub staged_hash: std::path::PathBuf,
}

impl InstallPaths {
    pub fn under(program_files: &std::path::Path) -> Self {
        let dir = program_files.join("News");
        Self {
            exe: dir.join("news.exe"),
            staged: dir.join("news.exe.new"),
            staged_hash: dir.join("news.exe.new.sha256"),
            dir,
        }
    }
}

/// A user account's SID string, `^S-1-5-21(-\d{1,10}){4}$`: a local, Microsoft or domain account.
/// Anything else (a well-known SID, an SDDL fragment) is refused before it reaches an access list.
pub fn is_user_sid(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("S-1-5-21-") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| (1..=10).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

/// An account name that can go on the elevated command line and to `LookupAccountNameW`: not empty,
/// at most 256 characters, no `"` and no control characters.
pub fn is_clean_account(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 256 && !s.chars().any(|c| c == '"' || c.is_control())
}

/// What `news service install` registers with the SCM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSpec {
    pub name: String,
    pub display_name: String,
    pub description: String,
    pub exe: std::path::PathBuf,
    /// Arguments after the executable path (`service run`).
    pub args: Vec<String>,
    /// `.\user` or `DOMAIN\user`: Karthik's own account, because `claude -p` uses his login.
    pub account: String,
}

/// The SCM's view of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScmStatus {
    /// `stopped`, `startpending`, `running`, ...
    pub state: String,
    pub running: bool,
    /// The Win32 or service-specific exit code of the last stop, when it was not clean (1069 is a
    /// log-on failure).
    pub exit_code: Option<u32>,
    pub pid: Option<u32>,
}

/// A readable reason for the exit codes Board's offline banner is likely to meet.
pub fn explain_exit_code(code: u32) -> String {
    match code {
        1069 => "Windows could not log the service on: the account password is wrong or changed. \
                 Run `news service install` again to enter it."
            .to_owned(),
        1326 => "Windows rejected the account name or password. Run `news service install` again."
            .to_owned(),
        1053 => "The service did not respond to the start request in time.".to_owned(),
        5 => "Access denied.".to_owned(),
        LINK_EXIT_CODE => {
            "The service refused to start: it could not hold the repository folder and \
                           its work folder open, one of them (or a folder above them) is a link (a \
                           symbolic link or junction), or it could not make work admin-only and \
                           clear the links in it; any of these could send its writes elsewhere. \
                           `news service run --console` in an administrator terminal says which."
                .to_owned()
        }
        other => format!("Windows error {other}."),
    }
}

mod startup;
mod tool;
pub use startup::*;
pub use tool::*;

#[cfg(windows)]
mod admin;
#[cfg(windows)]
mod imp;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod scm;
#[cfg(windows)]
mod signing;
#[cfg(windows)]
pub use admin::*;
#[cfg(windows)]
pub use imp::*;
#[cfg(windows)]
pub use signing::*;

/// Off Windows there is no SCM: every call is `Unsupported`.
#[cfg(not(windows))]
pub mod scm {
    use super::*;

    fn unsupported<T>() -> io::Result<T> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "Windows only"))
    }
    pub fn install(_spec: &ServiceSpec, _password: Option<&[u16]>) -> io::Result<()> {
        unsupported()
    }
    pub fn uninstall(_name: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn start(_name: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn stop(_name: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn status(_name: &str) -> io::Result<Option<ScmStatus>> {
        unsupported()
    }
    pub fn logon_account(_name: &str) -> io::Result<Option<String>> {
        unsupported()
    }
    pub fn dispatch(
        _name: &str,
        _body: fn(tokio::sync::watch::Receiver<bool>) -> u32,
    ) -> io::Result<()> {
        unsupported()
    }
    pub const NOT_STARTED_BY_SCM: i32 = 1063;
}

#[cfg(not(windows))]
mod stub {
    use super::*;

    fn unsupported<T>() -> io::Result<T> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "Windows only"))
    }

    /// A Job Object (stub).
    #[derive(Debug)]
    pub struct Job;

    impl Job {
        pub fn root() -> io::Result<Job> {
            unsupported()
        }
        pub fn nested(&self) -> io::Result<Job> {
            unsupported()
        }
        pub fn terminate(&self) -> io::Result<()> {
            unsupported()
        }
        pub fn active_processes(&self) -> io::Result<u32> {
            unsupported()
        }
    }

    pub fn current_user_sid() -> io::Result<String> {
        unsupported()
    }

    pub fn cred_write(_target: &str, _secret: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn cred_read(_target: &str) -> Option<String> {
        None
    }
    pub fn cred_exists(_target: &str) -> bool {
        false
    }
    pub fn cred_delete(_target: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn cred_secrets(
        _want: impl Fn(&str) -> bool,
    ) -> io::Result<Vec<zeroize::Zeroizing<Vec<u8>>>> {
        unsupported()
    }
    pub fn env_var(_machine: bool, _name: &str) -> io::Result<Option<zeroize::Zeroizing<String>>> {
        unsupported()
    }
    pub fn read_password(_prompt: &str) -> io::Result<zeroize::Zeroizing<Vec<u16>>> {
        unsupported()
    }
    pub fn install_paths() -> io::Result<crate::InstallPaths> {
        unsupported()
    }
    pub fn make_admin_only(_path: &std::path::Path, _dir: bool) -> io::Result<()> {
        unsupported()
    }
    pub fn make_tree_admin_only(_path: &std::path::Path) -> io::Result<()> {
        unsupported()
    }
    pub fn secure_work(_work: &std::path::Path) -> io::Result<()> {
        unsupported()
    }
    pub fn allow_user_write(_path: &std::path::Path, _sid: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn write_admin_private(_path: &std::path::Path, _bytes: &[u8]) -> io::Result<()> {
        unsupported()
    }
    pub fn make_private_dir(_path: &std::path::Path) -> io::Result<()> {
        unsupported()
    }
    pub fn protect(_plain: &[u8], _entropy: &[u8]) -> io::Result<Vec<u8>> {
        unsupported()
    }
    pub fn unprotect(_blob: &[u8], _entropy: &[u8]) -> io::Result<zeroize::Zeroizing<Vec<u8>>> {
        unsupported()
    }
    pub fn account_sid(_account: &str) -> io::Result<String> {
        unsupported()
    }
    pub fn is_elevated() -> bool {
        false
    }
    pub fn relaunch_elevated(_exe: &std::path::Path, _args: &str) -> io::Result<u32> {
        unsupported()
    }
    pub fn grant_service_logon(_sid: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn set_logon_entry(_command: Option<&str>) -> io::Result<()> {
        unsupported()
    }
    pub fn logon_entry_exists() -> bool {
        false
    }
    pub fn logon_entry() -> io::Result<Option<String>> {
        unsupported()
    }
    pub fn start_menu_programs() -> io::Result<[std::path::PathBuf; 2]> {
        unsupported()
    }
    pub fn set_start_menu_shortcut(_exe: Option<&std::path::Path>) -> io::Result<()> {
        unsupported()
    }
    pub fn allow_user_to_control(_service: &str, _sid: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn let_user_identify_this_process(_sid: &str) -> io::Result<()> {
        unsupported()
    }
    pub fn detach_console_if_alone() {}
    pub fn copy_text(_text: &str) -> io::Result<()> {
        unsupported()
    }
    /// Nothing to refuse: junctions are a Windows feature.
    pub fn refuse_untrusted_junctions() -> io::Result<()> {
        Ok(())
    }
    pub fn open_image(_path: &std::path::Path) -> io::Result<crate::OpenedImage> {
        unsupported()
    }
    pub fn authenticode(_image: &crate::OpenedImage) -> io::Result<crate::Authenticode> {
        unsupported()
    }
    pub fn new_code_signing_cert(_subject_der: &[u8]) -> io::Result<crate::SigningCert> {
        unsupported()
    }
    pub fn trust_in_machine_people(_der: &[u8]) -> io::Result<()> {
        unsupported()
    }
}
#[cfg(not(windows))]
pub use stub::*;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_descriptor_names_one_sid() {
        assert_eq!(
            sddl_for("S-1-5-21-1-2-3-1001"),
            "D:P(A;;GA;;;S-1-5-21-1-2-3-1001)"
        );
        assert!(same_image(r"C:\Bin\news.exe", r"c:\bin\NEWS.EXE"));
    }

    #[test]
    fn only_a_user_account_sid_is_accepted() {
        for good in [
            "S-1-5-21-1-2-3-1001",
            "S-1-5-21-3623811015-3361044348-30300820-1013",
            "S-1-5-21-0-0-0-0",
        ] {
            assert!(is_user_sid(good), "{good}");
        }
        for bad in [
            "",
            "S-1-5-18",
            "S-1-5-32-544",
            "S-1-12-1-1-2-3-4",
            "S-1-5-21-1-2-3",
            "S-1-5-21-1-2-3-4-5",
            "S-1-5-21-1-2-3-12345678901",
            "S-1-5-21-1-2-3-",
            "S-1-5-21-1-2-3-+1",
            "S-1-5-21-1-2-3-1001)(A;;GA;;;WD)",
            "S-1-5-21-1-2-3-1001\n",
            "s-1-5-21-1-2-3-1001",
            " S-1-5-21-1-2-3-1001",
            "S-1-5-21-\u{661}-2-3-4",
        ] {
            assert!(!is_user_sid(bad), "{bad:?}");
        }
    }

    #[test]
    fn an_account_with_a_quote_or_a_control_character_is_refused() {
        assert!(is_clean_account(r".\Admin"));
        assert!(is_clean_account(r"CORP\Karthik P"));
        for bad in [
            "",
            "a\"b",
            "Admin\" --sid \"S-1-5-18",
            "a\nb",
            "a\u{0}",
            "a\tb",
            "a\u{7f}",
        ] {
            assert!(!is_clean_account(bad), "{bad:?}");
        }
        assert!(!is_clean_account(&"a".repeat(257)));
    }

    #[test]
    fn the_installed_files_share_one_folder() {
        let pf = std::path::Path::new(r"C:\Program Files");
        let p = InstallPaths::under(pf);
        assert_eq!(p.dir, pf.join("News"));
        assert_eq!(p.exe, p.dir.join("news.exe"));
        assert_eq!(p.staged, p.dir.join("news.exe.new"));
        assert_eq!(p.staged_hash, p.dir.join("news.exe.new.sha256"));
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_everything_is_unsupported() {
        assert_eq!(
            current_user_sid().map_err(|e| e.kind()),
            Err(io::ErrorKind::Unsupported)
        );
        assert!(Job::root().is_err());
    }
}
