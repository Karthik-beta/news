//! `news corrections pull|show|resolve` (Errata, #21; Bureau §6.4, §8.10). `show` (R) prints one stored
//! report; `resolve --action dismiss` (W) closes one. `pull` is gated here: the report listing needs the
//! write-API key, which only Errata's own `pull` step reads (Bureau §9.3), so the terminal form refuses
//! before it opens anything. `resolve --action update` is G tier: always gated here (Errata's publish
//! step runs it).

use super::{Reply, database};
use crate::cli::CorrectionsCmd;
use news::errata;
use news_core::{NewsError, NewsResult};

pub async fn run(cmd: CorrectionsCmd) -> NewsResult<Reply> {
    match cmd {
        CorrectionsCmd::Pull => Err(pull_gated()),
        CorrectionsCmd::Show { report } => {
            let (db, _) = database(2).await?;
            Ok(Reply::new(errata::show(&db, &report).await?))
        }
        CorrectionsCmd::Resolve { report, .. } => {
            let (db, _) = database(2).await?;
            Ok(Reply::new(
                errata::dismiss(&db, &report, chrono::Utc::now()).await?,
            ))
        }
    }
}

fn pull_gated() -> NewsError {
    NewsError::gated(
        "`news corrections pull` needs the write-API key, so it runs only as Errata's pull step",
    )
    .with_hint("start Errata from Board; its first step pulls the reports (Bureau §9.3)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pull_from_the_terminal_is_gated_and_never_reads_the_key() {
        let before = news_core::secrets::write_api_key_reads();
        let Err(err) = run(CorrectionsCmd::Pull).await else {
            panic!("the terminal's pull was not refused");
        };
        assert_eq!(err.code, news_core::ErrorCode::Gated);
        assert!(err.hint.as_deref().unwrap_or("").contains("Board"));
        assert_eq!(news_core::secrets::write_api_key_reads(), before);
    }
}
