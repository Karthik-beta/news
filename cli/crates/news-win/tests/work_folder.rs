//! The service's `work/`: held open and refused when it is a link (`hold_work`), and admin-only
//! (`make_tree_admin_only`) so a process at the user's unelevated level, which is what a restricted
//! Medium child is, can read it but plant nothing in it, except in a folder opened to it
//! (`allow_user_write`). The access-list tests need an elevated process (CI's Windows job is one,
//! and there they fail rather than skip); unelevated elsewhere they return at once.
#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn fresh(name: &str) -> PathBuf {
    let base = std::path::absolute(env!("CARGO_TARGET_TMPDIR"))
        .unwrap()
        .join(format!("news-win-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

/// A junction at `link` to `target` (no privilege needed).
fn junction(link: &Path, target: &Path) {
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

/// Whether this process is elevated; in CI it must be, so an access-list test never passes by skipping.
fn elevated() -> bool {
    if news_win::is_elevated() {
        return true;
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "ACL tests must run elevated in CI"
    );
    eprintln!("skipped: needs an elevated process");
    false
}

fn refused(root: &Path) -> String {
    news_win::hold_work(root).unwrap_err().to_string()
}

#[test]
fn a_work_folder_or_root_that_is_a_link_is_refused() {
    let base = fresh("links");
    let elsewhere = base.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();

    // `work` is a junction.
    let root = base.join("r1");
    std::fs::create_dir_all(&root).unwrap();
    junction(&root.join("work"), &elsewhere);
    assert!(refused(&root).contains("is a link"), "{}", refused(&root));

    // `work` is a directory symbolic link (Developer Mode or an elevated process can make one).
    let root = base.join("r2");
    std::fs::create_dir_all(&root).unwrap();
    if std::os::windows::fs::symlink_dir(&elsewhere, root.join("work")).is_ok() {
        assert!(refused(&root).contains("is a link"));
    }

    // The root itself, and a folder above it.
    let real = base.join("real");
    std::fs::create_dir_all(real.join("repo").join("work")).unwrap();
    junction(&base.join("r3"), &real.join("repo"));
    assert!(refused(&base.join("r3")).contains("is a link"));
    junction(&base.join("r4"), &real);
    assert!(refused(&base.join("r4").join("repo")).contains("is a link"));

    // Nothing was created through a link.
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn while_held_work_and_the_root_cannot_be_renamed() {
    let base = fresh("held");
    let root = base.join("repo");
    std::fs::create_dir_all(&root).unwrap();
    let held = news_win::hold_work(&root).unwrap();
    assert!(root.join("work").is_dir(), "work is created");
    assert!(std::fs::rename(root.join("work"), root.join("moved")).is_err());
    assert!(std::fs::rename(&root, base.join("moved")).is_err());
    // Files inside are written as usual.
    std::fs::write(root.join("work").join("f.txt"), "x").unwrap();
    drop(held);
    std::fs::rename(root.join("work"), root.join("moved")).unwrap();
    let _ = std::fs::remove_dir_all(&base);
}

/// Run `cmd /c <line>` as a restricted Medium child (Administrators deny-only), the way the service
/// runs its tools; what it printed. (`del` and `rd` do not always fail with a code, so the tests look
/// at the folder afterwards instead.)
fn as_medium(line: &str, cwd: &Path) -> String {
    let root = std::env::var("SystemRoot").unwrap();
    let cmd = Path::new(&root).join("System32").join("cmd.exe");
    let env = news_win::filter_env([("SystemRoot".to_owned(), root.clone())], &[], &[]);
    let args = ["/c".to_owned(), line.to_owned()];
    let out = news_win::run_tool(&cmd, &args, Some(cwd), &env).unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn an_admin_only_work_folder_takes_nothing_from_a_medium_process_but_its_open_folder() {
    if !elevated() {
        return;
    }
    let base = fresh("acl");
    let work = base.join("work");
    let outside = base.join("outside");
    std::fs::create_dir_all(work.join("old")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(work.join("old").join("kept.txt"), "kept").unwrap();
    std::fs::write(outside.join("f.txt"), "outside").unwrap();
    // Links planted before the access list is set are reset themselves, never followed.
    junction(&work.join("planted"), &outside);
    std::os::windows::fs::symlink_dir(&outside, work.join("dirlink")).unwrap();
    std::os::windows::fs::symlink_file(outside.join("f.txt"), work.join("filelink")).unwrap();
    let before = (acl(&outside), acl(&outside.join("f.txt")));
    news_win::make_tree_admin_only(&work).unwrap();
    assert_eq!(
        (acl(&outside), acl(&outside.join("f.txt"))),
        before,
        "a link's target was changed"
    );
    let me = news_win::current_user_sid().unwrap();
    let open = work.join("open");
    std::fs::create_dir(&open).unwrap();
    news_win::allow_user_write(&open, &me).unwrap();

    // Reading works: Board and the CLI read status files under work/.
    assert_eq!(as_medium(r"type old\kept.txt", &work), "kept");
    // Planting does not, anywhere below work/ (a folder created before included).
    for line in [
        "echo x> new.txt",
        r"echo x> old\new.txt",
        r"echo x>> old\kept.txt",
        "mkdir d",
        r"mklink /J j ..\outside",
        r"mklink l ..\outside\x.txt",
        r"mklink /D dl ..\outside",
        r"del old\kept.txt",
        r"ren old renamed",
        "rmdir planted",
    ] {
        as_medium(line, &work);
    }
    for made in ["new.txt", r"old\new.txt", "d", "j", "l", "dl", "renamed"] {
        assert!(
            std::fs::symlink_metadata(work.join(made)).is_err(),
            "a Medium process made {made}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(work.join("old").join("kept.txt")).unwrap(),
        "kept"
    );
    assert!(std::fs::symlink_metadata(work.join("planted")).is_ok());
    // The folder opened to the user takes files and links.
    as_medium("echo x> mine.txt", &open);
    as_medium(r"mklink /J j ..\..\outside", &open);
    assert!(open.join("mine.txt").is_file());
    assert!(std::fs::symlink_metadata(open.join("j")).is_ok());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn securing_work_removes_every_link_in_it_and_leaves_the_targets_alone() {
    if !elevated() {
        return;
    }
    let base = fresh("secure");
    let (root, outside) = (base.join("repo"), base.join("outside"));
    let work = root.join("work");
    std::fs::create_dir_all(work.join("old")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("f.txt"), "outside").unwrap();
    std::fs::write(work.join("old").join("kept.txt"), "kept").unwrap();
    // What a process at the user's level could leave in work/ before the service starts.
    std::os::windows::fs::symlink_dir(&outside, work.join("pages")).unwrap();
    std::os::windows::fs::symlink_file(outside.join("f.txt"), work.join("f.txt")).unwrap();
    std::os::windows::fs::symlink_dir(&outside, work.join("old").join("deep")).unwrap();
    junction(&work.join("j"), &outside);
    let before = (acl(&outside), acl(&outside.join("f.txt")));
    let held = news_win::hold_work(&root).unwrap();
    news_win::secure_work(&work).unwrap();
    for link in ["pages", "f.txt", r"old\deep", "j"] {
        assert!(
            std::fs::symlink_metadata(work.join(link)).is_err(),
            "{link} is still there"
        );
    }
    assert_eq!(
        std::fs::read_to_string(work.join("old").join("kept.txt")).unwrap(),
        "kept"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("f.txt")).unwrap(),
        "outside"
    );
    assert_eq!((acl(&outside), acl(&outside.join("f.txt"))), before);
    drop(held);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_private_file_is_not_readable_at_the_users_unelevated_level() {
    if !elevated() {
        return;
    }
    let base = fresh("private");
    let file = base.join("database.env");
    std::fs::write(&file, "old").unwrap();
    news_win::write_admin_private(&file, b"DATABASE_URL=postgres://n:pw@h/d\n").unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "DATABASE_URL=postgres://n:pw@h/d\n"
    );
    assert!(!as_medium("type database.env", &base).contains("DATABASE_URL"));
    let sddl = acl(&file);
    assert!(
        !sddl.contains(";;;BU)") && !sddl.contains(";;;WD)"),
        "{sddl}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// The access list of `path` as SDDL, from PowerShell.
fn acl(path: &Path) -> String {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "(Get-Acl -LiteralPath $args[0]).Sddl",
        ])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}
