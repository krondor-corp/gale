//! `gale sim run --policy <toml> [--baseline <toml>] [--as-of <ts|rev>] [--draws N] [--seed S] [--jobs N] [--welfare-weights a,s] [--save|--no-save] [--keep-draws]`

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use chrono::Utc;
use clap::Args;
use gale_match::{run_sim, AsOf, MatchError, SimOutcome, SimPolicyFile, SimRequest};
use gale_semantic::SemanticStore;
use gale_sim::WelfareWeights;

use super::render;
use crate::cli::op::Op;
use crate::cli::ops::embed::{build_embedder, EmbedderChoice, EmbedderError};
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Run {
    /// Simulation policy TOML: match weights plus an optional `[sim]` table (`hts_bonus`, `taste_noise`).
    #[arg(long, value_name = "FILE")]
    pub policy: PathBuf,
    /// Baseline policy TOML, run on the same draws; it must score pairs like `--policy`.
    #[arg(long, value_name = "FILE")]
    pub baseline: Option<PathBuf>,
    /// Read the graph at a revision number (`12`) or an RFC 3339 timestamp (default: latest).
    #[arg(long, value_name = "TS|REV")]
    pub as_of: Option<AsOf>,
    /// Number of Monte Carlo draws.
    #[arg(long, default_value_t = 100)]
    pub draws: u32,
    /// Seed of the draws' taste noise; stored with the run.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
    /// Worker threads (0: one per CPU). Results do not depend on it.
    #[arg(long, default_value_t = 0)]
    pub jobs: usize,
    /// Applicant and school weights of welfare, each side's utility scaled to unit variance first.
    #[arg(long, value_name = "A,S", default_value = "1,1")]
    pub welfare_weights: WelfareWeights,
    /// Store the run (the default).
    #[arg(long, overrides_with = "no_save")]
    pub save: bool,
    /// Do not store the run.
    #[arg(long, overrides_with = "save")]
    pub no_save: bool,
    /// Store every draw's matchings of the policy in `sim_draw`.
    #[arg(long)]
    pub keep_draws: bool,
    /// Embedding backend whose stored vectors give semantic similarity.
    #[arg(long, value_enum, default_value_t = EmbedderChoice::Hash)]
    pub embedder: EmbedderChoice,
}

/// A fresh run, saved unless `--no-save`.
#[derive(Debug, serde::Serialize)]
pub struct RunOutput {
    #[serde(flatten)]
    pub outcome: SimOutcome,
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Run {
    type Context = (SemanticStore, SimRequest);
    type Output = RunOutput;
    type Error = RunError;

    async fn build_context(&self) -> Result<Self::Context, Self::Error> {
        let request = SimRequest {
            as_of: self.as_of.unwrap_or_default(),
            policy: SimPolicyFile::load(&self.policy)?,
            baseline: self
                .baseline
                .as_deref()
                .map(SimPolicyFile::load)
                .transpose()?,
            seed: self.seed,
            draws: self.draws,
            jobs: self.jobs,
            welfare_weights: self.welfare_weights,
            keep_draws: self.keep_draws,
            save: !self.no_save,
        };
        Ok((open_match_store()?, request))
    }

    async fn run(&self, (mut store, request): Self::Context) -> Result<Self::Output, Self::Error> {
        let embedder = build_embedder(self.embedder)?;
        let outcome = run_sim(&mut store, embedder.as_ref(), &request, Utc::now())?;
        Ok(RunOutput { outcome })
    }
}

impl fmt::Display for RunOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let report = &self.outcome.report;
        render::report(f, report)?;
        for issue in self.outcome.issues.iter().take(render::PREVIEW) {
            writeln!(
                f,
                "  {} {}",
                ui::ident(issue.node.as_str()),
                ui::dim(&issue.problem)
            )?;
        }
        if let Some(id) = report.run {
            write!(
                f,
                "{}",
                ui::dim(format!(
                    "show with `gale sim show {id}`, rerun and compare with `gale sim show {id} --replay`"
                ))
            )?;
        }
        Ok(())
    }
}
