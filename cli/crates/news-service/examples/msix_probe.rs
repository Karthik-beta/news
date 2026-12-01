//! The MSIX probe (ADR 0019 §6.2 and spike S3): CI installs a test MSIX signed with a throwaway
//! certificate and asks the service's own code who its clients are. It builds each peer with
//! `host::hotline::peer` (the service's function: the pins read from a folder's `board-trust.json`,
//! then `Classifier::classify` on the real Windows calls) and runs `admit` for the H tier. Windows
//! only; `board/packaging/msix-probe.ps1` drives it in CI, never on the laptop.
//!
//! `serve --pins <dir>`: serves the Hotline's own pipe name until one client connects, and reads that
//! client's facts from the kernel, as the service does at connect.
//!
//! `file --exe <path> --full-name <name> --work <dir> --pins <dir>`: for files that cannot be installed
//! (tampered, two signatures, another key). Copies `<path>` to `<work>\WindowsApps\<name>\NewsBoard.exe`
//! and classifies a Medium client with Board's package identity running that copy, with `<work>` as
//! Program Files, so only the signature rule (§6.2 iii) decides, through the real `WinVerifyTrust`.
//!
//! Both take `--expect <verdict>` and `--expect-admit <verdict>` (`ok` or a refusal's name), print one
//! JSON line, and exit 1 when a verdict differs, 2 when the probe itself fails.

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("msix_probe runs on Windows only");
    std::process::ExitCode::from(2)
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    probe::main()
}

#[cfg(windows)]
mod probe {
    use news_hotline::{Client, PIPE_NAME, Refusal, Tier, admit};
    use news_service::host::hotline::peer;
    use news_service::trust::{
        BOARD_EXE, Classifier, PACKAGE_NAME, PUBLISHER, Win, family_name, hex,
    };
    use news_win::PeerFacts;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::time::Duration;

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match run(&args) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(e) => {
                eprintln!("msix_probe: {e}");
                ExitCode::from(2)
            }
        }
    }

    fn arg(args: &[String], name: &str) -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.get(i + 1).cloned()
    }

    fn client_verdict(c: &Client) -> &'static str {
        match c {
            Client::PackagedBoard { .. } => "ok",
            Client::LegacyBoard => "legacy_board",
            Client::Other(r) => r.as_str(),
        }
    }

    fn admit_verdict(r: Result<(), Refusal>) -> &'static str {
        r.map_or_else(Refusal::as_str, |()| "ok")
    }

    /// What `WinVerifyTrust` says about `path`, opened the way the classifier opens it.
    fn authenticode(path: &Path) -> Value {
        match news_win::open_image(path).and_then(|i| news_win::authenticode(&i)) {
            Ok(a) => json!({
                "status": format!("{:#010x}", a.status),
                "signatures": a.signatures,
                "leaf_sha256": a.leaf.map(|l| hex(&Sha256::digest(&l))),
            }),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }

    fn run(args: &[String]) -> Result<bool, String> {
        let need = |n: &str| arg(args, n).ok_or_else(|| format!("{n} is required"));
        let s = |e: std::io::Error| e.to_string();
        let pins = PathBuf::from(need("--pins")?);
        let sid = news_win::current_user_sid().map_err(s)?;
        let install = news_win::install_paths().map_err(s)?;
        let mode = args.first().map(String::as_str);
        // `_held` keeps a served client's process open while it is classified, as the service does.
        let (facts, classifier, image, _held) = match mode {
            Some("serve") => {
                let program_files = install
                    .dir
                    .parent()
                    .ok_or("the install folder has no parent")?
                    .to_path_buf();
                let (facts, held) = serve(&sid)?;
                let image = facts
                    .package_full_name
                    .as_ref()
                    .map(|full| program_files.join("WindowsApps").join(full).join(BOARD_EXE));
                let c = Classifier::new(Win, program_files, install.exe.clone());
                (facts, c, image, Some(held))
            }
            Some("file") => {
                let work = PathBuf::from(need("--work")?);
                let full = need("--full-name")?;
                let dir = work.join("WindowsApps").join(&full);
                std::fs::create_dir_all(&dir).map_err(s)?;
                let exe = dir.join(BOARD_EXE);
                std::fs::copy(need("--exe")?, &exe).map_err(s)?;
                let facts = PeerFacts {
                    pid: std::process::id(),
                    sid: Some(sid.clone()),
                    integrity_rid: 0x2000,
                    image: exe.display().to_string(),
                    argv: vec![exe.display().to_string()],
                    in_marker_job: false,
                    package_family: Some(family_name(PACKAGE_NAME, PUBLISHER)),
                    package_full_name: Some(full),
                };
                let c = Classifier::new(Win, work, install.exe.clone());
                (facts, c, Some(exe), None)
            }
            _ => return Err("usage: msix_probe serve|file --pins <dir> [...]".into()),
        };
        let p = peer(&facts, &sid, &pins, &classifier);
        let got = client_verdict(&p.client);
        let admitted = admit_verdict(admit(Tier::H, &p));
        println!(
            "{}",
            json!({
                "mode": mode,
                "pid": facts.pid,
                "same_user": p.same_user,
                "integrity_rid": format!("{:#06x}", facts.integrity_rid),
                "image": facts.image,
                "package_family": facts.package_family,
                "package_full_name": facts.package_full_name,
                "in_marker_job": facts.in_marker_job,
                "authenticode": image.as_deref().map(authenticode),
                "classify": got,
                "admit_h": admitted,
            })
        );
        let mut ok = true;
        for (flag, value) in [("--expect", got), ("--expect-admit", admitted)] {
            if let Some(want) = arg(args, flag) {
                if want != value {
                    eprintln!("msix_probe: {flag} {want}, got {value}");
                    ok = false;
                }
            }
        }
        Ok(ok)
    }

    /// Serve the Hotline's pipe name (owner-only DACL, first instance) until one client connects, and
    /// read its facts from the kernel.
    fn serve(sid: &str) -> Result<(PeerFacts, impl Sized), String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(async {
            let server = news_win::create_pipe(PIPE_NAME, &news_win::sddl_for(sid), true)
                .map_err(|e| format!("cannot serve {PIPE_NAME}: {e}"))?;
            eprintln!("msix_probe: serving {PIPE_NAME}");
            tokio::time::timeout(Duration::from_secs(90), server.connect())
                .await
                .map_err(|_| "no client connected within 90 s".to_owned())?
                .map_err(|e| e.to_string())?;
            news_win::peer_facts(&server, None).map_err(|e| e.to_string())
        })
    }
}
