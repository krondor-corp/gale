//! `gale trait <subcommand>` — set, unset, or show traits on a node.

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod set;
pub mod show;
pub mod unset;

#[derive(Subcommand, Debug, Clone)]
pub enum Trait {
    /// Set an edge trait (`<node> <rel> <dst>`) or scalar attribute (`<node> <key> --value <JSON>`).
    Set(set::Set),
    /// Close an open edge trait (`<node> <rel> <dst>`) or scalar attribute (`<node> <key>`).
    Unset(unset::Unset),
    /// Show scalar attributes and outgoing trait edges on a node.
    Show(show::Show),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum TraitOutput {
    Set(set::SetOutput),
    Unset(unset::UnsetOutput),
    Show(show::ShowOutput),
}

#[derive(Debug, thiserror::Error)]
pub enum TraitError {
    #[error(transparent)]
    Set(#[from] set::SetError),
    #[error(transparent)]
    Unset(#[from] unset::UnsetError),
    #[error(transparent)]
    Show(#[from] show::ShowError),
}

#[async_trait]
impl Op for Trait {
    type Context = ();
    type Output = TraitOutput;
    type Error = TraitError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            Trait::Set(c) => TraitOutput::Set(c.run(c.build_context().await?).await?),
            Trait::Unset(c) => TraitOutput::Unset(c.run(c.build_context().await?).await?),
            Trait::Show(c) => TraitOutput::Show(c.run(c.build_context().await?).await?),
        })
    }
}

impl fmt::Display for TraitOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TraitOutput::Set(o) => write!(f, "{o}"),
            TraitOutput::Unset(o) => write!(f, "{o}"),
            TraitOutput::Show(o) => write!(f, "{o}"),
        }
    }
}
