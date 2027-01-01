//! `gale history <subcommand>` — load and inspect dated hiring-history events.

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod check;
pub mod ingest;

#[derive(Subcommand, Debug, Clone)]
pub enum History {
    /// Load dated hiring events from a JSONL file as one revision, idempotent on `external_id`.
    Ingest(ingest::Ingest),
    /// Report which event kinds exist, their counts and date ranges, and what missing kinds rule out.
    Check(check::Check),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum HistoryOutput {
    Ingest(ingest::IngestOutput),
    Check(check::CheckOutput),
}

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error(transparent)]
    Ingest(#[from] ingest::IngestError),
    #[error(transparent)]
    Check(#[from] check::CheckError),
}

#[async_trait]
impl Op for History {
    type Context = ();
    type Output = HistoryOutput;
    type Error = HistoryError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            History::Ingest(c) => HistoryOutput::Ingest(c.run(c.build_context().await?).await?),
            History::Check(c) => HistoryOutput::Check(c.run(c.build_context().await?).await?),
        })
    }
}

impl fmt::Display for HistoryOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HistoryOutput::Ingest(o) => write!(f, "{o}"),
            HistoryOutput::Check(o) => write!(f, "{o}"),
        }
    }
}
