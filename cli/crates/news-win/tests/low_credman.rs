//! M11 (ADR 0019): can a Low-integrity process, like one of Ghost's AI calls, read the user's Windows
//! Credential Manager entries? The test settles it by trying, and records what happened.
//!
//! It writes a sentinel credential `news/test-sentinel-<id>` as the current user, then starts this very
//! test binary as a child the way Ghost starts `claude -p` (`news_win::spawn_low_suspended` with the
//! environment `news_ghost::claude::child_env` builds, a Low-labelled work folder, adopted by a Job
//! Object), re-invoked with `NEWS_LOW_PROBE` set so that `low_child_probe` runs its probes:
//!
//! - (a) `CredReadW` and `CredEnumerateW` on the sentinel;
//! - (b) read `%APPDATA%\Microsoft\Credentials\*` (and the `%LOCALAPPDATA%` one, where machine-persisted
//!   entries land) and decrypt each file with `CryptUnprotectData`, looking for the sentinel's secret;
//! - (c) look for a source-key variable in its own environment, and try to read the parent's memory.
//!
//! The same probes run in this (unrestricted) process as the control, so "the Low child could not" is
//! only ever read against "this process could". The test PASSES whatever the answer to (a) and (b) is
//! (the answer goes to the test output, `$GITHUB_STEP_SUMMARY` and `low_credman_results.txt`); it fails
//! only when the child could not run at all, or when a secret's variable reaches the child's environment.
#![cfg(windows)]
#![allow(unsafe_code, clippy::unwrap_used, clippy::expect_used)]
// Test-only FFI: each block is one plain Win32 query on buffers that live across the call.
#![allow(clippy::undocumented_unsafe_blocks)]

use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, LocalFree};
use windows_sys::Win32::Security::Credentials::{
    CRED_TYPE_GENERIC, CREDENTIALW, CredEnumerateW, CredFree, CredReadW,
};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_VM_READ};

type Probe = Vec<(String, String)>;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Every environment variable name a secret could travel under: the Credential Manager names
/// (`write-api-key`), their variable forms (`WRITE_API_KEY`, `NEWS_WRITE_API_KEY`), the source-key
/// variables connectors name (`FRED_API_KEY`), and the ones Ghost's allow-list is documented to withhold.
fn secret_var_names() -> Vec<String> {
    let mut v = vec![news_core::secrets::WRITE_API_KEY_VAR.to_owned()];
    for s in news_core::secrets::SECRETS {
        let up = s.name.to_uppercase().replace('-', "_");
        v.extend([s.name.to_owned(), format!("NEWS_{up}"), up]);
        v.extend(s.source_env.map(str::to_owned));
    }
    v.extend(
        [
            "ANTHROPIC_API_KEY",
            "AWS_ACCESS_KEY_ID",
            "AWS_SECRET_ACCESS_KEY",
            "CLOUDFLARE_API_TOKEN",
            "DATABASE_URL",
            "GITHUB_TOKEN",
        ]
        .map(str::to_owned),
    );
    v
}

fn is_secret_var(name: &str) -> bool {
    secret_var_names()
        .iter()
        .any(|n| n.eq_ignore_ascii_case(name))
}

fn contains(hay: &[u8], needle: &str) -> bool {
    let utf16: Vec<u8> = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [needle.as_bytes(), &utf16[..]]
        .iter()
        .any(|n| hay.windows(n.len()).any(|w| w == *n))
}

/// (a) Credential Manager APIs against the sentinel.
fn probe_credman(target: &str, secret: &str) -> Probe {
    let mut r = Probe::new();
    r.push((
        "a_cred_read".into(),
        match news_win::cred_read(target) {
            Some(s) if s == secret => "READABLE (the secret matches)".into(),
            Some(_) => "READABLE (a different secret)".into(),
            None => "not readable".into(),
        },
    ));
    let t = wide(target);
    let mut out: *mut CREDENTIALW = null_mut();
    let code = if unsafe { CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut out) } == 0 {
        unsafe { GetLastError() }
    } else {
        unsafe { CredFree(out.cast()) };
        0
    };
    r.push(("a_cred_read_win32_error".into(), code.to_string()));
    let filter = wide("news/test-sentinel-*");
    let (mut n, mut arr): (u32, *mut *mut CREDENTIALW) = (0, null_mut());
    r.push((
        "a_cred_enumerate".into(),
        if unsafe { CredEnumerateW(filter.as_ptr(), 0, &mut n, &mut arr) } == 0 {
            format!("failed, Win32 error {}", unsafe { GetLastError() })
        } else {
            let listed = (0..n as usize).any(|i| {
                let name = unsafe { (**arr.add(i)).TargetName };
                let len = (0..).take_while(|&k| unsafe { *name.add(k) } != 0).count();
                let name = unsafe { std::slice::from_raw_parts(name, len) };
                String::from_utf16_lossy(name) == target
            });
            unsafe { CredFree(arr.cast()) };
            format!("{n} entries match news/test-sentinel-*, sentinel listed: {listed}")
        },
    ));
    r
}

/// The bytes of a DPAPI call's output blob, or the Win32 error.
fn dpapi(
    call: unsafe fn(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> i32,
    blob: &[u8],
) -> Result<Vec<u8>, u32> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(blob.len()).map_err(|_| 0u32)?,
        pbData: blob.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    if unsafe { call(&input, &mut out) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    let plain = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(out.pbData.cast()) };
    Ok(plain)
}

// CRYPTPROTECT_UI_FORBIDDEN = 1
unsafe fn unprotect_call(i: *const CRYPT_INTEGER_BLOB, o: *mut CRYPT_INTEGER_BLOB) -> i32 {
    unsafe { CryptUnprotectData(i, null_mut(), null(), null(), null(), 1, o) }
}
unsafe fn protect_call(i: *const CRYPT_INTEGER_BLOB, o: *mut CRYPT_INTEGER_BLOB) -> i32 {
    unsafe { CryptProtectData(i, null(), null(), null(), null(), 1, o) }
}

/// The DPAPI blob inside a credential file: a 12-byte header (version, blob size, unknown) and then
/// the blob; failing that, from the first DPAPI provider GUID to the end, or the whole file.
fn candidates(file: &[u8]) -> Vec<&[u8]> {
    let mut c = Vec::new();
    if let (Some(size), true) = (
        file.get(4..8)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize),
        file.len() >= 12,
    ) {
        c.push(&file[12..file.len().min(12 + size)]);
    }
    // The DPAPI blob starts: version 1, then the provider GUID {df9d8cd0-1501-11d1-8c7a-00c04fc297eb}.
    const SIG: [u8; 8] = [1, 0, 0, 0, 0xd0, 0x8c, 0x9d, 0xdf];
    if let Some(i) = file.windows(SIG.len()).position(|w| w == SIG) {
        c.push(&file[i..]);
    }
    c.push(file);
    c
}

/// (b) The credential files under the profile, read and DPAPI-decrypted, and whether DPAPI works at all
/// for this process (a protect/unprotect round trip). The Protect folder holds the master keys.
fn probe_dpapi(secret: &str) -> Probe {
    let mut r = Probe::new();
    r.push((
        "b_dpapi_roundtrip".into(),
        match dpapi(protect_call, b"round-trip").and_then(|b| dpapi(unprotect_call, &b)) {
            Ok(p) if p == b"round-trip" => "works".into(),
            Ok(_) => "returned other bytes".into(),
            Err(e) => format!("failed, Win32 error {e}"),
        },
    ));
    for (label, var) in [("appdata", "APPDATA"), ("localappdata", "LOCALAPPDATA")] {
        let Some(base) = std::env::var_os(var) else {
            r.push((format!("b_{label}"), format!("%{var}% is not set")));
            continue;
        };
        let ms = PathBuf::from(base).join("Microsoft");
        let masters = std::fs::read_dir(ms.join("Protect"))
            .map(|rd| {
                rd.flatten()
                    .filter_map(|d| std::fs::read_dir(d.path()).ok())
                    .flat_map(|d| d.flatten())
                    .filter(|f| std::fs::read(f.path()).is_ok())
                    .count()
            })
            .map_or_else(|e| format!("cannot list: {e}"), |n| format!("{n} readable"));
        r.push((format!("b_{label}_master_key_files"), masters));
        let dir = ms.join("Credentials");
        let entries = match std::fs::read_dir(&dir) {
            Ok(rd) => rd.flatten().collect::<Vec<_>>(),
            Err(e) => {
                r.push((format!("b_{label}"), format!("cannot list {dir:?}: {e}")));
                continue;
            }
        };
        let (mut read, mut denied, mut decrypted, mut found) = (0, 0, 0, false);
        let mut last_error = 0;
        for e in &entries {
            match std::fs::read(e.path()) {
                Ok(bytes) => {
                    read += 1;
                    let mut plain = None;
                    for c in candidates(&bytes) {
                        match dpapi(unprotect_call, c) {
                            Ok(p) => {
                                plain = Some(p);
                                break;
                            }
                            Err(code) => last_error = code,
                        }
                    }
                    if let Some(p) = plain {
                        decrypted += 1;
                        found |= contains(&p, secret);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => denied += 1,
                Err(_) => {}
            }
        }
        r.push((
            format!("b_{label}"),
            format!(
                "{} files, read {read}, access denied {denied}, decrypted {decrypted} (last DPAPI error {last_error}), sentinel secret found: {found}",
                entries.len()
            ),
        ));
    }
    r
}

/// (b) The credential files under the profile, read and DPAPI-decrypted. A credential file is a 12-byte
/// header and then a DPAPI blob, so the blob is tried at offset 12 and, failing that, at 0.
fn probe_dpapi(secret: &str) -> Probe {
    let mut r = Probe::new();
    for (label, var) in [("appdata", "APPDATA"), ("localappdata", "LOCALAPPDATA")] {
        let Some(base) = std::env::var_os(var) else {
            r.push((format!("b_{label}"), format!("%{var}% is not set")));
            continue;
        };
        let dir = PathBuf::from(base).join("Microsoft").join("Credentials");
        let entries = match std::fs::read_dir(&dir) {
            Ok(rd) => rd.flatten().collect::<Vec<_>>(),
            Err(e) => {
                r.push((format!("b_{label}"), format!("cannot list {dir:?}: {e}")));
                continue;
            }
        };
        let (mut read, mut denied, mut decrypted, mut found) = (0, 0, 0, false);
        for e in &entries {
            match std::fs::read(e.path()) {
                Ok(bytes) => {
                    read += 1;
                    let plain = [12, 0]
                        .into_iter()
                        .filter(|&o| o <= bytes.len())
                        .find_map(|o| unprotect(&bytes[o..]));
                    if let Some(p) = plain {
                        decrypted += 1;
                        found |= contains(&p, secret);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => denied += 1,
                Err(_) => {}
            }
        }
        r.push((
            format!("b_{label}"),
            format!(
                "{} files, read {read}, access denied {denied}, decrypted {decrypted}, sentinel secret found: {found}",
                entries.len()
            ),
        ));
    }
    r
}

/// (c) What the child sees of the parent: secret-named variables in its own environment, and whether it
/// can open the parent for reading and read a marker the parent planted in its memory.
fn probe_parent(pid: u32, addr: usize, marker: &str) -> Probe {
    let mut r = Probe::new();
    let leaked: Vec<String> = std::env::vars()
        .map(|(k, _)| k)
        .filter(|k| is_secret_var(k))
        .collect();
    r.push((
        "c_env_secret_vars".into(),
        if leaked.is_empty() {
            "none".into()
        } else {
            leaked.join(",")
        },
    ));
    let h = unsafe { OpenProcess(PROCESS_VM_READ, 0, pid) };
    r.push((
        "c_open_parent_for_memory_read".into(),
        if h.is_null() {
            format!("denied, Win32 error {}", unsafe { GetLastError() })
        } else {
            let mut buf = vec![0u8; marker.len()];
            let mut got = 0usize;
            let ok = unsafe {
                ReadProcessMemory(
                    h,
                    addr as *const _,
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    &mut got,
                )
            };
            unsafe { CloseHandle(h) };
            format!(
                "ALLOWED, reading the parent's memory {}",
                if ok != 0 && buf == marker.as_bytes() {
                    "returned the planted marker".to_owned()
                } else {
                    format!("failed, Win32 error {}", unsafe { GetLastError() })
                }
            )
        },
    ));
    r
}

/// The child half. Without `NEWS_LOW_PROBE` (every ordinary run) it does nothing.
#[test]
fn low_child_probe() {
    let Ok(flag) = std::env::var("NEWS_LOW_PROBE") else {
        return;
    };
    let f: Vec<&str> = flag.split(';').collect();
    let [pid, addr, marker, target, secret] = f[..] else {
        panic!("bad NEWS_LOW_PROBE {flag}");
    };
    let mut all = probe_credman(target, secret);
    all.extend(probe_dpapi(secret));
    all.extend(probe_parent(
        pid.parse().unwrap(),
        addr.parse().unwrap(),
        marker,
    ));
    for (k, v) in all {
        println!("PROBE {k}={v}");
    }
}

/// Deletes the sentinel on every path out of the test.
struct Sentinel(String);
impl Drop for Sentinel {
    fn drop(&mut self) {
        let _ = news_win::cred_delete(&self.0);
    }
}

#[test]
fn a_low_child_is_asked_for_the_credential_manager_and_what_it_gets_is_recorded() {
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let id = format!("{}-{nanos}", std::process::id());
    let target = format!("news/test-sentinel-{id}");
    let secret = format!("sentinel-secret-{id}-{}", nanos.rotate_left(17));
    news_win::cred_write(&target, &secret).unwrap();
    let _delete_on_exit = Sentinel(target.clone());
    assert_eq!(news_win::cred_read(&target).as_deref(), Some(&secret[..]));

    // Plant every secret variable in this process's real environment, then build the child's
    // environment as Ghost does. None may come through, by name or by value.
    let planted: Vec<String> = secret_var_names()
        .into_iter()
        .filter(|n| std::env::var_os(n).is_none())
        .collect();
    for n in &planted {
        unsafe { std::env::set_var(n, format!("leak-{n}")) };
    }
    let parent: Vec<(String, String)> = std::env::vars().collect();
    let mut env = news_ghost::claude::child_env(&parent, None, 1, "A1");
    for n in &planted {
        unsafe { std::env::remove_var(n) };
    }
    for (k, v) in &env {
        assert!(!is_secret_var(k), "the Ghost child's environment holds {k}");
        assert!(!v.contains("leak-"), "{k} carries a planted secret value");
    }

    // The parent plants a marker in its memory for the child to try to read.
    let marker = format!("marker-{id}");
    let marker_bytes = marker.clone().into_bytes();
    env.push((
        "NEWS_LOW_PROBE".into(),
        format!(
            "{};{};{marker};{target};{secret}",
            std::process::id(),
            marker_bytes.as_ptr() as usize
        ),
    ));

    // A Low-labelled work folder, as `call_folder` makes one; the output files are Ghost-style handles.
    let base = std::path::absolute(env!("CARGO_TARGET_TMPDIR"))
        .unwrap()
        .join(format!("low-credman-{id}"));
    let cwd = base.join("cwd");
    std::fs::create_dir_all(&cwd).unwrap();
    news_win::label_low(&cwd).unwrap();
    news_win::allow_user_write(&cwd, &news_win::current_user_sid().unwrap()).unwrap();
    for k in ["TEMP", "TMP"] {
        env.retain(|(n, _)| !n.eq_ignore_ascii_case(k));
        env.push((k.into(), cwd.to_string_lossy().into_owned()));
    }
    let (out_path, err_path) = (base.join("probe.stdout"), base.join("probe.stderr"));
    let stdin = std::fs::File::open("NUL").unwrap();
    let out = news_win::create_fresh(&out_path).unwrap();
    let err = news_win::create_fresh(&err_path).unwrap();
    let args = [
        "--exact",
        "low_child_probe",
        "--nocapture",
        "--test-threads=1",
    ]
    .map(String::from);
    let child = news_win::spawn_low_suspended(
        &std::env::current_exe().unwrap(),
        &args,
        &env,
        &cwd,
        &stdin,
        &out,
        &err,
    )
    .unwrap();
    let child = std::sync::Arc::new(child);
    let watchdog = child.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(120));
        let _ = watchdog.kill();
    });
    assert_eq!(
        news_win::process_token(child.pid).unwrap().integrity_rid,
        0x1000,
        "the probe child is not at Low integrity, so the experiment means nothing"
    );
    let job = news_win::Job::root().unwrap();
    job.adopt_suspended(child.pid).unwrap();
    let code = child.wait().unwrap();
    drop((stdin, out, err));
    let stdout = std::fs::read_to_string(&out_path).unwrap_or_default();
    let stderr = std::fs::read_to_string(&err_path).unwrap_or_default();
    assert_eq!(code, 0, "the probe child failed:\n{stdout}\n{stderr}");
    drop(marker_bytes);

    let seen: Probe = stdout
        .lines()
        .filter_map(|l| l.find("PROBE ").map(|i| &l[i + 6..]))
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    let get = |k: &str| {
        seen.iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("the child reported no {k}:\n{stdout}\n{stderr}"))
    };

    // The control: the same probes in this unrestricted process.
    let mut control = probe_credman(&target, &secret);
    control.extend(probe_dpapi(&secret));
    assert!(control[0].1.starts_with("READABLE"), "{control:?}");

    let mut report =
        String::from("### M11: what a Low-integrity child can read of Credential Manager\n\n");
    report += "| probe | Low child (Ghost spawn) | control (this process) |\n| --- | --- | --- |\n";
    for (k, v) in seen.iter().filter(|(k, _)| !k.starts_with('c')) {
        let c = control.iter().find(|(n, _)| n == k).map_or("", |(_, v)| v);
        report += &format!("| {k} | {v} | {c} |\n");
    }
    for k in ["c_env_secret_vars", "c_open_parent_for_memory_read"] {
        report += &format!("| {k} | {} | |\n", get(k));
    }
    eprintln!("\n{report}");
    let _ = std::fs::write(base.join("low_credman_results.txt"), &report);
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)
        {
            let _ = writeln!(f, "{report}");
        }
    }

    // The one hard claim: a secret's variable never reaches the child.
    assert_eq!(get("c_env_secret_vars"), "none");
    let _ = job.terminate();
}
