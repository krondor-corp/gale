//! `gale sim show <run> [--replay] [--jobs N]`

use std::fmt;

use async_trait::async_trait;
use clap::Args;
use gale_match::{replay_sim, show_saved, MatchError, ReplayCheck, SavedSim};
use gale_semantic::SemanticStore;
use gale_store::SimRunId;

use super::render;
use crate::cli::op::Op;
use crate::cli::ops::embed::{build_embedder, EmbedderChoice, EmbedderError};
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Show {
    /// The run's or sweep's id (printed by `gale sim run` or `gale sim sweep`).
    pub run: i64,
    /// Rerun a run (not a sweep) from the stored pin, policies, seed and draws, and fail unless every result is bit-for-bit the stored one.
    #[arg(long)]
    pub replay: bool,
    /// Worker threads for `--replay` (0: one per CPU). Results do not depend on it.
    #[arg(long, default_value_t = 0)]
    pub jobs: usize,
    /// Embedding backend for `--replay`; it must be the one the run used.
    #[arg(long, value_enum, default_value_t = EmbedderChoice::Hash)]
    pub embedder: EmbedderChoice,
}

/// A saved run or sweep, and what a replay checked.
#[derive(Debug, serde::Serialize)]
pub struct ShowOutput {
    #[serde(flatten)]
    pub saved: SavedSim,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay: Option<ReplayCheck>,
}

#[derive(Debug, thiserror::Error)]
pub enum ShowError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Show {
    type Context = SemanticStore;
    type Output = ShowOutput;
    type Error = ShowError;

    async fn build_context(&self) -> Result<SemanticStore, Self::Error> {
        Ok(open_match_store()?)
    }

    async fn run(&self, store: SemanticStore) -> Result<Self::Output, Self::Error> {
        let id = SimRunId::new(self.run);
        if !self.replay {
            return Ok(ShowOutput {
                saved: show_saved(&store, id)?,
                replay: None,
            });
        }
        let embedder = build_embedder(self.embedder)?;
        let (report, check) = replay_sim(&store, embedder.as_ref(), id, self.jobs)?;
        Ok(ShowOutput {
            saved: SavedSim::Run(Box::new(report)),
            replay: Some(check),
        })
    }
}

impl fmt::Display for ShowOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.saved {
            SavedSim::Run(report) => render::report(f, report)?,
            SavedSim::Sweep(report) => render::sweep(f, report)?,
        }
        if let Some(check) = &self.replay {
            write!(
                f,
                "{} {}",
                ui::ok("replay identical:"),
                ui::dim(format!(
                    "{} results and {} kept draws, bit for bit",
                    check.results, check.draws
                ))
            )?;
        }
        Ok(())
    }
}
