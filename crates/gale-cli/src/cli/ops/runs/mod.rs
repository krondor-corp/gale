//! `gale runs <subcommand>` — stored match runs.
//!
//! - `gale runs list` — every run, oldest first.
//! - `gale runs show <id>` — one run: its summary and every assignment.

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod list;
pub mod show;

#[derive(Subcommand, Debug, Clone)]
pub enum Runs {
    /// List stored match runs.
    List(list::List),
    /// Show one run: its summary and every assignment.
    Show(show::Show),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum RunsOutput {
    List(list::ListOutput),
    Show(Box<show::ShowOutput>),
}

#[derive(Debug, thiserror::Error)]
pub enum RunsError {
    #[error(transparent)]
    List(#[from] list::ListError),
    #[error(transparent)]
    Show(#[from] show::ShowError),
}

#[async_trait]
impl Op for Runs {
    type Context = ();
    type Output = RunsOutput;
    type Error = RunsError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            Runs::List(c) => RunsOutput::List(c.run(c.build_context().await?).await?),
            Runs::Show(c) => RunsOutput::Show(Box::new(c.run(c.build_context().await?).await?)),
        })
    }
}

impl fmt::Display for RunsOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunsOutput::List(o) => write!(f, "{o}"),
            RunsOutput::Show(o) => write!(f, "{o}"),
        }
    }
}
