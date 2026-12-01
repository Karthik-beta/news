//! The egui Board's entry points during the WinUI Board's coexistence and at switch-over (ADR 0019 §12).
//!
//! Coexistence: the first time the pinned, packaged Board connects, the all-users "News Board" shortcut
//! is renamed "News Board (old)", so Start never shows two identical entries.
//!
//! Switch-over: the service that carries [`SWITCHED_OVER`] removes, once, the HKCU `Run` value
//! `NewsBoard` (only when it starts the installed `news.exe` with `board`), the all-users shortcut under
//! either name, and this user's `News Board.lnk` when it targets the installed `news.exe` with `board`,
//! then records a marker in the admin-only install folder. The service does this, not Board: a packaged
//! app's writes to HKCU and AppData are virtualised into its own store. A shortcut is touched only when
//! it is a regular file (no symbolic link, junction or other reparse point).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// `true` from the switch-over PR on: the release built from it is the switch-over release, and the
/// service it installs cleans up at its first start. Decision (1 Dec 2026, Karthik can overrule): a
/// release gate, not a Standing key, so it needs no database, nothing that can write PostgreSQL can
/// trigger it, and it runs only once Karthik has installed the switch-over `news.exe`.
pub const SWITCHED_OVER: bool = false;

/// Recorded in the install folder once the switch-over cleanup has run.
pub const MARKER: &str = "board-switched-over";

/// The old Board's shortcut (`news_win::SHORTCUT_NAME`, which exists on Windows only).
pub const SHORTCUT_NAME: &str = "News Board.lnk";

/// The all-users shortcut's name during coexistence.
pub const OLD_SHORTCUT: &str = "News Board (old).lnk";

/// No shortcut News wrote is anywhere near this size; anything larger is not read.
const LNK_MAX: u64 = 64 * 1024;

/// What the cleanup touches outside the file system, so tests never touch the real registry.
pub trait Machine {
    /// The HKCU `Run` value `NewsBoard`, if any.
    fn run_value(&self) -> io::Result<Option<String>>;
    fn delete_run_value(&self) -> io::Result<()>;
    /// Write the marker (admin-only) at `path`.
    fn record(&self, path: &Path) -> io::Result<()>;
}

/// The real machine: this user's HKCU and the admin-only install folder.
pub struct Win;

impl Machine for Win {
    fn run_value(&self) -> io::Result<Option<String>> {
        news_win::logon_entry()
    }
    fn delete_run_value(&self) -> io::Result<()> {
        news_win::set_logon_entry(None)
    }
    fn record(&self, path: &Path) -> io::Result<()> {
        news_win::write_admin_private(path, b"")
    }
}

/// Where the old Board's entries live.
#[derive(Debug, Clone)]
pub struct Places {
    /// The admin-only install folder (the marker goes here).
    pub install_dir: PathBuf,
    /// The installed `news.exe`.
    pub exe: PathBuf,
    /// The all-users Start menu's Programs folder.
    pub common_programs: PathBuf,
    /// This user's Start menu Programs folder.
    pub user_programs: PathBuf,
}

impl Places {
    fn installed() -> io::Result<Self> {
        let install = news_win::install_paths()?;
        let [common_programs, user_programs] = news_win::start_menu_programs()?;
        Ok(Self {
            install_dir: install.dir,
            exe: install.exe,
            common_programs,
            user_programs,
        })
    }
}

/// At the service's start: the switch-over cleanup, when this release carries it. Returns what to log.
pub fn at_start() -> Vec<String> {
    if !SWITCHED_OVER || !cfg!(windows) {
        return Vec::new();
    }
    match Places::installed() {
        Ok(p) => switch_over(&p, &Win),
        Err(e) => vec![format!(
            "board switch-over: cannot find the install or Start menu folders ({e}); it runs again at the next start"
        )],
    }
}

/// When the packaged Board has connected: rename the all-users shortcut, once per service run.
pub fn on_packaged_board() -> Option<String> {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return None;
    }
    let [common, _] = news_win::start_menu_programs().ok()?;
    rename_old(&common)
}

/// Coexistence: `News Board.lnk` becomes `News Board (old).lnk` in `common`, when it is a regular file.
pub fn rename_old(common: &Path) -> Option<String> {
    let from = common.join(SHORTCUT_NAME);
    match regular(&from) {
        Ok(false) => None,
        Ok(true) => Some(match std::fs::rename(&from, common.join(OLD_SHORTCUT)) {
            Ok(()) => "the old Board's Start menu shortcut is now \"News Board (old)\"".to_owned(),
            Err(e) => format!("cannot rename {}: {e}", from.display()),
        }),
        Err(e) => Some(format!("left {}: {e}", from.display())),
    }
}

/// Switch-over: remove the old Board's log-on entry and shortcuts, once (see the module docs). The
/// marker is written only when nothing failed, so a failure is tried again at the next start.
pub fn switch_over(p: &Places, m: &dyn Machine) -> Vec<String> {
    let marker = p.install_dir.join(MARKER);
    if std::fs::symlink_metadata(&marker).is_ok() {
        return Vec::new();
    }
    let mut said = Vec::new();
    let mut ok = true;
    match m.run_value() {
        Ok(Some(cmd)) if starts_board(&cmd, &p.exe) => match m.delete_run_value() {
            Ok(()) => {
                said.push("removed the old Board's log-on entry (HKCU Run NewsBoard)".to_owned())
            }
            Err(e) => {
                ok = false;
                said.push(format!("cannot remove HKCU Run NewsBoard: {e}"));
            }
        },
        Ok(Some(_)) => said.push(
            "left HKCU Run NewsBoard: it does not start the installed news.exe with board"
                .to_owned(),
        ),
        Ok(None) => {}
        Err(e) => {
            ok = false;
            said.push(format!("cannot read HKCU Run NewsBoard: {e}"));
        }
    }
    for name in [SHORTCUT_NAME, OLD_SHORTCUT] {
        ok &= remove_if(&p.common_programs.join(name), |_| true, &mut said);
    }
    let exe = p.exe.clone();
    ok &= remove_if(
        &p.user_programs.join(SHORTCUT_NAME),
        move |bytes| lnk_target(bytes).is_some_and(|(t, a)| starts_board_parts(&t, &a, &exe)),
        &mut said,
    );
    if ok {
        match m.record(&marker) {
            Ok(()) => said.push("board switch-over cleanup done".to_owned()),
            Err(e) => said.push(format!(
                "cannot record that the board switch-over cleanup is done ({e}); it runs again at the next start"
            )),
        }
    }
    said
}

/// Remove `path` when it is a regular file whose bytes pass `ours`; false when that failed.
fn remove_if(path: &Path, ours: impl Fn(&[u8]) -> bool, said: &mut Vec<String>) -> bool {
    match regular(path) {
        Ok(false) => true,
        Err(e) => {
            said.push(format!("left {}: {e}", path.display()));
            true
        }
        Ok(true) => match news_win::read_no_link(path) {
            Ok(Some(b)) if ours(&b) => match std::fs::remove_file(path) {
                Ok(()) => {
                    said.push(format!("removed {}", path.display()));
                    true
                }
                Err(e) => {
                    said.push(format!("cannot remove {}: {e}", path.display()));
                    false
                }
            },
            Ok(Some(_)) => {
                said.push(format!(
                    "left {}: it does not start the installed news.exe with board",
                    path.display()
                ));
                true
            }
            Ok(None) => true,
            Err(e) => {
                said.push(format!("left {}: {e}", path.display()));
                true
            }
        },
    }
}

/// Whether `path` is a small regular file (false when there is nothing there). A link of any kind, a
/// folder or an oversized file is an error: left alone, and said why.
fn regular(path: &Path) -> io::Result<bool> {
    let m = match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        r => r?,
    };
    if news_win::is_link(&m) || !m.is_file() {
        return Err(io::Error::other("not a regular file (a link or a folder)"));
    }
    if m.len() > LNK_MAX {
        return Err(io::Error::other("too large to be a shortcut News wrote"));
    }
    Ok(true)
}

/// Whether a `Run` command line starts `exe` with `board` as its first argument.
pub fn starts_board(cmd: &str, exe: &Path) -> bool {
    let cmd = cmd.trim();
    let (path, rest) = match cmd.strip_prefix('"') {
        Some(r) => match r.split_once('"') {
            Some(x) => x,
            None => return false,
        },
        None => cmd.split_once(' ').unwrap_or((cmd, "")),
    };
    starts_board_parts(path, rest, exe)
}

fn starts_board_parts(target: &str, args: &str, exe: &Path) -> bool {
    target.eq_ignore_ascii_case(&exe.to_string_lossy())
        && args.split_whitespace().next() == Some("board")
}

/// The shell link class id, `00021401-0000-0000-C000-000000000046`, as stored.
const LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

/// A shell link's local target path and arguments ([MS-SHLLINK]), read in Rust rather than through the
/// shell, since the per-user folder is the user's to write and this process is elevated. Only a target
/// recorded in `LinkInfo` as a local path counts; anything else (no `LinkInfo`, a network path, a
/// non-ASCII ANSI path, a truncated or malformed file) is `None`.
pub fn lnk_target(b: &[u8]) -> Option<(String, String)> {
    if le32(b, 0)? != 0x4C || b.get(4..20)? != LINK_CLSID {
        return None;
    }
    let flags = le32(b, 20)?;
    let mut at = 0x4Cusize;
    if flags & 0x1 != 0 {
        at += 2 + usize::from(le16(b, at)?); // LinkTargetIDList
    }
    if flags & 0x2 == 0 {
        return None;
    }
    let info = b.get(at..at.checked_add(le32(b, at)? as usize)?)?;
    at += info.len();
    let target = link_info_path(info)?;
    let unicode = flags & 0x80 != 0;
    let mut args = String::new();
    // StringData in order: name, relative path, working directory, arguments.
    for bit in [0x4, 0x8, 0x10, 0x20] {
        if flags & bit == 0 {
            continue;
        }
        let n = usize::from(le16(b, at)?) * if unicode { 2 } else { 1 };
        let s = b.get(at + 2..at + 2 + n)?;
        at += 2 + n;
        if bit == 0x20 {
            args = if unicode { utf16(s)? } else { ascii(s)? };
        }
    }
    Some((target, args))
}

/// `LocalBasePath` + `CommonPathSuffix` from a `LinkInfo` structure.
fn link_info_path(info: &[u8]) -> Option<String> {
    let header = le32(info, 4)?;
    if le32(info, 8)? & 0x1 == 0 {
        return None; // no local base path
    }
    let field = |o: usize| le32(info, o).map(|v| v as usize);
    if header >= 0x24 {
        Some(utf16z(info, field(28)?)? + &utf16z(info, field(32)?)?)
    } else {
        Some(asciiz(info, field(16)?)? + &asciiz(info, field(24)?)?)
    }
}

fn le16(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn le32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn ascii(s: &[u8]) -> Option<String> {
    s.is_ascii()
        .then(|| String::from_utf8_lossy(s).into_owned())
}

fn utf16(s: &[u8]) -> Option<String> {
    let units: Vec<u16> = s
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16(&units).ok()
}

fn asciiz(b: &[u8], o: usize) -> Option<String> {
    let s = b.get(o..)?;
    ascii(&s[..s.iter().position(|&c| c == 0)?])
}

fn utf16z(b: &[u8], o: usize) -> Option<String> {
    let s = b.get(o..)?;
    let end = s.as_chunks::<2>().0.iter().position(|c| *c == [0, 0])?;
    utf16(&s[..end * 2])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const EXE: &str = r"C:\Program Files\News\news.exe";

    /// A shell link as WScript.Shell writes one: an empty ID list, an ANSI `LinkInfo`, then a relative
    /// path and the arguments in UTF-16.
    fn lnk(target: &str, args: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[4..20].copy_from_slice(&LINK_CLSID);
        b[20..24].copy_from_slice(&(0x1u32 | 0x2 | 0x8 | 0x20 | 0x80).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&[0, 0]); // the ID list's terminator
        // LinkInfo: a 0x1C-byte header, then the path and an empty suffix.
        let path_at = 0x1Cu32;
        let suffix_at = path_at + target.len() as u32 + 1;
        let size = suffix_at + 1;
        for v in [size, 0x1C, 1, 0, path_at, 0, suffix_at] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(target.as_bytes());
        b.extend_from_slice(&[0, 0]);
        for s in [r"..\..\news.exe", args] {
            b.extend_from_slice(&(s.encode_utf16().count() as u16).to_le_bytes());
            b.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        }
        b.extend_from_slice(&[0, 0, 0, 0]); // the extra data's terminal block
        b
    }

    #[test]
    fn a_shortcut_reads_back_as_its_target_and_arguments() {
        let b = lnk(EXE, "board --minimized");
        assert_eq!(
            lnk_target(&b),
            Some((EXE.to_owned(), "board --minimized".to_owned()))
        );
    }

    #[test]
    fn a_truncated_or_altered_shortcut_never_panics_and_never_matches() {
        let b = lnk(EXE, "board");
        for n in 0..b.len() - 4 {
            // Every cut before the end of the arguments loses part of what is read.
            assert_eq!(lnk_target(&b[..n]), None, "cut at {n}");
        }
        let mut no_info = b.clone();
        no_info[20] &= !0x2;
        assert_eq!(lnk_target(&no_info), None);
        let mut not_lnk = b.clone();
        not_lnk[4] ^= 1;
        assert_eq!(lnk_target(&not_lnk), None);
        let mut huge = b;
        huge[0x4C + 4..0x4C + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(lnk_target(&huge), None);
    }

    #[test]
    fn only_the_installed_exe_with_board_counts() {
        let exe = Path::new(EXE);
        assert!(starts_board(&format!("\"{EXE}\" board --minimized"), exe));
        assert!(starts_board(
            &format!("\"{}\" board", EXE.to_uppercase()),
            exe
        ));
        assert!(starts_board(
            r"C:\News\news.exe board",
            Path::new(r"C:\News\news.exe")
        ));
        for other in [
            format!("\"{EXE}\" ingest"),
            format!("\"{EXE}\""),
            format!("\"{EXE} board"),
            r#""C:\Users\k\news.exe" board"#.to_owned(),
            format!("\"{EXE}.bak\" board"),
            "board".to_owned(),
            String::new(),
        ] {
            assert!(!starts_board(&other, exe), "{other}");
        }
    }

    struct Fake {
        run: RefCell<Option<String>>,
        fail_delete: bool,
        recorded: RefCell<Vec<PathBuf>>,
    }

    impl Fake {
        fn new(run: Option<&str>) -> Self {
            Fake {
                run: RefCell::new(run.map(str::to_owned)),
                fail_delete: false,
                recorded: RefCell::new(Vec::new()),
            }
        }
    }

    impl Machine for Fake {
        fn run_value(&self) -> io::Result<Option<String>> {
            Ok(self.run.borrow().clone())
        }
        fn delete_run_value(&self) -> io::Result<()> {
            if self.fail_delete {
                return Err(io::Error::other("denied"));
            }
            *self.run.borrow_mut() = None;
            Ok(())
        }
        fn record(&self, path: &Path) -> io::Result<()> {
            std::fs::write(path, b"")?;
            self.recorded.borrow_mut().push(path.to_path_buf());
            Ok(())
        }
    }

    /// A fresh folder for one test (no tempfile dependency for this).
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("news-switchover-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn places(dir: &Path) -> Places {
        let p = Places {
            install_dir: dir.join("News"),
            exe: PathBuf::from(EXE),
            common_programs: dir.join("common"),
            user_programs: dir.join("user"),
        };
        for d in [&p.install_dir, &p.common_programs, &p.user_programs] {
            std::fs::create_dir_all(d).unwrap();
        }
        p
    }

    #[test]
    fn switch_over_removes_only_the_old_boards_entries_once() {
        let dir = scratch("a");
        let p = places(dir.as_path());
        let common = p.common_programs.join(SHORTCUT_NAME);
        let old = p.common_programs.join(OLD_SHORTCUT);
        let mine = p.user_programs.join(SHORTCUT_NAME);
        let other = p.user_programs.join("Other.lnk");
        std::fs::write(&common, b"anything").unwrap();
        std::fs::write(&old, b"anything").unwrap();
        std::fs::write(&mine, lnk(EXE, "board")).unwrap();
        std::fs::write(&other, lnk(EXE, "board")).unwrap();
        let m = Fake::new(Some(&format!("\"{EXE}\" board --minimized")));

        let said = switch_over(&p, &m);
        assert!(
            !common.exists() && !old.exists() && !mine.exists(),
            "{said:?}"
        );
        assert!(other.exists(), "only News Board.lnk is looked at");
        assert_eq!(*m.run.borrow(), None);
        assert_eq!(*m.recorded.borrow(), vec![p.install_dir.join(MARKER)]);

        // Once: with the marker there, nothing is looked at again.
        std::fs::write(&common, b"anything").unwrap();
        *m.run.borrow_mut() = Some(format!("\"{EXE}\" board"));
        assert!(switch_over(&p, &m).is_empty());
        assert!(common.exists());
        assert!(m.run.borrow().is_some());
    }

    #[test]
    fn switch_over_leaves_what_is_not_the_old_board() {
        let dir = scratch("b");
        let p = places(dir.as_path());
        let mine = p.user_programs.join(SHORTCUT_NAME);
        std::fs::write(&mine, lnk(r"C:\Users\k\dev\news.exe", "board")).unwrap();
        let m = Fake::new(Some(r#""C:\Users\k\dev\news.exe" board"#));
        let said = switch_over(&p, &m);
        assert!(mine.exists(), "{said:?}");
        assert!(m.run.borrow().is_some());
        assert_eq!(m.recorded.borrow().len(), 1, "left alone is still done");
    }

    #[test]
    fn a_failure_is_tried_again_at_the_next_start() {
        let dir = scratch("c");
        let p = places(dir.as_path());
        let mut m = Fake::new(Some(&format!("\"{EXE}\" board")));
        m.fail_delete = true;
        let said = switch_over(&p, &m);
        assert!(m.recorded.borrow().is_empty(), "{said:?}");
        m.fail_delete = false;
        switch_over(&p, &m);
        assert_eq!(m.recorded.borrow().len(), 1);
    }

    #[test]
    fn a_folder_or_link_named_like_the_shortcut_is_left_alone() {
        let dir = scratch("d");
        let p = places(dir.as_path());
        std::fs::create_dir(p.common_programs.join(SHORTCUT_NAME)).unwrap();
        #[cfg(unix)]
        {
            let target = dir.as_path().join("target.lnk");
            std::fs::write(&target, b"x").unwrap();
            std::os::unix::fs::symlink(&target, p.common_programs.join(OLD_SHORTCUT)).unwrap();
            assert!(rename_old(&p.common_programs).unwrap().starts_with("left"));
        }
        let m = Fake::new(None);
        let said = switch_over(&p, &m);
        assert!(p.common_programs.join(SHORTCUT_NAME).is_dir(), "{said:?}");
        #[cfg(unix)]
        assert!(dir.as_path().join("target.lnk").exists());
    }

    #[test]
    fn coexistence_renames_the_all_users_shortcut() {
        let dir = scratch("e");
        let p = places(dir.as_path());
        assert_eq!(rename_old(&p.common_programs), None);
        std::fs::write(p.common_programs.join(SHORTCUT_NAME), b"x").unwrap();
        assert!(rename_old(&p.common_programs).is_some());
        assert!(p.common_programs.join(OLD_SHORTCUT).is_file());
        assert!(!p.common_programs.join(SHORTCUT_NAME).exists());
    }

    /// The parser against a link Windows itself wrote (WScript.Shell, as `news service install` did).
    #[cfg(windows)]
    #[test]
    fn a_link_windows_wrote_reads_back() {
        let dir = scratch("f");
        let lnk = dir.as_path().join("t.lnk");
        let exe = std::env::current_exe().unwrap();
        let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:NEWS_LNK); \
            $s.TargetPath = $env:NEWS_EXE; $s.Arguments = 'board --minimized'; $s.Save()";
        let ok = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("NEWS_LNK", &lnk)
            .env("NEWS_EXE", &exe)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let (target, args) = lnk_target(&std::fs::read(&lnk).unwrap()).unwrap();
        assert!(
            target.eq_ignore_ascii_case(&exe.to_string_lossy()),
            "{target}"
        );
        assert_eq!(args, "board --minimized");
    }
}
