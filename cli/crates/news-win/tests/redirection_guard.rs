//! Redirection Guard in a process of its own: once refused, junctions stay refused for the whole
//! process, so this test must not share one with the others.
#![cfg(windows)]
#![allow(clippy::unwrap_used)]

#[test]
#[allow(unsafe_code)]
fn an_unelevated_users_junction_is_not_followed_once_refused() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetProcessMitigationPolicy, ProcessRedirectionTrustPolicy,
    };
    let base = std::path::absolute(env!("CARGO_TARGET_TMPDIR"))
        .unwrap()
        .join(format!("news-win-junction-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("target")).unwrap();
    std::fs::write(base.join("target").join("f.txt"), "x").unwrap();
    let link = base.join("link");
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(base.join("target"))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    assert!(link.join("f.txt").exists());

    news_win::refuse_untrusted_junctions().unwrap();
    let mut flags = 0u32;
    // SAFETY: `flags` is the whole policy struct, of the size passed.
    let ok = unsafe {
        GetProcessMitigationPolicy(
            GetCurrentProcess(),
            ProcessRedirectionTrustPolicy,
            std::ptr::from_mut(&mut flags).cast(),
            size_of::<u32>(),
        )
    };
    assert_ne!(ok, 0, "{}", std::io::Error::last_os_error());
    assert_eq!(flags & 1, 1, "enforced");
    // A junction made by an elevated process (CI runs elevated) is trusted and still followed.
    if !news_win::is_elevated() {
        assert!(std::fs::read(link.join("f.txt")).is_err());
    }
    let _ = std::fs::remove_dir_all(&base);
}
