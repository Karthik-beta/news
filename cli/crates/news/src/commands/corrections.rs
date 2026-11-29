//! `news corrections pull|show|resolve` (Errata, #21; Bureau §6.4, §8.10). `pull` (W) stores new reader
//! reports from the api, without the reader's e-mail; `show` (R) prints one; `resolve --action dismiss`
//! (W) closes one. `resolve --action update` is G tier: always gated here (Errata's publish step runs it).

use super::{Reply, database};
use crate::cli::CorrectionsCmd;
use news::errata;
use news_core::NewsResult;
use serde_json::json;

pub async fn run(cmd: CorrectionsCmd) -> NewsResult<Reply> {
    let (db, _) = database(2).await?;
    let now = chrono::Utc::now();
    match cmd {
        CorrectionsCmd::Pull => {
            let got = errata::pull(&db, &errata::HttpReports, now).await?;
            let mut reply = Reply::new(json!({"new": got.new, "known": got.known,
                                              "rejected": got.rejected.len()}));
            reply.warnings = got
                .rejected
                .iter()
                .map(|why| format!("skipped a record that is not a report: {why}"))
                .collect();
            Ok(reply)
        }
        CorrectionsCmd::Show { report } => Ok(Reply::new(errata::show(&db, &report).await?)),
        CorrectionsCmd::Resolve { report, .. } => {
            Ok(Reply::new(errata::dismiss(&db, &report, now).await?))
        }
    }
}
