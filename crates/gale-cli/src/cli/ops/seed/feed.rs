//! `gale seed feed` — replay a seeded world through the NYC DOE hiring
//! calendar as one ingest file and one history file per day.

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use clap::Args;
use gale_match::{BuildOptions, MatchPolicy, Scratch, ScratchError};
use gale_seed::{feed, load_world, Calendar, FeedConfig, FeedManifest, Matched, Matcher};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::version::BuildInfo;

#[derive(Args, Debug, Clone)]
pub struct Feed {
    /// Seed for the feed's random streams; the same seed gives the same bytes.
    #[arg(long)]
    pub seed: u64,
    /// First day (YYYY-MM-DD); its file also holds the world's schools and applicants.
    #[arg(long)]
    pub from: NaiveDate,
    /// Last day (YYYY-MM-DD), inclusive.
    #[arg(long)]
    pub to: NaiveDate,
    /// A world written by `gale seed world`.
    #[arg(long)]
    pub world: PathBuf,
    /// Directory to write `<date>.jsonl`, `<date>.history.jsonl` and
    /// `feed.json` into (created if missing).
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Debug, serde::Serialize)]
pub struct FeedOutput {
    pub out: PathBuf,
    #[serde(flatten)]
    pub manifest: FeedManifest,
}

#[derive(Debug, thiserror::Error)]
pub enum FeedError {
    #[error(transparent)]
    Seed(#[from] gale_seed::SeedError),
    #[error(transparent)]
    Scratch(#[from] ScratchError),
}

/// The feed's matcher: the DOE default policy on a scratch graph, so the
/// output depends on no `$GALE_HOME` setting.
struct FeedMatcher(Scratch);

impl Matcher for FeedMatcher {
    type Error = ScratchError;

    fn ingest(&mut self, at: DateTime<Utc>, jsonl: &str) -> Result<(), ScratchError> {
        self.0.ingest(at, jsonl)
    }

    fn run(&mut self, at: DateTime<Utc>) -> Result<Matched, ScratchError> {
        let run = self.0.run(at)?;
        Ok(Matched {
            pairs: run
                .pairs
                .into_iter()
                .map(|(a, v)| (a.to_string(), v.to_string()))
                .collect(),
            lists: run
                .lists
                .into_iter()
                .map(|(a, l)| (a.to_string(), l.iter().map(ToString::to_string).collect()))
                .collect(),
        })
    }
}

#[async_trait]
impl Op for Feed {
    type Context = ();
    type Output = FeedOutput;
    type Error = FeedError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        let (world, truth) = load_world(&self.world)?;
        let config = FeedConfig {
            seed: self.seed,
            from: self.from,
            to: self.to,
            source: format!("mock:gale-seed@{}", BuildInfo::new().short_hash()),
        };
        let mut matcher = FeedMatcher(Scratch::new(
            MatchPolicy::doe_default(),
            BuildOptions::default(),
        )?);
        let rendered = feed(&world, &truth, Calendar::vendored(), &config, &mut matcher)?;
        rendered.write_to(&self.out)?;
        Ok(FeedOutput {
            out: self.out.clone(),
            manifest: rendered.manifest,
        })
    }
}

impl fmt::Display for FeedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.manifest;
        writeln!(
            f,
            "{} {}",
            ui::ok(format!(
                "fed {} days, {} to {} (seed {}, world seed {})",
                m.days, m.from, m.to, m.seed, m.world_seed
            )),
            ui::ident(self.out.display().to_string())
        )?;
        writeln!(
            f,
            "  {}  {}  {}",
            ui::label("hiring days", &m.hiring_days.to_string()),
            ui::label("applicants", &m.applicants.to_string()),
            ui::label("vacancies", &m.vacancies.to_string()),
        )?;
        writeln!(
            f,
            "  {}  {}",
            ui::label("graph revisions", &m.graph_days.to_string()),
            ui::label("history revisions", &m.history_days.to_string()),
        )?;
        for (kind, n) in &m.events {
            writeln!(f, "  {:<16}{}", ui::dim(kind), n)?;
        }
        Ok(())
    }
}
