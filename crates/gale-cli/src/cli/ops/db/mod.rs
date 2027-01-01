//! `gale db <subcommand>` — the SQLite knowledge graph.
//!
//! - `gale db path` — where the database lives (or would live).

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod path;

#[derive(Subcommand, Debug, Clone)]
pub enum Db {
    /// Print where the database lives: `$GALE_HOME/gale.db`.
    Path(path::Path),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum DbOutput {
    Path(path::PathOutput),
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Path(#[from] path::PathError),
}

#[async_trait]
impl Op for Db {
    type Context = ();
    type Output = DbOutput;
    type Error = DbError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            Db::Path(c) => DbOutput::Path(c.run(c.build_context().await?).await?),
        })
    }
}

impl fmt::Display for DbOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbOutput::Path(o) => write!(f, "{o}"),
        }
    }
}
