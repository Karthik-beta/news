//! `news-fake-bureau [--pipe news-hotline-test-<id>] [--scenario <name>]`: see the crate docs and README.

use news_fake_bureau::{Args, FixtureService};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let svc = match FixtureService::new(args.scenario) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("news-fake-bureau: {e}");
            return ExitCode::from(2);
        }
    };
    run(args, svc)
}

#[cfg(not(windows))]
fn run(_: Args, _: FixtureService) -> ExitCode {
    eprintln!("news-fake-bureau serves a Windows named pipe and runs only on Windows");
    ExitCode::from(2)
}

#[cfg(windows)]
fn run(args: Args, svc: FixtureService) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("news-fake-bureau: {e}");
            return ExitCode::from(1);
        }
    };
    match rt.block_on(serve(args, svc)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("news-fake-bureau: {e}");
            ExitCode::from(1)
        }
    }
}

/// Serve the pipe as the current user, like the real service, until Ctrl-C (or killed). Every
/// client is admitted as Board. The first stdout line, printed once the pipe exists, is
/// `listening <pipe> <scenario>`.
#[cfg(windows)]
async fn serve(args: Args, svc: FixtureService) -> std::io::Result<()> {
    use news_hotline::{BoxFut, Peer, Service, accept_loop, serve_conn};
    use std::sync::Arc;
    use tokio::net::windows::named_pipe::NamedPipeServer;

    let sddl = news_win::sddl_for(&news_win::current_user_sid()?);
    let first = news_win::create_pipe(&args.pipe, &sddl, true)?;
    println!("listening {} {}", args.pipe, args.scenario.name());
    let accept = |server: NamedPipeServer| -> BoxFut<'static, NamedPipeServer> {
        Box::pin(async move {
            if let Err(e) = server.connect().await {
                eprintln!("news-fake-bureau: connect failed: {e}");
            }
            server
        })
    };
    let serve = move |conn: NamedPipeServer| {
        let svc: Arc<dyn Service> = Arc::new(svc.clone());
        tokio::spawn(serve_conn(conn, Peer::board(), svc));
    };
    let pipe = args.pipe.clone();
    let create = move || news_win::create_pipe(&pipe, &sddl, false);
    tokio::select! {
        () = accept_loop(first, accept, create, serve) => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    Ok(())
}
