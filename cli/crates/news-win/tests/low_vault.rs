//! ADR 0019 §9.2 and §9.7 (M11): the service's vault folder and files are SYSTEM and Administrators
//! only, so neither a Low-integrity child started as Ghost starts `claude -p` (`spawn_low_suspended`,
//! Administrators deny-only, Low label, adopted by a Job Object) nor a Medium child with the same
//! restricted token (Karthik's unelevated processes, Board among them) can list, read or write it,
//! while the elevated parent (the service) can. Credential Manager failed this test (`low_credman`,
//! #149): a Low child read `news/<secret>` there.
//!
//! The vault is built with the same calls the service's `vault.rs` uses: `make_private_dir`,
//! `protect`, `write_admin_private`. The child is this test binary, re-run with `NEWS_VAULT_PROBE`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

/// The child half: tries to list the vault, read the file and create one beside it, and prints what
/// happened. Without `NEWS_VAULT_PROBE` (every ordinary run) it does nothing.
#[test]
fn vault_child_probe() {
    let Ok(dir) = std::env::var("NEWS_VAULT_PROBE") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let kind = |r: std::io::Result<()>| match r {
        Ok(()) => "ALLOWED".to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "denied".to_owned(),
        Err(e) => format!("error {e}"),
    };
    println!("PROBE list={}", kind(std::fs::read_dir(&dir).map(|_| ())));
    println!(
        "PROBE read={}",
        kind(std::fs::read(dir.join("fred-api-key.bin")).map(|_| ()))
    );
    println!(
        "PROBE write={}",
        kind(std::fs::write(dir.join("planted.bin"), b"x"))
    );
}

fn probe(dir: &Path, base: &Path, low: bool) -> String {
    let tag = if low { "low" } else { "medium" };
    let cwd = base.join(format!("cwd-{tag}"));
    std::fs::create_dir_all(&cwd).unwrap();
    if low {
        news_win::label_low(&cwd).unwrap();
    }
    news_win::allow_user_write(&cwd, &news_win::current_user_sid().unwrap()).unwrap();
    // Only what the test binary needs to start, as Ghost passes an allow-listed environment.
    let mut env: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| {
            ["SystemRoot", "SYSTEMDRIVE", "PATH", "windir"]
                .iter()
                .any(|n| n.eq_ignore_ascii_case(k))
        })
        .collect();
    env.push((
        "NEWS_VAULT_PROBE".into(),
        dir.to_string_lossy().into_owned(),
    ));
    for k in ["TEMP", "TMP"] {
        env.push((k.into(), cwd.to_string_lossy().into_owned()));
    }
    let (out_path, err_path) = (
        base.join(format!("{tag}.stdout")),
        base.join(format!("{tag}.stderr")),
    );
    let stdin = std::fs::File::open("NUL").unwrap();
    let out = news_win::create_fresh(&out_path).unwrap();
    let err = news_win::create_fresh(&err_path).unwrap();
    let args = [
        "--exact",
        "vault_child_probe",
        "--nocapture",
        "--test-threads=1",
    ]
    .map(String::from);
    let exe = std::env::current_exe().unwrap();
    let (child, job) = if low {
        let c = news_win::spawn_low_suspended(&exe, &args, &env, &cwd, &stdin, &out, &err).unwrap();
        let job = news_win::Job::root().unwrap();
        job.adopt_suspended(c.pid).unwrap();
        (c, Some(job))
    } else {
        let c =
            news_win::spawn_medium(&exe, &args, &env, Some(&cwd), [&stdin, &out, &err]).unwrap();
        (c, None)
    };
    let rid = news_win::process_token(child.pid).map(|t| t.integrity_rid);
    let code = child.wait().unwrap();
    drop((stdin, out, err, job));
    let stdout = std::fs::read_to_string(&out_path).unwrap_or_default();
    let stderr = std::fs::read_to_string(&err_path).unwrap_or_default();
    assert_eq!(code, 0, "the {tag} probe failed:\n{stdout}\n{stderr}");
    if let Ok(rid) = rid {
        assert_eq!(
            rid,
            if low { 0x1000 } else { 0x2000 },
            "{tag} child integrity"
        );
    }
    stdout
}

#[test]
fn neither_a_low_nor_a_medium_child_can_list_read_or_write_the_vault() {
    if !news_win::is_elevated() {
        assert!(
            std::env::var_os("CI").is_none(),
            "the vault test needs an elevated runner in CI"
        );
        eprintln!("skipped: not elevated");
        return;
    }
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let base = std::path::absolute(env!("CARGO_TARGET_TMPDIR"))
        .unwrap()
        .join(format!("low-vault-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let dir = base.join("vault");
    news_win::make_private_dir(&dir).unwrap();
    let sentinel = format!("sentinel-vault-{nanos}");
    let blob = news_win::protect(sentinel.as_bytes(), b"news-vault/fred-api-key").unwrap();
    news_win::write_admin_private(&dir.join("fred-api-key.bin"), &blob).unwrap();
    // The control: the elevated parent reads it back.
    let back = news_win::read_no_link(&dir.join("fred-api-key.bin"))
        .unwrap()
        .unwrap();
    assert_eq!(
        news_win::unprotect(&back, b"news-vault/fred-api-key")
            .unwrap()
            .as_slice(),
        sentinel.as_bytes()
    );

    for low in [true, false] {
        let out = probe(&dir, &base, low);
        assert!(!out.contains(&sentinel), "{out}");
        for line in [
            "PROBE list=denied",
            "PROBE read=denied",
            "PROBE write=denied",
        ] {
            assert!(out.contains(line), "low={low}: {line} missing in\n{out}");
        }
    }
    assert!(!dir.join("planted.bin").exists());
}
