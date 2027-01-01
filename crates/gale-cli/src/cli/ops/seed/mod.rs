//! `gale seed <subcommand>` — deterministic mock data.
//!
//! - `gale seed world` — a mock NYC hiring world as ingest JSONL.
//! - `gale seed feed` — that world replayed through the hiring calendar, day by day.
//! - `gale seed scenario` — a planted scenario with a known right answer.

use std::fmt;

use async_trait::async_trait;
use clap::Subcommand;

use crate::cli::op::Op;

pub mod feed;
pub mod scenario;
pub mod world;

#[derive(Subcommand, Debug, Clone)]
pub enum Seed {
    /// Generate a deterministic mock NYC hiring world (applicants, schools,
    /// vacancies, template statements) as `gale ingest` JSONL.
    World(world::World),
    /// Replay a world through the NYC DOE hiring calendar: one ingest file
    /// and one history file per day, with hires made by the matcher.
    Feed(feed::Feed),
    /// Write a planted scenario with a known right answer (ingest rows,
    /// expect.json, truth.json), or list them with `--list`.
    Scenario(scenario::Scenario),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum SeedOutput {
    World(world::WorldOutput),
    Feed(feed::FeedOutput),
    Scenario(scenario::ScenarioOutput),
}

#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error(transparent)]
    World(#[from] world::WorldError),
    #[error(transparent)]
    Feed(#[from] feed::FeedError),
    #[error(transparent)]
    Scenario(#[from] scenario::ScenarioError),
}

#[async_trait]
impl Op for Seed {
    type Context = ();
    type Output = SeedOutput;
    type Error = SeedError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            Seed::World(c) => SeedOutput::World(c.run(c.build_context().await?).await?),
            Seed::Feed(c) => SeedOutput::Feed(c.run(c.build_context().await?).await?),
            Seed::Scenario(c) => SeedOutput::Scenario(c.run(c.build_context().await?).await?),
        })
    }
}

impl fmt::Display for SeedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeedOutput::World(o) => write!(f, "{o}"),
            SeedOutput::Feed(o) => write!(f, "{o}"),
            SeedOutput::Scenario(o) => write!(f, "{o}"),
        }
    }
}
