//! Why the service last stopped with an error, for Board's offline banner and `news service status`.
//! The SCM keeps only an exit code, so the service writes the message to a file under the recorded
//! repository's `work/` (its account can write there; the install folder is admin-only) and removes
//! it at the next start.

use std::path::{Path, PathBuf};

/// The file in the install folder that holds the repository root.
pub const ROOT_FILE: &str = "repo-root";

/// The exit code the service stops with after an error (a service-specific code).
pub const ERROR_EXIT_CODE: u32 = 1;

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

/// Record why the service stopped, with passwords replaced by `***` ([`redact_urls`]).
///
/// The service runs elevated and `work/` is writable by the user's unelevated processes, so the file is
/// removed and created afresh, never opened in place: a symbolic or hard link planted under its name is
/// unlinked, not written through, and one planted in between makes the create fail.
pub fn write_last_error(root: &Path, message: &str) -> std::io::Result<()> {
    use std::io::Write;
    let path = last_error_path(root);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?
        .write_all(redact_urls(message).as_bytes())
}

/// Forget the last error (at start, so a stale message never outlives a good run).
pub fn clear_last_error(root: &Path) {
    let _ = std::fs::remove_file(last_error_path(root));
}

/// The most of the file that is read: the service writes one message, and anyone who can write
/// `work/` can put anything there.
const LAST_ERROR_MAX: u64 = 4096;

/// The recorded message, when there is one: its first 4 KiB, without control characters other than
/// newlines and tabs, so a planted file cannot flood or garble Board's banner.
pub fn read_last_error(root: &Path) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(last_error_path(root))
        .ok()?
        .take(LAST_ERROR_MAX)
        .read_to_end(&mut bytes)
        .ok()?;
    let text: String = String::from_utf8_lossy(&bytes)
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

/// [`crate::explain_exit_code`], except that the service's own error code shows the message it
/// recorded under `root`.
pub fn explain_service_exit(code: u32, root: Option<&Path>) -> String {
    root.filter(|_| code == ERROR_EXIT_CODE)
        .and_then(read_last_error)
        .unwrap_or_else(|| crate::explain_exit_code(code))
}

/// `scheme://user:password@host` becomes `scheme://user:***@host`, for every URL in `s`, and every
/// `password=` value (a URL query or a connection string, any case) becomes `***`.
pub fn redact_urls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c == '/' || c.is_whitespace())
            .unwrap_or(tail.len());
        match tail[..end].rfind('@') {
            Some(at) => {
                let user = &tail[..at];
                match user.find(':') {
                    Some(colon) => {
                        out.push_str(&user[..colon]);
                        out.push_str(":***");
                    }
                    None => out.push_str(user),
                }
                rest = &tail[at..];
            }
            None => rest = tail,
        }
    }
    out.push_str(rest);
    redact_password_params(&out)
}

/// Every `...password=value` becomes `...password=***`; the value ends at `&`, `;` or white space, or
/// at its closing quote when quoted.
fn redact_password_params(s: &str) -> String {
    const KEY: &str = "password=";
    // ASCII lower-casing keeps every byte offset.
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut pos = 0;
    while let Some(i) = lower[pos..].find(KEY) {
        let start = pos + i + KEY.len();
        out.push_str(&s[pos..start]);
        out.push_str("***");
        let value = &s[start..];
        let len = match value.chars().next() {
            Some(q @ ('\'' | '"')) => value[1..].find(q).map_or(value.len(), |j| j + 2),
            _ => value
                .find(|c: char| c == '&' || c == ';' || c.is_whitespace())
                .unwrap_or(value.len()),
        };
        pos = start + len;
    }
    out.push_str(&s[pos..]);
    out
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
        assert_eq!(
            redact_urls("see https://example.com/a@b"),
            "see https://example.com/a@b"
        );
        assert_eq!(redact_urls("postgres://u@h/d"), "postgres://u@h/d");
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
