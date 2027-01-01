//! `gale graph <subcommand>` — inspect the knowledge graph.

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod show;

#[derive(Subcommand, Debug, Clone)]
pub enum Graph {
    /// Show a node's attributes and neighborhood in the graph (optionally `--as-of`).
    Show(show::Show),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum GraphOutput {
    Show(show::ShowOutput),
}

#[derive(Debug, thiserror::Error)]
pub enum GraphError {
    #[error(transparent)]
    Show(#[from] show::ShowError),
}

#[async_trait]
impl Op for Graph {
    type Context = ();
    type Output = GraphOutput;
    type Error = GraphError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            Graph::Show(c) => GraphOutput::Show(c.run(c.build_context().await?).await?),
        })
    }
}

impl fmt::Display for GraphOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphOutput::Show(o) => write!(f, "{o}"),
        }
    }
}
