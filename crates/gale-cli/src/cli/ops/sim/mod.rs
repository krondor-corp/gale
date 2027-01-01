//! `gale sim <subcommand>` — policy what-ifs over the graph.
//!
//! - `gale sim run` — Monte Carlo over the pinned market under a policy
//!   (and a baseline), comparing applicant-optimal, school-optimal and
//!   welfare-max matchings; saved unless `--no-save`.
//! - `gale sim show <run> [--replay]` — a saved run, optionally rerun and
//!   checked bit for bit against what was stored.

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod render;
pub mod run;
pub mod show;

#[derive(Subcommand, Debug, Clone)]
pub enum Sim {
    /// Simulate a policy (against a baseline) over many draws and save the run.
    Run(run::Run),
    /// Show a saved run; `--replay` reruns it and checks it equals what was stored.
    Show(show::Show),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum SimOutput {
    Run(Box<run::RunOutput>),
    Show(Box<show::ShowOutput>),
}

#[derive(Debug, thiserror::Error)]
pub enum SimCmdError {
    #[error(transparent)]
    Run(#[from] run::RunError),
    #[error(transparent)]
    Show(#[from] show::ShowError),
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
            Sim::Show(c) => SimOutput::Show(Box::new(c.run(c.build_context().await?).await?)),
        })
    }
}

impl fmt::Display for SimOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimOutput::Run(o) => write!(f, "{o}"),
            SimOutput::Show(o) => write!(f, "{o}"),
        }
    }
}
