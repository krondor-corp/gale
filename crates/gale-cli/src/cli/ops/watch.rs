//! `gale watch [--interval <secs>] [--max-changes <n>] [match options]`
//!
//! Runs a match at the latest revision, then polls the store's revision
//! every `--interval` seconds; when it moves, re-runs and diffs against the
//! previous run. Each run is streamed as it happens (see [`ui::Emitter`]).

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use clap::Args;
use gale_match::{diff_runs, run_match, AsOf, MatchError, MatchPolicy, RunId};
use gale_semantic::SemanticStore;
use gale_store::{Revision, RevisionRecord, StoreError};

use crate::cli::op::Op;
use crate::cli::ops::diff::DiffOutput;
use crate::cli::ops::embed::{build_embedder, EmbedderError};
use crate::cli::ops::match_cmd::{MatchArgs, MatchOutput};
use crate::cli::ui::{self, Emitter};
use crate::context::policy::{load_policy, LoadPolicyError};
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Watch {
    /// Seconds between polls of the store revision.
    #[arg(long, default_value_t = 2.0)]
    pub interval: f64,
    /// Stop after re-running this many times (default: run until interrupted).
    #[arg(long)]
    pub max_changes: Option<usize>,
    #[command(flatten)]
    pub args: MatchArgs,
}

/// One streamed event.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Tick {
    /// The first run, at the revision the store was at when watching began.
    Baseline { run: Box<MatchOutput> },
    /// The graph changed: a new run, and its diff against the previous one.
    Changed {
        run: Box<MatchOutput>,
        diff: Box<DiffOutput>,
    },
}

/// What watching did, once it stops.
#[derive(Debug, serde::Serialize)]
pub struct WatchOutput {
    pub runs: Vec<RunId>,
    pub changes: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error("`--interval` must be a positive number of seconds, got {0}")]
    InvalidInterval(f64),
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Policy(#[from] LoadPolicyError),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Watch {
    type Context = (SemanticStore, MatchPolicy, Emitter);
    type Output = WatchOutput;
    type Error = WatchError;

    async fn build_context(&self) -> Result<Self::Context, Self::Error> {
        if !(self.interval.is_finite() && self.interval > 0.0) {
            return Err(WatchError::InvalidInterval(self.interval));
        }
        Ok((
            open_match_store()?,
            load_policy(self.args.policy.as_deref())?,
            Emitter,
        ))
    }

    async fn run(
        &self,
        (mut store, policy, emitter): Self::Context,
    ) -> Result<Self::Output, Self::Error> {
        let embedder = build_embedder(self.args.embedder)?;
        let request = self.args.request(AsOf::Latest, policy);
        let interval = Duration::from_secs_f64(self.interval);

        let first = run_match(&mut store, embedder.as_ref(), &request, Utc::now())?;
        let mut seen: Revision = first.run.pin.revision;
        let mut previous = first.run.id;
        let mut runs = vec![previous];
        emitter.emit(&Tick::Baseline {
            run: Box::new(MatchOutput { run: first }),
        });

        let mut changes = 0;
        while self.max_changes.is_none_or(|max| changes < max) {
            tokio::time::sleep(interval).await;
            let latest = RevisionRecord::latest(store.db())?;
            if latest == seen {
                continue;
            }
            let next = run_match(&mut store, embedder.as_ref(), &request, Utc::now())?;
            seen = next.run.pin.revision;
            let diff = diff_runs(store.db(), previous, next.run.id)?;
            previous = next.run.id;
            runs.push(previous);
            changes += 1;
            emitter.emit(&Tick::Changed {
                run: Box::new(MatchOutput { run: next }),
                diff: Box::new(DiffOutput { diff }),
            });
        }
        Ok(WatchOutput { runs, changes })
    }
}

impl fmt::Display for Tick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tick::Baseline { run } => {
                writeln!(f, "{}", ui::dim("watching; baseline run:"))?;
                write!(f, "{run}")
            }
            Tick::Changed { run, diff } => {
                writeln!(
                    f,
                    "{}",
                    ui::dim(format!(
                        "the graph changed (revision {}); re-ran:",
                        run.run.run.pin.revision
                    ))
                )?;
                writeln!(f, "{run}")?;
                write!(f, "{diff}")
            }
        }
    }
}

impl fmt::Display for WatchOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids: Vec<String> = self.runs.iter().map(ToString::to_string).collect();
        write!(
            f,
            "{}",
            ui::dim(format!(
                "stopped after {} change(s); runs {}",
                self.changes,
                ids.join(", ")
            ))
        )
    }
}
