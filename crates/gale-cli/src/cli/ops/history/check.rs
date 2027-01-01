//! `gale history check` — which hiring-history event kinds exist, how many,
//! over which dates, and what the missing kinds rule out.

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_doe::{history, HistoryGap};
use gale_store::{Database, HistCoverage, StoreError};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_store, OpenStoreError};

#[derive(Args, Debug, Clone)]
pub struct Check {}

#[derive(Debug, serde::Serialize)]
pub struct CheckOutput {
    #[serde(flatten)]
    pub coverage: HistCoverage,
    pub gaps: Vec<HistoryGap>,
}

#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error(transparent)]
    Open(#[from] OpenStoreError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[async_trait]
impl Op for Check {
    type Context = Database;
    type Output = CheckOutput;
    type Error = CheckError;

    async fn build_context(&self) -> Result<Database, Self::Error> {
        Ok(open_store()?)
    }

    async fn run(&self, db: Database) -> Result<Self::Output, Self::Error> {
        let coverage = HistCoverage::read(&db)?;
        let gaps = history::gaps(&coverage);
        Ok(CheckOutput { coverage, gaps })
    }
}

fn date(ts: Option<DateTime<Utc>>) -> String {
    ts.map_or_else(|| "-".to_string(), |t| t.format("%Y-%m-%d").to_string())
}

impl fmt::Display for CheckOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = &self.coverage;
        let range = if c.total == 0 {
            String::new()
        } else {
            format!(", {} to {}", date(c.first), date(c.last))
        };
        writeln!(f, "{} events{range}", ui::ident(c.total.to_string()))?;
        for k in &c.kinds {
            let kind = format!("{:<15}", k.kind.as_str());
            let line = if k.count == 0 {
                ui::dim(format!("  {kind} {:>7}", 0))
            } else {
                let corrections = if k.corrections == 0 {
                    String::new()
                } else {
                    ui::dim(format!("  ({} corrections)", k.corrections))
                };
                format!(
                    "  {} {:>7}  {} to {}{corrections}",
                    ui::rel(kind),
                    k.count,
                    date(k.first),
                    date(k.last)
                )
            };
            writeln!(f, "{line}")?;
        }
        if self.gaps.is_empty() {
            return write!(f, "{}", ui::ok("every event kind is present"));
        }
        write!(
            f,
            "{}",
            ui::warn(format!("missing kinds ({}):", self.gaps.len()))
        )?;
        for gap in &self.gaps {
            write!(
                f,
                "\n  {} {}",
                ui::warn(format!("{:<15}", gap.kind.as_str())),
                gap.means
            )?;
        }
        Ok(())
    }
}
