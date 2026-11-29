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

/// Record why the service stopped, with any password in a URL replaced by `***`.
pub fn write_last_error(root: &Path, message: &str) -> std::io::Result<()> {
    let path = last_error_path(root);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, redact_urls(message))
}

/// Forget the last error (at start, so a stale message never outlives a good run).
pub fn clear_last_error(root: &Path) {
    let _ = std::fs::remove_file(last_error_path(root));
}

/// The recorded message, when there is one.
pub fn read_last_error(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(last_error_path(root)).ok()?;
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

/// [`crate::explain_exit_code`], except that the service's own error code shows the message it
/// recorded under `root`.
pub fn explain_service_exit(code: u32, root: Option<&Path>) -> String {
    root.filter(|_| code == ERROR_EXIT_CODE)
        .and_then(read_last_error)
        .unwrap_or_else(|| crate::explain_exit_code(code))
}

/// `scheme://user:password@host` becomes `scheme://user:***@host`, for every URL in `s`.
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
