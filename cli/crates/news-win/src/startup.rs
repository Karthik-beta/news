//! What the service records for Board's offline banner and `news service status`, and what it holds
//! while it runs. The SCM keeps only an exit code, so the service writes the message to a file under
//! the recorded repository's `work/` and removes it at the next start; a note beside it says what is
//! weaker than it should be (Redirection Guard off). `work/` is the elevated service's: at start it
//! holds `<root>` and `work/` open ([`hold_work`]) and makes `work/` admin-only
//! (`make_tree_admin_only`), so the user's unelevated processes read it but plant nothing in it.

use std::io;
use std::path::{Path, PathBuf};

/// The file in the install folder that holds the repository root.
pub const ROOT_FILE: &str = "repo-root";

/// The file in the install folder that holds the service's database settings (`DATABASE_URL` and
/// `NEWS_DB_SCHEMA`, as `.env` lines), readable only by administrators.
pub const DB_FILE: &str = "database.env";

/// The exit code the service stops with after an error (a service-specific code).
pub const ERROR_EXIT_CODE: u32 = 1;

/// The exit code the service stops with when it refuses to start because it cannot hold the
/// repository folder and its `work/` open, one of them (or a folder above them) is a link, or it
/// cannot make `work/` admin-only and free of links (`secure_work`). Then nothing is written under
/// the root, not even the last error.
pub const LINK_EXIT_CODE: u32 = 76;

/// The repository root recorded in the install folder `dir`, if any.
pub fn root_in(dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(dir.join(ROOT_FILE)).ok()?;
    Some(PathBuf::from(text.trim())).filter(|p| !p.as_os_str().is_empty())
}

/// The repository root `news service install` recorded beside the installed binary.
pub fn recorded_root() -> Option<PathBuf> {
    root_in(&crate::install_paths().ok()?.dir)
}

/// `<root>/work/service-last-error.txt`.
pub fn last_error_path(root: &Path) -> PathBuf {
    root.join("work").join("service-last-error.txt")
}

/// `<root>/work/service-note.txt`: what the running service wants seen, beside the last error.
pub fn note_path(root: &Path) -> PathBuf {
    root.join("work").join("service-note.txt")
}

/// Create `path` afresh for writing: whatever has its name is removed first and the file is created
/// with `create_new`, which on Windows opens with `FILE_FLAG_OPEN_REPARSE_POINT`, so a symbolic or hard
/// link under that name is unlinked, never written through, and one planted in between makes the
/// create fail. It protects the file only: the folders above it must be ones no one else can change.
pub fn create_fresh(path: &Path) -> io::Result<std::fs::File> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// Record why the service stopped, with passwords replaced by `***` ([`redact_urls`]), through
/// [`create_fresh`]. The folders above it are safe only while the service holds `<root>` and `work/`
/// and `work/` is admin-only ([`hold_work`]); when it refuses to start it writes nothing.
pub fn write_last_error(root: &Path, message: &str) -> io::Result<()> {
    write_beside(&last_error_path(root), message)
}

/// Record a note for `news service status` and Board, the way [`write_last_error`] does.
pub fn write_note(root: &Path, message: &str) -> io::Result<()> {
    write_beside(&note_path(root), message)
}

fn write_beside(path: &Path, message: &str) -> io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    create_fresh(path)?.write_all(redact_urls(message).as_bytes())
}

/// Forget the last error (at start, so a stale message never outlives a good run).
pub fn clear_last_error(root: &Path) {
    let _ = std::fs::remove_file(last_error_path(root));
}

/// Forget the note (at start, before the service decides whether it needs one).
pub fn clear_note(root: &Path) {
    let _ = std::fs::remove_file(note_path(root));
}

/// The most of the file that is read: the service writes one message, and anyone who could write
/// `work/` (before it was made admin-only) could put anything there.
const LAST_ERROR_MAX: u64 = 4096;

/// The recorded message, when there is one: its first 4 KiB, without control characters other than
/// newlines and tabs, so a planted file cannot flood or garble Board's banner.
pub fn read_last_error(root: &Path) -> Option<String> {
    read_bounded(&last_error_path(root))
}

/// The service's note, read as [`read_last_error`] reads the last error.
pub fn read_note(root: &Path) -> Option<String> {
    read_bounded(&note_path(root))
}

/// A regular file's first 4 KiB as text. It is opened without following a link
/// (`FILE_FLAG_OPEN_REPARSE_POINT`), and anything but a regular file is not read.
pub fn read_bounded(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = open.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || is_link(&meta) {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(LAST_ERROR_MAX).read_to_end(&mut bytes).ok()?;
    let text: String = String::from_utf8_lossy(&bytes)
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

/// A regular file's whole contents, opened without following a link (`FILE_FLAG_OPEN_REPARSE_POINT`);
/// `None` when there is no such file. A link (symbolic link, junction, any reparse point) or anything
/// but a regular file is refused, never read through. For the vault's files.
pub fn read_no_link(path: &Path) -> io::Result<Option<Vec<u8>>> {
    use std::io::Read;
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    #[cfg(not(windows))]
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => return Err(link_refused(path)),
        _ => {}
    }
    let mut file = match open.open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if is_link(&meta) || !meta.is_file() {
        return Err(link_refused(path));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

/// Whether `meta` (read without following links) is a reparse point: a symbolic link, a junction or
/// any other kind.
pub fn is_link(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// `<root>` and `<root>\work`, held open for as long as the service runs (drop it to let go).
#[derive(Debug)]
pub struct HeldWork {
    _folders: [std::fs::File; 2],
}

/// Open `<root>` and `<root>\work` (creating `work`) without following links, and hold them: while the
/// value lives neither can be renamed, deleted or swapped for a link (the handles do not share delete
/// access, and Windows refuses to rename a folder above an open one). Refuses when either, or any
/// folder above `<root>`, is a link, since the service's writes would then land elsewhere. The check
/// above `<root>` is repeated on the open handles (`final_path`), so a link swapped in above between
/// the check and the open is caught too.
pub fn hold_work(root: &Path) -> io::Result<HeldWork> {
    for above in root.ancestors().skip(1) {
        if is_link(&std::fs::symlink_metadata(above)?) {
            return Err(link_refused(above));
        }
    }
    let root_dir = open_folder(root)?;
    let work = root.join("work");
    match std::fs::create_dir(&work) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let held = HeldWork {
        _folders: [root_dir, open_folder(&work)?],
    };
    #[cfg(windows)]
    for (folder, path) in held._folders.iter().zip([root, work.as_path()]) {
        let (want, got) = (std::path::absolute(path)?, crate::final_path(folder)?);
        let key = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
        if key(&want) != key(&got) {
            return Err(io::Error::other(format!(
                "{} is really {}: a folder above it is a link; make them real folders",
                path.display(),
                got.display()
            )));
        }
    }
    Ok(held)
}

/// A folder opened as itself (never a link's target), sharing read and write but not delete.
pub(crate) fn open_folder(path: &Path) -> io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_SHARE_READ_WRITE: u32 = 0x1 | 0x2;
        open.custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ_WRITE);
    }
    #[cfg(not(windows))]
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(link_refused(path));
    }
    let folder = open.open(path)?;
    let meta = folder.metadata()?;
    if is_link(&meta) {
        return Err(link_refused(path));
    }
    if !meta.is_dir() {
        return Err(io::Error::other(format!(
            "{} is not a folder",
            path.display()
        )));
    }
    Ok(folder)
}

fn link_refused(path: &Path) -> io::Error {
    io::Error::other(format!(
        "{} is a link (a symbolic link or junction): replace it with a real folder",
        path.display()
    ))
}

/// [`crate::explain_exit_code`], except that the service's own error code shows the message it
/// recorded under `root`.
pub fn explain_service_exit(code: u32, root: Option<&Path>) -> String {
    root.filter(|_| code == ERROR_EXIT_CODE)
        .and_then(read_last_error)
        .unwrap_or_else(|| crate::explain_exit_code(code))
}

/// `scheme://user:password@host` becomes `scheme://user:***@host`, and `scheme://token@host` becomes
/// `scheme://***@host`, for every URL in `s`; the value of every parameter whose name contains
/// `pass`, `pwd`, `key`, `token`, `secret`, `sig` or `userid` (a URL query or a connection string,
/// any case, spaces allowed around `=`: `password=`, FRED's `api_key=`, BLS's `registrationkey=`,
/// BEA's `UserID=`) becomes `***` (ADR 0019 §9.6). The userinfo
/// runs to the last `@` before white space, so a password holding `/`, `?`, `#` or `@` is still
/// hidden (and so is a path with an `@` in it).
pub fn redact_urls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        let end = tail.find(char::is_whitespace).unwrap_or(tail.len());
        match tail[..end].rfind('@') {
            Some(at) => {
                let user = &tail[..at];
                match user.find(':') {
                    Some(colon) => {
                        out.push_str(&user[..colon]);
                        out.push_str(":***");
                    }
                    None => out.push_str("***"),
                }
                rest = &tail[at..];
            }
            None => rest = tail,
        }
    }
    out.push_str(rest);
    redact_password_params(&out)
}

/// Every `name=value` whose name contains one of `KEYS` (`password=`, `api_key=`, with spaces around
/// `=`) becomes `name=***`; the value ends at `&`, `;` or white space, or at its closing quote when
/// quoted (a quote escaped with `\` or doubled does not close it).
fn redact_password_params(s: &str) -> String {
    const KEYS: [&[u8]; 7] = [
        b"pass", b"pwd", b"key", b"token", b"secret", b"sig", b"userid",
    ];
    // The rest of the name after a key word (`api_key_v2`, `signature`).
    let name = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.');
    // ASCII lower-casing keeps every byte offset; every offset cut at below follows an ASCII byte.
    let lower = s.to_ascii_lowercase();
    let b = lower.as_bytes();
    let blank = |i: usize| b.get(i).is_some_and(|c| matches!(c, b' ' | b'\t'));
    let mut out = String::with_capacity(s.len());
    let (mut pos, mut i) = (0, 0);
    while i < b.len() {
        let Some(key) = KEYS.iter().find(|k| b[i..].starts_with(k)) else {
            i += 1;
            continue;
        };
        let mut j = i + key.len();
        while b.get(j).is_some_and(|&c| name(c)) {
            j += 1;
        }
        while blank(j) {
            j += 1;
        }
        if b.get(j) != Some(&b'=') {
            i = j;
            continue;
        }
        j += 1;
        while blank(j) {
            j += 1;
        }
        out.push_str(&s[pos..j]);
        out.push_str("***");
        pos = j + value_len(&b[j..]);
        i = pos;
    }
    out.push_str(&s[pos..]);
    out
}

/// The length in bytes of the value at the start of `v`.
fn value_len(v: &[u8]) -> usize {
    match v.first() {
        Some(&q @ (b'\'' | b'"')) => {
            let mut k = 1;
            while k < v.len() {
                match v[k] {
                    b'\\' => k += 2,
                    c if c == q && v.get(k + 1) == Some(&q) => k += 2,
                    c if c == q => return k + 1,
                    _ => k += 1,
                }
            }
            v.len()
        }
        _ => v
            .iter()
            .position(|&c| c == b'&' || c == b';' || c.is_ascii_whitespace())
            .unwrap_or(v.len()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn passwords_in_urls_are_redacted() {
        assert_eq!(
            redact_urls("cannot reach postgres://news:hunter2@localhost:5433/news (refused)"),
            "cannot reach postgres://news:***@localhost:5433/news (refused)"
        );
        // The userinfo runs to the last `@` before white space: a token alone is hidden, and so is a
        // password holding `/`, `?` or `#`; a path with an `@` is hidden too, which is the safe side.
        assert_eq!(
            redact_urls("see https://example.com/a@b"),
            "see https://***@b"
        );
        assert_eq!(redact_urls("postgres://u@h/d"), "postgres://***@h/d");
        assert_eq!(
            redact_urls("https://ghp_token@github.com/x.git and postgres://n:p/w?x#y@h:5433/d"),
            "https://***@github.com/x.git and postgres://n:***@h:5433/d"
        );
        assert_eq!(
            redact_urls("postgres://n:p@w@h/d end"),
            "postgres://n:***@h/d end"
        );
        assert_eq!(redact_urls("no url"), "no url");
    }

    #[test]
    fn password_parameters_are_redacted() {
        assert_eq!(
            redact_urls("postgres://user:pw@host/db?password=x"),
            "postgres://user:***@host/db?password=***"
        );
        assert_eq!(
            redact_urls("postgres://host/db?sslmode=disable&password=s3cr3t&user=news (refused)"),
            "postgres://host/db?sslmode=disable&password=***&user=news (refused)"
        );
        assert_eq!(
            redact_urls("host=h user=news PASSWORD=hunter2 dbname=news"),
            "host=h user=news PASSWORD=*** dbname=news"
        );
        assert_eq!(
            redact_urls("Server=h;Password=a+b;Database=news"),
            "Server=h;Password=***;Database=news"
        );
        assert_eq!(
            redact_urls(r#"password='two words' host=h and db_password="q;r" end"#),
            "password=*** host=h and db_password=*** end"
        );
        assert_eq!(redact_urls("password="), "password=***");
        assert_eq!(redact_urls("password='unclosed x"), "password=***");
        assert_eq!(
            redact_urls("the password is wrong"),
            "the password is wrong"
        );
        // Spaces around `=`, `pwd=` and `passwd=`, and quotes escaped or doubled inside the value.
        assert_eq!(
            redact_urls("host=h password = hunter2 user=n PWD=a;Passwd =b c"),
            "host=h password = *** user=n PWD=***;Passwd =*** c"
        );
        assert_eq!(
            redact_urls(r#"password='it''s here' next password="a\"b c" end"#),
            "password=*** next password=*** end"
        );
        // A name that only contains `pass` is masked too: the safe side.
        assert_eq!(redact_urls("pwd: x, passwords=y"), "pwd: x, passwords=***");
        assert_eq!(redact_urls("é password=ü€ é"), "é password=*** é");
    }

    #[test]
    fn source_keys_and_tokens_in_urls_are_redacted() {
        // Each keyed source's real parameter (ADR 0019 §9.6), in any case and position.
        let s = "SENTINEL-9b1";
        for (url, kept) in [
            (
                format!("https://api.stlouisfed.org/fred/series?series_id=CPI&api_key={s}"),
                "series_id=CPI&api_key=***",
            ),
            (
                format!("https://api.bls.gov/publicAPI/v2/x?registrationkey={s}&a=1"),
                "registrationkey=***&a=1",
            ),
            (
                format!("https://apps.bea.gov/api/data/?UserID={s}&method=GetData"),
                "UserID=***&method=GetData",
            ),
            (
                format!("https://api.openalex.org/works?filter=x&api_key={s}"),
                "filter=x&api_key=***",
            ),
            (format!("https://h/x?access_token={s}"), "access_token=***"),
            (
                format!("https://h/x?client_secret={s}"),
                "client_secret=***",
            ),
            (
                format!("https://h/x?signature={s}&sig={s}"),
                "signature=***&sig=***",
            ),
            (format!("https://h/x?API_KEY_V2 = {s}"), "API_KEY_V2 = ***"),
        ] {
            let out = redact_urls(&format!("GET {url} failed"));
            assert!(!out.contains(s), "{out}");
            assert!(out.contains(kept), "{out}");
        }
        // Names without a key word, and key words without `=`, are left alone.
        let plain = "https://h/x?series_id=CPI&mode=1 the key is";
        assert_eq!(redact_urls(plain), plain);
    }

    #[test]
    fn the_last_error_is_read_bounded_and_without_control_characters() {
        let root = std::env::temp_dir().join(format!("news-win-planted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("work")).unwrap();
        let planted = format!(
            "bad\u{1b}[2J\u{7}\r\nline two\tok {}",
            "\u{e9}".repeat(4000)
        );
        std::fs::write(last_error_path(&root), planted).unwrap();
        let shown = read_last_error(&root).unwrap();
        assert!(shown.starts_with("bad[2J\nline two\tok "), "{shown:?}");
        assert!(shown.len() <= 4096, "{}", shown.len());
        assert!(
            !shown
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_last_error_replaces_a_planted_link_instead_of_writing_through_it() {
        let root = std::env::temp_dir().join(format!("news-win-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("work")).unwrap();
        let victim = root.join("victim.txt");
        std::fs::write(&victim, "keep").unwrap();
        // A hard link needs no privilege, so every machine can run this.
        std::fs::hard_link(&victim, last_error_path(&root)).unwrap();
        write_last_error(&root, "stopped").unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        assert_eq!(read_last_error(&root).as_deref(), Some("stopped"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_startup_error_reaches_the_banner_text() {
        let root = std::env::temp_dir().join(format!("news-win-last-error-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let other = crate::explain_exit_code(ERROR_EXIT_CODE);

        assert_eq!(explain_service_exit(ERROR_EXIT_CODE, Some(&root)), other);
        write_last_error(
            &root,
            "cannot connect to postgres://news:hunter2@h:5433/news",
        )
        .unwrap();
        let shown = explain_service_exit(ERROR_EXIT_CODE, Some(&root));
        assert_eq!(shown, "cannot connect to postgres://news:***@h:5433/news");
        // Another code (a log-on failure) is not explained by a stale file.
        assert_eq!(
            explain_service_exit(1069, Some(&root)),
            crate::explain_exit_code(1069)
        );
        assert_eq!(explain_service_exit(ERROR_EXIT_CODE, None), other);

        clear_last_error(&root);
        assert_eq!(read_last_error(&root), None);

        std::fs::write(root.join(ROOT_FILE), format!("  {}\r\n", root.display())).unwrap();
        assert_eq!(root_in(&root), Some(root.clone()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
