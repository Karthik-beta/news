//! Which Hotline client is Board (ADR 0019 §6.2), and `news service trust-board` (§5).
//!
//! A client is classified once, at connect, while the service holds its process handle (so the pid
//! cannot be reused under it). The egui Board keeps today's rule (the installed `news.exe` with
//! argv[1] `board`) until its removal. The packaged Board must have the pinned package family in its
//! token, run `NewsBoard.exe` from exactly `<Program Files>\WindowsApps\<its package full name>\`, opened
//! without following a link, and carry exactly one Authenticode signature that `WinVerifyTrust`
//! accepts (or reports only an untrusted root for) whose leaf's SHA-256 is pinned in the admin-only
//! `board-trust.json`. Each failure is its own refusal. The signature verdict is cached per file id:
//! files under `WindowsApps` cannot change without administrator rights, and the path holds the
//! version; the pin is checked again every time, so a rotated-out signer stops at once.

use news_core::NewsError;
use news_hotline::{Client, Refusal};
use news_win::{Authenticode, PeerFacts};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zeroize::Zeroizing;

pub mod github;
use github::Http;

/// The pin file in the install folder, written only by `news service trust-board`.
pub const TRUST_FILE: &str = "board-trust.json";
/// The packaged Board's executable, at the root of its package folder.
pub const BOARD_EXE: &str = "NewsBoard.exe";
/// The package identity's name and publisher (ADR 0019 §4); the publisher equals the certificate
/// subject.
pub const PACKAGE_NAME: &str = "News.Board";
pub const PUBLISHER: &str = "CN=News Board Signing";
/// [`PUBLISHER`] as an encoded X.500 name (one CN, PrintableString), the certificate's subject.
pub const SUBJECT_DER: [u8; 31] = [
    0x30, 0x1d, 0x31, 0x1b, 0x30, 0x19, 0x06, 0x03, 0x55, 0x04, 0x03, 0x13, 0x12, b'N', b'e', b'w',
    b's', b' ', b'B', b'o', b'a', b'r', b'd', b' ', b'S', b'i', b'g', b'n', b'i', b'n', b'g',
];
/// At most this many pins: the current signer and, during a rotation, the next.
pub const MAX_PINS: usize = 2;

/// The pins in `board-trust.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardTrust {
    pub family: String,
    pub signers_sha256: Vec<[u8; 32]>,
}

impl BoardTrust {
    /// `{"family": "...", "signers_sha256": ["<64 hex>", ...]}`, one to [`MAX_PINS`] pins.
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        let family = v["family"]
            .as_str()
            .filter(|f| is_package_name(f))
            .ok_or("no valid \"family\"")?
            .to_owned();
        let pins = v["signers_sha256"]
            .as_array()
            .ok_or("no \"signers_sha256\" list")?;
        if pins.is_empty() || pins.len() > MAX_PINS {
            return Err(format!("{} pins; 1 to {MAX_PINS} allowed", pins.len()));
        }
        let signers_sha256 = pins
            .iter()
            .map(|p| {
                p.as_str()
                    .and_then(unhex)
                    .ok_or("a pin is not 64 hex digits")
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            family,
            signers_sha256,
        })
    }

    pub fn to_json(&self) -> String {
        let pins: Vec<String> = self.signers_sha256.iter().map(|p| hex(p)).collect();
        json!({"family": self.family, "signers_sha256": pins}).to_string()
    }
}

/// The pins in the install folder `dir`: `None` when the file is missing, a link, unreadable or
/// malformed (the packaged Board is then refused `board_not_trusted`).
pub fn board_trust(dir: &Path) -> Option<BoardTrust> {
    let text = news_win::read_bounded(&dir.join(TRUST_FILE))?;
    BoardTrust::parse(&text)
        .inspect_err(|e| {
            tracing::warn!("{TRUST_FILE} is not valid ({e}); no packaged Board is trusted")
        })
        .ok()
}

/// A package name as Windows forms it (letters, digits, `.`, `-`, `_`, at most 127), so it can be a
/// path component and nothing else.
pub fn is_package_name(s: &str) -> bool {
    (1..=127).contains(&s.len())
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// The package family name Windows gives `name` signed by `publisher`: `name_<publisher id>`, the id
/// being the first 64 bits of SHA-256 over the publisher in UTF-16LE, plus a zero bit, in Crockford
/// base 32 (13 characters).
pub fn family_name(name: &str, publisher: &str) -> String {
    let utf16: Vec<u8> = publisher
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let h = Sha256::digest(&utf16);
    let mut first = [0u8; 8];
    first.copy_from_slice(&h[..8]);
    let v = u128::from(u64::from_be_bytes(first)) << 1;
    const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let id: String = (0..13)
        .map(|i| ALPHABET[((v >> (60 - 5 * i)) & 31) as usize] as char)
        .collect();
    format!("{name}_{id}")
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// What the check reads from an opened image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub final_path: PathBuf,
    pub is_link: bool,
    pub volume: u64,
    pub file_id: u128,
}

/// The Windows calls the check needs, so every refusal can be tested without a packaged app.
pub trait Platform: Send + Sync {
    /// The open file, held while its signature is checked.
    type Handle;
    fn open(&self, path: &Path) -> io::Result<(Self::Handle, Image)>;
    fn verify(&self, handle: &Self::Handle) -> io::Result<Authenticode>;
}

/// The real calls ([`news_win::open_image`], [`news_win::authenticode`]).
pub struct Win;

impl Platform for Win {
    type Handle = news_win::OpenedImage;
    fn open(&self, path: &Path) -> io::Result<(Self::Handle, Image)> {
        let o = news_win::open_image(path)?;
        let img = Image {
            final_path: o.final_path.clone(),
            is_link: o.is_link,
            volume: o.volume,
            file_id: o.file_id,
        };
        Ok((o, img))
    }
    fn verify(&self, handle: &Self::Handle) -> io::Result<Authenticode> {
        news_win::authenticode(handle)
    }
}

/// Classifies Hotline clients (see the module). One per service, so the verdict cache lives as long.
pub struct Classifier<P> {
    platform: P,
    /// `FOLDERID_ProgramFiles` (from the known-folder API, never the environment).
    program_files: PathBuf,
    /// The installed `news.exe` (the egui Board's image).
    installed_exe: PathBuf,
    /// (volume, file id, final path) -> the signer leaf's SHA-256, for signatures that passed.
    verdicts: Mutex<HashMap<(u64, u128, String), [u8; 32]>>,
}

impl<P: Platform> Classifier<P> {
    pub fn new(platform: P, program_files: PathBuf, installed_exe: PathBuf) -> Self {
        Self {
            platform,
            program_files,
            installed_exe,
            verdicts: Mutex::default(),
        }
    }

    pub fn classify(&self, f: &PeerFacts, trust: Option<&BoardTrust>) -> Client {
        let Some(family) = f.package_family.as_deref() else {
            if !news_win::same_image(&f.image, &self.installed_exe.to_string_lossy()) {
                return Client::Other(Refusal::NotOurImage);
            }
            return if f.argv.get(1).map(String::as_str) == Some("board") {
                Client::LegacyBoard
            } else {
                Client::Other(Refusal::NotBoard)
            };
        };
        match self.packaged(f, family, trust) {
            Ok(full_name) => Client::PackagedBoard { full_name },
            Err(r) => {
                tracing::warn!(
                    pid = f.pid,
                    refusal = r.as_str(),
                    "packaged client is not Board"
                );
                Client::Other(r)
            }
        }
    }

    fn packaged(
        &self,
        f: &PeerFacts,
        family: &str,
        trust: Option<&BoardTrust>,
    ) -> Result<String, Refusal> {
        let trust = trust.ok_or(Refusal::BoardNotTrusted)?;
        if !family.eq_ignore_ascii_case(&trust.family) {
            return Err(Refusal::NotBoard);
        }
        let full = f
            .package_full_name
            .as_deref()
            .filter(|n| is_package_name(n))
            .ok_or(Refusal::NotInstalledPackage)?;
        // Spelled with `\` (not `Path::join`) so the rule reads the same in the Linux tests.
        let want = format!(
            r"{}\WindowsApps\{full}\{BOARD_EXE}",
            self.program_files.display()
        );
        // Compared as text before any file access: the service never opens a path the client chose
        // (a UNC or WebDAV image would send its credentials out; a local one could be oplocked).
        if f.image.starts_with(r"\\")
            || f.image.starts_with("//")
            || !news_win::same_image(&f.image, &want)
        {
            return Err(Refusal::NotInstalledPackage);
        }
        let (handle, img) = self
            .platform
            .open(Path::new(&want))
            .map_err(|_| Refusal::NotInstalledPackage)?;
        let got = img.final_path.to_string_lossy();
        if img.is_link || !news_win::same_image(&got, &want) {
            return Err(Refusal::NotInstalledPackage);
        }
        let key = (img.volume, img.file_id, got.to_lowercase());
        let cached = self.verdicts.lock().ok().and_then(|v| v.get(&key).copied());
        let leaf = match cached {
            Some(leaf) => leaf,
            None => {
                let a = self
                    .platform
                    .verify(&handle)
                    .map_err(|_| Refusal::BadSignature)?;
                let leaf = signer_of(&a).inspect_err(|_| {
                    tracing::warn!(pid = f.pid, status = %format!("{:#010x}", a.status),
                        signatures = a.signatures, "packaged client's signature refused");
                })?;
                if let Ok(mut v) = self.verdicts.lock() {
                    v.insert(key, leaf);
                }
                leaf
            }
        };
        if !trust.signers_sha256.contains(&leaf) {
            return Err(Refusal::UnpinnedSigner);
        }
        Ok(full.to_owned())
    }
}

/// The SHA-256 of the signer's leaf when the signature is acceptable: `WinVerifyTrust` returned
/// success or only an untrusted root, exactly one signature, and a leaf was read.
fn signer_of(a: &Authenticode) -> Result<[u8; 32], Refusal> {
    let status_ok = a.status == 0 || a.status == news_win::CERT_E_UNTRUSTEDROOT;
    match (&a.leaf, status_ok && a.signatures == 1) {
        (Some(leaf), true) => Ok(Sha256::digest(leaf).into()),
        _ => Err(Refusal::BadSignature),
    }
}

// ---- news service trust-board ---------------------------------------------------------------------

/// The pins after adding `leaf`: with no pin file, just it; with one, only under `rotate`, which
/// keeps the newest existing pin beside it.
pub fn next_pins(
    existing: Option<BoardTrust>,
    leaf: [u8; 32],
    rotate: bool,
) -> Result<BoardTrust, String> {
    let family = family_name(PACKAGE_NAME, PUBLISHER);
    match existing {
        None => Ok(BoardTrust {
            family,
            signers_sha256: vec![leaf],
        }),
        Some(_) if !rotate => Err(format!(
            "{TRUST_FILE} already pins a Board signer; pass --rotate to add a new key beside it"
        )),
        Some(t) => {
            let mut pins: Vec<[u8; 32]> = t.signers_sha256.last().copied().into_iter().collect();
            pins.push(leaf);
            Ok(BoardTrust {
                family,
                signers_sha256: pins,
            })
        }
    }
}

/// `news service trust-board --github-app <client id> [--rotate]`, from an administrator terminal,
/// as the installed `news.exe` (ADR 0019 §5): sign Karthik in by the device flow, check the app, K4
/// and K5, make the Board signing key in memory, hand it to GitHub, then trust its certificate for
/// sideloading (`LocalMachine\TrustedPeople`) and pin its leaf in the admin-only install folder.
/// The upload comes first, so a failed one changes nothing on this machine.
pub async fn trust_board(rotate: bool, github_app: &str) -> Result<Value, NewsError> {
    let fail = |what: &str, e: io::Error| NewsError::internal(format!("{what}: {e}"));
    if !cfg!(windows) {
        return Err(NewsError::precondition(
            "trust-board sets up Windows package signing",
        ));
    }
    if !github::is_client_id(github_app) {
        return Err(NewsError::usage(
            "--github-app takes the signing-setup app's Client ID (K7)",
        ));
    }
    if !news_win::is_elevated() {
        return Err(
            NewsError::precondition("trust-board needs an administrator terminal").with_hint(
                r#"run `& "$env:ProgramFiles\News\news.exe" service trust-board --github-app <Client ID>` there"#,
            ),
        );
    }
    let p = news_win::install_paths().map_err(|e| fail("cannot find the install folder", e))?;
    let me = std::env::current_exe().map_err(|e| fail("cannot read this program's path", e))?;
    if !news_win::same_image(&me.to_string_lossy(), &p.exe.to_string_lossy()) {
        return Err(NewsError::precondition(format!(
            "trust-board runs only as the installed {}, not {}",
            p.exe.display(),
            me.display()
        )));
    }
    // Check the folder is still administrators-only by setting it again.
    news_win::make_admin_only(&p.dir, true)
        .map_err(|e| fail(&format!("cannot restrict {}", p.dir.display()), e))?;
    let existing = board_trust(&p.dir);
    if existing.is_some() && !rotate {
        return Err(
            NewsError::conflict(format!("{TRUST_FILE} already pins a Board signer"))
                .with_hint("pass --rotate to add a new key beside it"),
        );
    }
    let http = github::GitHubHttp::new()?;
    let token = github::sign_in(&http, github_app, &mut |s| eprintln!("{s}")).await?;
    github::check_app(&http, &token, github_app).await?;
    let rulesets = github::check_k4(&http, &token).await?;
    let found = laptop_credentials()?;
    let checked = github::check_k5(&http, &token, &found).await?;
    drop(found);
    github::confirm_no_bypass(&rulesets, &mut |s| eprintln!("{s}"), &mut || {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).map(|_| line)
    })?;
    let cert = news_win::new_code_signing_cert(&SUBJECT_DER)
        .map_err(|e| fail("cannot make the signing key", e))?;
    let leaf: [u8; 32] = Sha256::digest(&cert.der).into();
    let pins = next_pins(existing, leaf, rotate).map_err(NewsError::conflict)?;
    let f = p.dir.join(TRUST_FILE);
    publish_then_trust(
        &http,
        &token,
        &cert,
        &pins,
        news_win::trust_in_machine_people,
        |bytes| {
            news_win::write_admin_private(&f, bytes)?;
            // Pins are public (certificate hashes): Users may read them, so `update-bureau.ps1
            // -Board` checks a package's signer unelevated; only administrators can write them.
            news_win::make_admin_only(&f, false)
        },
    )
    .await?;
    let (sha256, sha1) = (hex(&leaf), hex(&cert.sha1));
    let pem = pem(&cert.der);
    Ok(json!({
        "family": pins.family, "sha256": sha256, "sha1": sha1, "pem": pem,
        "credentials_checked": checked,
        "text": format!("Board signing certificate {PUBLISHER}: SHA-256 {sha256}, thumbprint (SHA-1) {sha1}. \
            Uploaded to the {} environment, trusted in LocalMachine\\TrustedPeople and pinned in {}. \
            Now uninstall the News signing setup app (K9).\n{pem}", github::ENVIRONMENT, f.display()),
    }))
}

/// Steps 5–7: upload, then import, then pin. Any failure stops there, and its hint says exactly
/// what GitHub and this machine now hold and how to recover. A failed upload calls neither `import`
/// nor `pin`; the key, never written to disk, is dropped.
async fn publish_then_trust<H: Http>(
    h: &H,
    token: &str,
    cert: &news_win::SigningCert,
    pins: &BoardTrust,
    import: impl FnOnce(&[u8]) -> io::Result<()>,
    pin: impl FnOnce(&[u8]) -> io::Result<()>,
) -> Result<(), NewsError> {
    use github::{ENVIRONMENT, PASSWORD_SECRET, PFX_SECRET, PIN_VARIABLE};
    // A pin file existed before this run exactly when the new pins keep one beside the new key.
    let rerun = if pins.signers_sha256.len() > 1 {
        "run trust-board again with --rotate"
    } else {
        "run trust-board again"
    };
    let leaf = hex(&Sha256::digest(&cert.der));
    let mut changed = false;
    if let Err(e) = github::upload(h, token, &cert.pfx, &cert.password, &leaf, &mut changed).await {
        let hint = if changed {
            format!(
                "GitHub's {ENVIRONMENT} environment may now be half-updated: {PFX_SECRET} may hold \
                 the new key while {PASSWORD_SECRET} and {PIN_VARIABLE} hold the old values (or \
                 none), so Board releases will fail to sign until this is fixed. This laptop is \
                 unchanged: no certificate was trusted, no pin was written, and the new key was \
                 discarded. To recover, {rerun}; or delete the {PFX_SECRET} and \
                 {PASSWORD_SECRET} secrets of {ENVIRONMENT} on GitHub."
            )
        } else {
            format!(
                "Nothing was changed, on GitHub or on this laptop: no secret was set, no \
                 certificate was trusted, no pin was written, and the key was discarded. Fix the \
                 cause and {rerun}."
            )
        };
        return Err(e.with_hint(hint));
    }
    let uploaded = format!(
        "GitHub's {ENVIRONMENT} environment now holds the new key, its password and its pin \
         ({PIN_VARIABLE} = {leaf}), so the next Board release is signed with it"
    );
    import(&cert.der).map_err(|e| {
        NewsError::internal(format!(
            "cannot add the certificate to LocalMachine\\TrustedPeople: {e}"
        ))
        .with_hint(format!(
            "{uploaded}, but this laptop does not trust or pin it, so it will refuse that release. \
             This laptop is unchanged: the certificate was not trusted and no pin was written. To \
             recover, {rerun}: it makes a new key and replaces the one on GitHub."
        ))
    })?;
    pin(pins.to_json().as_bytes()).map_err(|e| {
        NewsError::internal(format!("cannot write {TRUST_FILE}: {e}")).with_hint(format!(
            "{uploaded}. This laptop half-trusts it: the certificate (SHA-1 {}) WAS added to \
             LocalMachine\\TrustedPeople, but {TRUST_FILE} was not written, so the service will \
             refuse the new Board. To recover, remove that certificate (`Remove-Item \
             Cert:\\LocalMachine\\TrustedPeople\\{}` in an administrator terminal), then {rerun}.",
            hex(&cert.sha1),
            hex(&cert.sha1).to_uppercase()
        ))
    })
}

/// Every GitHub credential `trust-board` can find on this laptop (K5): `GH_TOKEN`, `GITHUB_TOKEN`,
/// `GH_ENTERPRISE_TOKEN` and `GITHUB_PERSONAL_ACCESS_TOKEN` in this process, `HKCU\Environment`
/// and the system environment; `gh`'s `hosts.yml`; git's `~/.git-credentials`; `_netrc` and
/// `.netrc`; those variables anywhere in `~/.claude.json`; and the Credential Manager entries of
/// `gh` and Git Credential Manager for github.com. A store that exists but cannot be read refuses.
fn laptop_credentials() -> Result<Vec<Zeroizing<String>>, NewsError> {
    let mut found: Vec<Zeroizing<String>> = Vec::new();
    for name in github::TOKEN_VARIABLES {
        match std::env::var(name) {
            Ok(v) => found.push(Zeroizing::new(v)),
            Err(std::env::VarError::NotPresent) => {}
            Err(e) => return Err(github::unreadable(&format!("${name}"), &e.to_string())),
        }
        for (machine, place) in [
            (false, "HKCU\\Environment"),
            (true, "the system environment"),
        ] {
            let v = news_win::env_var(machine, name)
                .map_err(|e| github::unreadable(&format!("{name} in {place}"), &e.to_string()))?;
            found.extend(v);
        }
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    // Every place `gh` may keep its configuration, not only the one it would pick.
    let mut gh_dirs: Vec<PathBuf> = Vec::new();
    gh_dirs.extend(std::env::var_os("GH_CONFIG_DIR").map(PathBuf::from));
    gh_dirs.extend(std::env::var_os("XDG_CONFIG_HOME").map(|d| PathBuf::from(d).join("gh")));
    gh_dirs.extend(std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("GitHub CLI")));
    for d in gh_dirs {
        if let Some(t) = github::read_store(&d.join("hosts.yml"))? {
            found.extend(github::hosts_yml_tokens(&t));
        }
    }
    if let Some(home) = home {
        for f in [
            home.join(".git-credentials"),
            home.join(".config").join("git").join("credentials"),
        ] {
            if let Some(t) = github::read_store(&f)? {
                found.extend(github::git_credentials_tokens(&t));
            }
        }
        for f in [home.join("_netrc"), home.join(".netrc")] {
            if let Some(t) = github::read_store(&f)? {
                found.extend(github::netrc_tokens(&t));
            }
        }
        let claude = home.join(".claude.json");
        if let Some(t) = github::read_store(&claude)? {
            found.extend(
                github::json_tokens(&t)
                    .map_err(|e| github::unreadable(&claude.display().to_string(), &e))?,
            );
        }
    }
    let blobs = news_win::cred_secrets(github::is_github_target)
        .map_err(|e| github::unreadable("Windows Credential Manager", &e.to_string()))?;
    found.extend(blobs.iter().filter_map(|b| github::blob_text(b)));
    found.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
    found.dedup_by(|a, b| a.as_str() == b.as_str());
    Ok(found)
}

/// The certificate as PEM, 64 base64 characters a line.
fn pem(der: &[u8]) -> String {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let lines: Vec<&str> = b64
        .as_bytes()
        .chunks(64)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect();
    format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        lines.join("\n")
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const PF: &str = r"C:\Program Files";
    const FULL: &str = "News.Board_1.0.42.0_x64__zm4e8vt6d8a7c";

    fn family() -> String {
        family_name(PACKAGE_NAME, PUBLISHER)
    }

    fn board_path() -> String {
        format!(r"{PF}\WindowsApps\{FULL}\NewsBoard.exe")
    }

    fn leaf_der() -> Vec<u8> {
        b"pinned leaf".to_vec()
    }

    fn pin() -> [u8; 32] {
        Sha256::digest(leaf_der()).into()
    }

    fn trust() -> BoardTrust {
        BoardTrust {
            family: family(),
            signers_sha256: vec![pin()],
        }
    }

    /// What the fake platform reports for every image.
    #[derive(Clone)]
    struct Fake {
        open: Result<Image, ()>,
        sig: Authenticode,
    }

    /// A fake that counts signature checks.
    struct Counting(Fake, AtomicU32);

    impl Platform for Counting {
        type Handle = ();
        fn open(&self, _: &Path) -> io::Result<((), Image)> {
            self.0
                .open
                .clone()
                .map(|i| ((), i))
                .map_err(|()| io::Error::other("cannot open"))
        }
        fn verify(&self, _: &()) -> io::Result<Authenticode> {
            self.1.fetch_add(1, Ordering::SeqCst);
            Ok(self.0.sig.clone())
        }
    }

    fn good() -> Fake {
        Fake {
            open: Ok(Image {
                final_path: PathBuf::from(board_path()),
                is_link: false,
                volume: 7,
                file_id: 42,
            }),
            sig: Authenticode {
                status: news_win::CERT_E_UNTRUSTEDROOT,
                signatures: 1,
                leaf: Some(leaf_der()),
            },
        }
    }

    fn packaged() -> PeerFacts {
        PeerFacts {
            pid: 9,
            sid: Some("S-1-5-21-1-2-3-1001".into()),
            integrity_rid: 0x2000,
            image: board_path(),
            argv: vec![board_path()],
            in_marker_job: false,
            package_family: Some(family()),
            package_full_name: Some(FULL.into()),
        }
    }

    /// A platform whose files must never be touched.
    struct NeverOpens;

    impl Platform for NeverOpens {
        type Handle = ();
        fn open(&self, p: &Path) -> io::Result<((), Image)> {
            panic!("opened {}", p.display())
        }
        fn verify(&self, _: &()) -> io::Result<Authenticode> {
            panic!("verified")
        }
    }

    #[test]
    fn a_client_chosen_path_is_refused_before_any_file_access() {
        let c = Classifier::new(
            NeverOpens,
            PathBuf::from(PF),
            PathBuf::from(format!(r"{PF}\News\news.exe")),
        );
        for image in [
            format!(r"\\attacker.example\share\WindowsApps\{FULL}\NewsBoard.exe"),
            r"\\attacker.example@SSL\DavWWWRoot\NewsBoard.exe".to_owned(),
            format!(r"\\?\UNC\attacker.example\s\{FULL}\NewsBoard.exe"),
            format!(r"\\.\GLOBALROOT\Device\Mup\h\s\{FULL}\NewsBoard.exe"),
            format!("//attacker.example/s/{FULL}/NewsBoard.exe"),
            r"C:\Users\k\NewsBoard.exe".to_owned(),
        ] {
            let f = PeerFacts {
                image: image.clone(),
                ..packaged()
            };
            assert_eq!(
                c.classify(&f, Some(&trust())),
                Client::Other(Refusal::NotInstalledPackage),
                "{image}"
            );
        }
    }

    fn classify(fake: Fake, f: &PeerFacts, t: Option<&BoardTrust>) -> Client {
        Classifier::new(
            Counting(fake, AtomicU32::new(0)),
            PathBuf::from(PF),
            PathBuf::from(format!(r"{PF}\News\news.exe")),
        )
        .classify(f, t)
    }

    #[test]
    fn the_family_name_is_windows_own() {
        // Microsoft's own publisher id, as every inbox package family shows it.
        assert_eq!(
            family_name(
                "Microsoft.WindowsCalculator",
                "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"
            ),
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe"
        );
        assert_eq!(family(), "News.Board_zm4e8vt6d8a7c");
        assert_eq!(&SUBJECT_DER[13..], b"News Board Signing");
    }

    #[test]
    fn the_packaged_board_is_admitted_and_its_verdict_cached() {
        let c = Classifier::new(
            Counting(good(), AtomicU32::new(0)),
            PathBuf::from(PF),
            PathBuf::from(format!(r"{PF}\News\news.exe")),
        );
        let want = Client::PackagedBoard {
            full_name: FULL.into(),
        };
        assert_eq!(c.classify(&packaged(), Some(&trust())), want);
        // Case does not matter in a Windows path or family name.
        let mut f = packaged();
        f.image = f.image.to_uppercase();
        f.package_family = f.package_family.map(|s| s.to_uppercase());
        assert_eq!(c.classify(&f, Some(&trust())), want);
        assert_eq!(
            c.platform.1.load(Ordering::SeqCst),
            1,
            "verified once per file"
        );
        // The pin is checked on every connect, so a signer rotated out is refused at once.
        let other = BoardTrust {
            signers_sha256: vec![[9; 32]],
            ..trust()
        };
        assert_eq!(
            c.classify(&packaged(), Some(&other)),
            Client::Other(Refusal::UnpinnedSigner)
        );
        // Success from a machine that trusts the root is accepted too.
        let mut ok = good();
        ok.sig.status = 0;
        assert_eq!(classify(ok, &packaged(), Some(&trust())), want);
    }

    #[test]
    fn every_way_of_not_being_the_packaged_board_is_refused_for_its_own_reason() {
        let t = trust();
        let other_pf = |p: &str| {
            let mut g = good();
            g.open.as_mut().unwrap().final_path = PathBuf::from(p);
            g
        };
        let sig = |status: i32, signatures: u32, leaf: Option<Vec<u8>>| {
            let mut g = good();
            g.sig = Authenticode {
                status,
                signatures,
                leaf,
            };
            g
        };
        let facts = |family: Option<&str>, full: Option<&str>, image: &str| PeerFacts {
            package_family: family.map(str::to_owned),
            package_full_name: full.map(str::to_owned),
            image: image.to_owned(),
            ..packaged()
        };
        let fam = family();
        let cases: Vec<(&str, Fake, PeerFacts, Option<&BoardTrust>, Refusal)> = vec![
            (
                "no pin file",
                good(),
                packaged(),
                None,
                Refusal::BoardNotTrusted,
            ),
            (
                "another package family",
                good(),
                facts(Some("Evil.Board_zm4e8vt6d8a7c"), Some(FULL), &board_path()),
                Some(&t),
                Refusal::NotBoard,
            ),
            (
                "same name, other publisher",
                good(),
                facts(Some("News.Board_8wekyb3d8bbwe"), Some(FULL), &board_path()),
                Some(&t),
                Refusal::NotBoard,
            ),
            (
                "no full name in the token",
                good(),
                facts(Some(fam.as_str()), None, &board_path()),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                "a full name that climbs out of WindowsApps",
                other_pf(&format!(r"{PF}\News\NewsBoard.exe")),
                facts(
                    Some(fam.as_str()),
                    Some(r"..\News"),
                    &format!(r"{PF}\News\NewsBoard.exe"),
                ),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                // Developer Mode look-alike: registered from loose files in the user's folders.
                "loose-file registration outside WindowsApps",
                other_pf(r"C:\Users\k\dev\board\NewsBoard.exe"),
                facts(
                    Some(fam.as_str()),
                    Some(FULL),
                    r"C:\Users\k\dev\board\NewsBoard.exe",
                ),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                // Invoke-CommandInDesktopPackage: Board's identity, another exe.
                "another exe with Board's identity",
                other_pf(r"C:\Windows\System32\cmd.exe"),
                facts(
                    Some(fam.as_str()),
                    Some(FULL),
                    r"C:\Windows\System32\cmd.exe",
                ),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                "another exe in Board's package folder",
                other_pf(&format!(r"{PF}\WindowsApps\{FULL}\Other.exe")),
                facts(
                    Some(fam.as_str()),
                    Some(FULL),
                    &format!(r"{PF}\WindowsApps\{FULL}\Other.exe"),
                ),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                "another version's folder",
                other_pf(&format!(
                    r"{PF}\WindowsApps\News.Board_1.0.41.0_x64__zm4e8vt6d8a7c\NewsBoard.exe"
                )),
                packaged(),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                // The right name, but the final path behind a junction or link is elsewhere.
                "a path through a link to elsewhere",
                other_pf(r"D:\planted\NewsBoard.exe"),
                packaged(),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                "the final component is a link",
                {
                    let mut g = good();
                    g.open.as_mut().unwrap().is_link = true;
                    g
                },
                packaged(),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                "the image cannot be opened",
                Fake {
                    open: Err(()),
                    ..good()
                },
                packaged(),
                Some(&t),
                Refusal::NotInstalledPackage,
            ),
            (
                "unsigned",
                sig(news_win::TRUST_E_NOSIGNATURE, 1, None),
                packaged(),
                Some(&t),
                Refusal::BadSignature,
            ),
            (
                "tampered after signing",
                sig(news_win::TRUST_E_BAD_DIGEST, 1, Some(leaf_der())),
                packaged(),
                Some(&t),
                Refusal::BadSignature,
            ),
            (
                "an expired or otherwise bad chain",
                sig(0x800B_0101_u32 as i32, 1, Some(leaf_der())),
                packaged(),
                Some(&t),
                Refusal::BadSignature,
            ),
            (
                "two signatures",
                sig(0, 2, Some(leaf_der())),
                packaged(),
                Some(&t),
                Refusal::BadSignature,
            ),
            (
                "no leaf read",
                sig(0, 1, None),
                packaged(),
                Some(&t),
                Refusal::BadSignature,
            ),
            (
                // A certificate added to CurrentUser\Root makes the chain succeed; the pin still fails.
                "signed by another key",
                sig(0, 1, Some(b"another leaf".to_vec())),
                packaged(),
                Some(&t),
                Refusal::UnpinnedSigner,
            ),
        ];
        for (name, fake, f, t, want) in cases {
            assert_eq!(classify(fake, &f, t), Client::Other(want), "{name}");
        }
    }

    #[test]
    fn the_egui_board_keeps_todays_rule() {
        let news = format!(r"{PF}\News\news.exe");
        let unpackaged = |image: &str, argv: &[&str]| PeerFacts {
            image: image.to_owned(),
            argv: argv.iter().map(|s| (*s).to_owned()).collect(),
            package_family: None,
            package_full_name: None,
            ..packaged()
        };
        let t = trust();
        for (f, want) in [
            (
                unpackaged(&news, &[news.as_str(), "board"]),
                Client::LegacyBoard,
            ),
            (
                unpackaged(&news.to_uppercase(), &[news.as_str(), "board"]),
                Client::LegacyBoard,
            ),
            (
                unpackaged(&news, &[news.as_str(), "run", "status"]),
                Client::Other(Refusal::NotBoard),
            ),
            (
                unpackaged(r"C:\dev\news\target\debug\news.exe", &["news", "board"]),
                Client::Other(Refusal::NotOurImage),
            ),
            (
                unpackaged(r"C:\Program Files\PowerShell\7\pwsh.exe", &["pwsh"]),
                Client::Other(Refusal::NotOurImage),
            ),
        ] {
            assert_eq!(classify(good(), &f, Some(&t)), want, "{f:?}");
            assert_eq!(classify(good(), &f, None), want, "{f:?}");
        }
    }

    #[test]
    fn the_pin_file_round_trips_and_refuses_anything_else() {
        let t = BoardTrust {
            family: family(),
            signers_sha256: vec![pin(), [0xab; 32]],
        };
        assert_eq!(BoardTrust::parse(&t.to_json()).unwrap(), t);
        let h = hex(&pin());
        for bad in [
            String::new(),
            "{}".to_owned(),
            format!(r#"{{"family": "x/y", "signers_sha256": ["{h}"]}}"#),
            format!(r#"{{"family": "..", "signers_sha256": ["{h}"]}}"#),
            format!(r#"{{"family": "{}", "signers_sha256": []}}"#, family()),
            format!(
                r#"{{"family": "{}", "signers_sha256": ["{h}", "{h}", "{h}"]}}"#,
                family()
            ),
            format!(
                r#"{{"family": "{}", "signers_sha256": ["{}"]}}"#,
                family(),
                &h[..62]
            ),
            format!(
                r#"{{"family": "{}", "signers_sha256": ["{}zz"]}}"#,
                family(),
                &h[..62]
            ),
            format!(r#"{{"family": "{}", "signers_sha256": "{h}"}}"#, family()),
        ] {
            assert!(BoardTrust::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_planted_or_missing_pin_file_trusts_nothing() {
        let dir = std::env::temp_dir().join(format!("news-trust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(board_trust(&dir), None);
        std::fs::write(dir.join(TRUST_FILE), "not json").unwrap();
        assert_eq!(board_trust(&dir), None);
        std::fs::write(dir.join(TRUST_FILE), trust().to_json()).unwrap();
        assert_eq!(board_trust(&dir), Some(trust()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_keeps_the_newest_pin_beside_the_new_one() {
        let a = [1; 32];
        let b = [2; 32];
        let c = [3; 32];
        let first = next_pins(None, a, false).unwrap();
        assert_eq!(first.signers_sha256, [a]);
        assert_eq!(first.family, family());
        assert!(next_pins(Some(first.clone()), b, false).is_err());
        let two = next_pins(Some(first), b, true).unwrap();
        assert_eq!(two.signers_sha256, [a, b]);
        assert_eq!(
            next_pins(Some(two), c, true).unwrap().signers_sha256,
            [b, c]
        );
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    #[cfg(not(windows))]
    #[test]
    fn trust_board_refuses_off_windows() {
        assert!(block(trust_board(false, github::tests::CLIENT_ID)).is_err());
    }

    fn test_cert() -> news_win::SigningCert {
        news_win::SigningCert {
            der: b"test certificate".to_vec(),
            sha1: [7; 20],
            pfx: Zeroizing::new(b"test pfx".to_vec()),
            password: Zeroizing::new("test-password".to_owned()),
        }
    }

    #[test]
    fn a_failed_upload_leaves_no_import_and_no_pin() {
        use github::tests::{APP_TOKEN, api, github_ok};
        use github::{ENVIRONMENT, Method, OWNER, PASSWORD_SECRET, PFX_SECRET, PIN_VARIABLE, REPO};
        let env = format!("/repos/{OWNER}/{REPO}/environments/{ENVIRONMENT}");
        let pins = next_pins(None, [1; 32], false).unwrap();
        // (failing call, whether GitHub may hold something new afterwards)
        for (method, path, github_changed) in [
            (Method::Get, format!("{env}/secrets/public-key"), false),
            (Method::Put, format!("{env}/secrets/{PFX_SECRET}"), false),
            (
                Method::Put,
                format!("{env}/secrets/{PASSWORD_SECRET}"),
                true,
            ),
            (
                Method::Patch,
                format!("{env}/variables/{PIN_VARIABLE}"),
                true,
            ),
        ] {
            let m = github_ok();
            m.set(
                method,
                &api(&path),
                422,
                serde_json::json!({"message": "down"}),
            );
            let touched = std::cell::Cell::new(0);
            let r = block(publish_then_trust(
                &m,
                APP_TOKEN,
                &test_cert(),
                &pins,
                |_| {
                    touched.set(touched.get() + 1);
                    Ok(())
                },
                |_| {
                    touched.set(touched.get() + 1);
                    Ok(())
                },
            ));
            let hint = r.unwrap_err().hint.unwrap();
            if github_changed {
                assert!(
                    hint.contains("half-updated") && hint.contains("This laptop is unchanged"),
                    "{path}: {hint}"
                );
                assert!(hint.contains(&format!("delete the {PFX_SECRET}")), "{hint}");
                assert!(!hint.contains("Nothing was changed"), "{path}: {hint}");
            } else {
                assert!(
                    hint.starts_with("Nothing was changed, on GitHub or on this laptop"),
                    "{path}: {hint}"
                );
            }
            assert!(
                hint.contains("run trust-board again") && !hint.contains("--rotate"),
                "{hint}"
            );
            assert_eq!(touched.get(), 0, "{path}: the laptop was changed");
        }
        // After a good upload: import, then the pin, with the certificate and the pins.
        let order = std::cell::RefCell::new(Vec::new());
        block(publish_then_trust(
            &github_ok(),
            APP_TOKEN,
            &test_cert(),
            &pins,
            |der| {
                order
                    .borrow_mut()
                    .push(String::from_utf8(der.to_vec()).unwrap());
                Ok(())
            },
            |bytes| {
                order
                    .borrow_mut()
                    .push(String::from_utf8(bytes.to_vec()).unwrap());
                Ok(())
            },
        ))
        .unwrap();
        assert_eq!(
            *order.borrow(),
            ["test certificate".to_owned(), pins.to_json()]
        );
        // A failed import writes no pin, and says GitHub has the key and the laptop does not.
        let pinned = std::cell::Cell::new(false);
        let rotating = next_pins(Some(pins.clone()), [2; 32], true).unwrap();
        let e = block(publish_then_trust(
            &github_ok(),
            APP_TOKEN,
            &test_cert(),
            &rotating,
            |_| Err(io::Error::other("store refused")),
            |_| {
                pinned.set(true);
                Ok(())
            },
        ))
        .unwrap_err();
        assert!(!pinned.get());
        let hint = e.hint.unwrap();
        assert!(
            hint.contains("now holds the new key") && hint.contains("certificate was not trusted"),
            "{hint}"
        );
        assert!(
            hint.contains("run trust-board again with --rotate"),
            "{hint}"
        );
        // A failed pin after the import names the certificate to remove.
        let e = block(publish_then_trust(
            &github_ok(),
            APP_TOKEN,
            &test_cert(),
            &pins,
            |_| Ok(()),
            |_| Err(io::Error::other("disk full")),
        ))
        .unwrap_err();
        let hint = e.hint.unwrap();
        assert!(
            hint.contains(r"WAS added to LocalMachine\TrustedPeople"),
            "{hint}"
        );
        assert!(
            hint.contains(&format!(r"TrustedPeople\{}", "07".repeat(20))),
            "{hint}"
        );
    }

    #[test]
    fn the_certificate_prints_as_pem() {
        let p = pem(&[0u8; 100]);
        assert!(p.starts_with("-----BEGIN CERTIFICATE-----\nAAAA"));
        assert!(p.ends_with("\n-----END CERTIFICATE-----\n"));
        assert!(p.lines().all(|l| l.len() <= 64));
    }
}
