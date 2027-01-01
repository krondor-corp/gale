//! `gale sim <subcommand>` — policy what-ifs over the graph.
//!
//! - `gale sim run` — Monte Carlo over the pinned market under a policy
//!   (and a baseline), comparing applicant-optimal, school-optimal and
//!   welfare-max matchings; saved unless `--no-save`.
//! - `gale sim sweep` — the same over a grid of knob overrides, every point
//!   on the same draws; a table, optionally CSV, saved as one sweep.
//! - `gale sim show <run> [--replay]` — a saved run or sweep; a run can be
//!   rerun and checked bit for bit against what was stored.
//! - `gale sim compare <a> <b>` — two saved runs' kept draws diffed per
//!   applicant and per vacancy.

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod compare;
pub mod render;
pub mod run;
pub mod show;
pub mod sweep;

#[derive(Subcommand, Debug, Clone)]
pub enum Sim {
    /// Simulate a policy (against a baseline) over many draws and save the run.
    Run(run::Run),
    /// Sweep a grid of knobs (`--param hts_bonus=0:4:0.5`), every point on the same draws, and save it.
    Sweep(sweep::Sweep),
    /// Show a saved run or sweep; `--replay` reruns a run and checks it equals what was stored.
    Show(show::Show),
    /// Compare two saved runs' kept draws applicant by applicant and vacancy by vacancy.
    Compare(compare::Compare),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum SimOutput {
    Run(Box<run::RunOutput>),
    Sweep(Box<sweep::SweepOutput>),
    Show(Box<show::ShowOutput>),
    Compare(Box<compare::CompareOutput>),
}

#[derive(Debug, thiserror::Error)]
pub enum SimCmdError {
    #[error(transparent)]
    Run(#[from] run::RunError),
    #[error(transparent)]
    Sweep(#[from] sweep::SweepCmdError),
    #[error(transparent)]
    Show(#[from] show::ShowError),
    #[error(transparent)]
    Compare(#[from] compare::CompareError),
}

#[async_trait]
impl Op for Sim {
    type Context = ();
    type Output = SimOutput;
    type Error = SimCmdError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            Sim::Run(c) => SimOutput::Run(Box::new(c.run(c.build_context().await?).await?)),
            Sim::Sweep(c) => SimOutput::Sweep(Box::new(c.run(c.build_context().await?).await?)),
            Sim::Show(c) => SimOutput::Show(Box::new(c.run(c.build_context().await?).await?)),
            Sim::Compare(c) => SimOutput::Compare(Box::new(c.run(c.build_context().await?).await?)),
        })
    }
}

impl fmt::Display for SimOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimOutput::Run(o) => write!(f, "{o}"),
            SimOutput::Sweep(o) => write!(f, "{o}"),
            SimOutput::Show(o) => write!(f, "{o}"),
            SimOutput::Compare(o) => write!(f, "{o}"),
        }
    }
}
