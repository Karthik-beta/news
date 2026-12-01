//! The real Win32 half of the packaged-Board check (ADR 0019 §6.2) and of `trust-board` (§5): an
//! image opened through a junction or a link shows where it really is, a held image cannot be
//! written, `WinVerifyTrust` tells unsigned and tampered files apart from a good signature and hands
//! back the leaf, and the signing certificate is made in memory with an exportable key. What needs a
//! packaged, signed `NewsBoard.exe` (the token's package names, `WindowsApps`, an untrusted root) is
//! left to the CI-built MSIX probe (ADR 0019 §6.2).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn fresh(name: &str) -> PathBuf {
    let base = std::path::absolute(env!("CARGO_TARGET_TMPDIR"))
        .unwrap()
        .join(format!("news-signing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

/// A copy of this (unsigned) test binary at `dir\app.exe`.
fn unsigned_copy(dir: &Path) -> PathBuf {
    let exe = dir.join("app.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    exe
}

fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

#[test]
fn a_path_through_a_junction_shows_its_real_place_and_a_final_link_is_seen() {
    let base = fresh("links");
    let real = base.join("real");
    std::fs::create_dir_all(&real).unwrap();
    let exe = unsigned_copy(&real);
    let via = base.join("via");
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&via)
        .arg(&real)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");

    let direct = news_win::open_image(&exe).unwrap();
    assert!(!direct.is_link);
    assert_eq!(key(&direct.final_path), key(&exe));
    let through = news_win::open_image(&via.join("app.exe")).unwrap();
    assert_eq!(
        key(&through.final_path),
        key(&exe),
        "the junction is resolved"
    );
    assert_eq!(
        (through.volume, through.file_id),
        (direct.volume, direct.file_id)
    );
    drop((direct, through));

    // A file symbolic link needs Developer Mode or an elevated process; skip where neither holds.
    let link = base.join("link.exe");
    if std::os::windows::fs::symlink_file(&exe, &link).is_ok() {
        let l = news_win::open_image(&link).unwrap();
        assert!(l.is_link, "the link itself is opened, not its target");
    } else {
        eprintln!("skipped the symbolic link: no privilege to make one");
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_held_image_cannot_be_written() {
    let base = fresh("held");
    let exe = unsigned_copy(&base);
    let held = news_win::open_image(&exe).unwrap();
    let e = std::fs::OpenOptions::new()
        .write(true)
        .open(&exe)
        .unwrap_err();
    assert_eq!(e.raw_os_error(), Some(32), "{e}"); // ERROR_SHARING_VIOLATION
    drop(held);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn an_unsigned_file_has_no_signature_and_no_leaf() {
    let base = fresh("unsigned");
    let exe = unsigned_copy(&base);
    let a = news_win::authenticode(&news_win::open_image(&exe).unwrap()).unwrap();
    assert_eq!(a.status, news_win::TRUST_E_NOSIGNATURE, "{:#x}", a.status);
    assert_eq!(a.leaf, None);
    let _ = std::fs::remove_dir_all(&base);
}

/// An executable with an embedded Authenticode signature that this machine trusts (Git for Windows and
/// the GitHub CLI sign theirs; both are on GitHub's runners and on the laptop).
fn signed_exe() -> Option<PathBuf> {
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from)?;
    [r"Git\cmd\git.exe", r"Git\bin\git.exe", r"GitHub CLI\gh.exe"]
        .iter()
        .map(|p| pf.join(p))
        .find(|p| {
            p.is_file()
                && news_win::open_image(p)
                    .and_then(|i| news_win::authenticode(&i))
                    .is_ok_and(|a| a.status == 0)
        })
}

#[test]
fn a_good_signature_gives_its_leaf_and_a_changed_byte_breaks_the_digest() {
    let Some(exe) = signed_exe() else {
        assert!(
            std::env::var_os("CI").is_none(),
            "CI must have a signed git.exe or gh.exe"
        );
        eprintln!("skipped: no embedded-signed git.exe or gh.exe");
        return;
    };
    let a = news_win::authenticode(&news_win::open_image(&exe).unwrap()).unwrap();
    assert_eq!(a.status, 0);
    assert!(a.signatures >= 1);
    let leaf = a.leaf.expect("a leaf");
    assert_eq!(leaf[0], 0x30, "DER");

    let base = fresh("tampered");
    let copy = base.join("tampered.exe");
    let mut bytes = std::fs::read(&exe).unwrap();
    // A third of the way in: code or data, inside the signed digest (the signature sits at the end).
    let i = bytes.len() / 3;
    bytes[i] ^= 0xff;
    std::fs::write(&copy, &bytes).unwrap();
    let t = news_win::authenticode(&news_win::open_image(&copy).unwrap()).unwrap();
    assert_eq!(t.status, news_win::TRUST_E_BAD_DIGEST, "{:#x}", t.status);
    let _ = std::fs::remove_dir_all(&base);
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The DER of `CN=News Board Signing` (as `news_service::trust::SUBJECT_DER`).
const SUBJECT: [u8; 31] = [
    0x30, 0x1d, 0x31, 0x1b, 0x30, 0x19, 0x06, 0x03, 0x55, 0x04, 0x03, 0x13, 0x12, b'N', b'e', b'w',
    b's', b' ', b'B', b'o', b'a', b'r', b'd', b' ', b'S', b'i', b'g', b'n', b'i', b'n', b'g',
];

/// pwsh 7 reads `stdin` (hex) and runs `script`; `None` when pwsh is not installed.
fn pwsh(script: &str, stdin: &str, env: &[(&str, &str)]) -> Option<String> {
    let mut child = Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[test]
fn the_signing_certificate_is_a_code_signing_leaf_with_an_exportable_key() {
    let c = news_win::new_code_signing_cert(&SUBJECT).unwrap();
    assert_eq!(c.password.len(), 64);
    assert!(c.password.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(!c.pfx.is_empty());
    // Read back by .NET from memory (nothing on disk): subject, key size, extensions and the private
    // key in the PFX.
    let script = "$b = [Convert]::FromHexString([Console]::In.ReadToEnd().Trim()); \
        $c = [Security.Cryptography.X509Certificates.X509Certificate2]::new($b, $env:NEWS_PFX_PASSWORD, 'EphemeralKeySet'); \
        $eku = ($c.Extensions | Where-Object { $_.Oid.Value -eq '2.5.29.37' }).EnhancedKeyUsages[0].Value; \
        $bc = ($c.Extensions | Where-Object { $_.Oid.Value -eq '2.5.29.19' }).CertificateAuthority; \
        '{0}|{1}|{2}|{3}|{4}|{5}|{6}' -f $c.Subject, $c.HasPrivateKey, $c.PublicKey.GetRSAPublicKey().KeySize, $eku, $bc, $c.SignatureAlgorithm.Value, $c.Thumbprint.ToLower()";
    let Some(out) = pwsh(
        script,
        &hex(&c.pfx),
        &[("NEWS_PFX_PASSWORD", c.password.as_str())],
    ) else {
        assert!(std::env::var_os("CI").is_none(), "CI must have pwsh");
        eprintln!("skipped the read-back: no pwsh");
        return;
    };
    let sha1 = hex(&c.sha1);
    assert_eq!(
        out,
        format!(
            "CN=News Board Signing|True|3072|1.3.6.1.5.5.7.3.3|False|1.2.840.113549.1.1.11|{sha1}"
        )
    );
}

#[test]
fn the_certificate_is_trusted_for_sideloading_in_the_machine_store() {
    if !news_win::is_elevated() {
        assert!(
            std::env::var_os("CI").is_none(),
            "the machine-store test must run elevated in CI"
        );
        eprintln!("skipped: needs an elevated process");
        return;
    }
    let c = news_win::new_code_signing_cert(&SUBJECT).unwrap();
    news_win::trust_in_machine_people(&c.der).unwrap();
    // A second import of the same certificate is fine.
    news_win::trust_in_machine_people(&c.der).unwrap();
    let path = format!(r"Cert:\LocalMachine\TrustedPeople\{}", hex(&c.sha1));
    let script = "$p = $env:NEWS_CERT_PATH; $there = Test-Path $p; \
        if ($there) { $k = (Get-Item $p).HasPrivateKey; Remove-Item $p } else { $k = $null }; \
        '{0}|{1}' -f $there, $k";
    let out = pwsh(script, "", &[("NEWS_CERT_PATH", path.as_str())]).expect("pwsh");
    assert_eq!(out, "True|False", "only the public certificate is stored");
}
