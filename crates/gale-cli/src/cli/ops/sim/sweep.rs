//! `gale sim sweep --policy <toml> --param name=start:stop:step [--param …] [--as-of <ts|rev>] [--draws N] [--seed S] [--jobs N] [--welfare-max] [--welfare-weights a,s] [--out FILE] [--save|--no-save]`

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use chrono::Utc;
use clap::Args;
use gale_match::{run_sweep, AsOf, MatchError, SimPolicyFile, SweepOutcome, SweepRequest};
use gale_semantic::SemanticStore;
use gale_sim::{Axis, Grid, SweepError, WelfareWeights};

use super::render;
use crate::cli::op::Op;
use crate::cli::ops::embed::{build_embedder, EmbedderChoice, EmbedderError};
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Sweep {
    /// Base simulation policy TOML; each grid point overrides its knobs.
    #[arg(long, value_name = "FILE")]
    pub policy: PathBuf,
    /// A swept knob: `name=start:stop:step` (both ends included) or `name=a,b,…`; repeat for a grid.
    #[arg(long = "param", value_name = "NAME=RANGE", required = true)]
    pub params: Vec<Axis>,
    /// Read the graph at a revision number (`12`) or an RFC 3339 timestamp (default: latest).
    #[arg(long, value_name = "TS|REV")]
    pub as_of: Option<AsOf>,
    /// Number of Monte Carlo draws at every point.
    #[arg(long, default_value_t = 100)]
    pub draws: u32,
    /// Seed of the draws' taste noise, shared by every point; stored with the sweep.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
    /// Worker threads (0: one per CPU). Results do not depend on it.
    #[arg(long, default_value_t = 0)]
    pub jobs: usize,
    /// Also solve for the welfare-max matching in every draw (slow on large markets).
    #[arg(long)]
    pub welfare_max: bool,
    /// Applicant and school weights of welfare, each side's utility scaled to unit variance first.
    #[arg(long, value_name = "A,S", default_value = "1,1")]
    pub welfare_weights: WelfareWeights,
    /// Write the sweep as CSV, one row per grid point.
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
    /// Store the sweep (the default).
    #[arg(long, overrides_with = "no_save")]
    pub save: bool,
    /// Do not store the sweep.
    #[arg(long, overrides_with = "save")]
    pub no_save: bool,
    /// Embedding backend whose stored vectors give semantic similarity.
    #[arg(long, value_enum, default_value_t = EmbedderChoice::Hash)]
    pub embedder: EmbedderChoice,
}

/// A fresh sweep, saved unless `--no-save`, and where its CSV went.
#[derive(Debug, serde::Serialize)]
pub struct SweepOutput {
    #[serde(flatten)]
    pub outcome: SweepOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub csv: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum SweepCmdError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Grid(#[from] SweepError),
    #[error(transparent)]
    Match(#[from] MatchError),
    #[error("could not write {path}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[async_trait]
impl Op for Sweep {
    type Context = (SemanticStore, SweepRequest);
    type Output = SweepOutput;
    type Error = SweepCmdError;

    async fn build_context(&self) -> Result<Self::Context, Self::Error> {
        let request = SweepRequest {
            as_of: self.as_of.unwrap_or_default(),
            policy: SimPolicyFile::load(&self.policy)?,
            grid: Grid::new(self.params.clone())?,
            seed: self.seed,
            draws: self.draws,
            jobs: self.jobs,
            welfare_max: self.welfare_max,
            welfare_weights: self.welfare_weights,
            save: !self.no_save,
        };
        Ok((open_match_store()?, request))
    }

    async fn run(&self, (mut store, request): Self::Context) -> Result<Self::Output, Self::Error> {
        let embedder = build_embedder(self.embedder)?;
        let outcome = run_sweep(&mut store, embedder.as_ref(), &request, Utc::now())?;
        if let Some(path) = &self.out {
            std::fs::write(path, outcome.report.csv()).map_err(|source| SweepCmdError::Write {
                path: path.clone(),
                source,
            })?;
        }
        Ok(SweepOutput {
            outcome,
            csv: self.out.clone(),
        })
    }
}

impl fmt::Display for SweepOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let report = &self.outcome.report;
        render::sweep(f, report)?;
        for issue in self.outcome.issues.iter().take(render::PREVIEW) {
            writeln!(
                f,
                "  {} {}",
                ui::ident(issue.node.as_str()),
                ui::dim(&issue.problem)
            )?;
        }
        if let Some(path) = &self.csv {
            writeln!(
                f,
                "{} {}",
                ui::ok("wrote"),
                ui::ident(path.display().to_string())
            )?;
        }
        if let Some(id) = report.run {
            write!(f, "{}", ui::dim(format!("show with `gale sim show {id}`")))?;
        }
        Ok(())
    }
}
