//! Errors returned by `gale-match`.

use std::path::PathBuf;

use gale_engine::EngineError;
use gale_semantic::SemanticError;
use gale_sim::SimError;
use gale_store::{Revision, SimMatching, SimRunId, SimRunKind, StoreError};
use thiserror::Error;

use crate::run::RunId;

#[derive(Debug, Error)]
pub enum MatchError {
    #[error("could not read policy {path}")]
    PolicyFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid policy TOML: {0}")]
    PolicyToml(#[source] toml::de::Error),

    #[error("policy weight `{key}` must be finite, got {weight}")]
    PolicyWeight { key: &'static str, weight: f64 },

    #[error("`{0}` is neither a revision number nor an RFC 3339 timestamp")]
    InvalidAsOf(String),

    #[error("the store is empty at {0}; ingest something first")]
    EmptyStore(String),

    #[error("revision {requested} does not exist (latest is {latest})")]
    NoSuchRevision {
        requested: Revision,
        latest: Revision,
    },

    #[error("run {0} not found; see `gale runs list`")]
    RunNotFound(RunId),

    #[error("`{participant}` is neither an applicant nor a vacancy in run {run}")]
    NotInRun { run: RunId, participant: String },

    #[error("sim run {0} not found")]
    SimRunNotFound(SimRunId),

    #[error("sim run {run} is a {kind}, not a {expected}")]
    SimRunKind {
        run: SimRunId,
        kind: SimRunKind,
        expected: SimRunKind,
    },

    #[error(
        "policy `{policy}` and baseline `{baseline}` score pairs differently; \
         they may differ only in `[sim] hts_bonus` and `[school] excessed_priority`"
    )]
    SimWorldsDiffer { policy: String, baseline: String },

    #[error(
        "sim run {run} cannot be replayed: its world hashed {stored}, the graph now gives {now}"
    )]
    SimWorldChanged {
        run: SimRunId,
        stored: String,
        now: String,
    },

    #[error("replay of sim run {run} differs from the stored run: {}", differences.join("; "))]
    ReplayMismatch {
        run: SimRunId,
        differences: Vec<String>,
    },

    #[error("sim runs {a} and {b} are of different worlds, so cannot be compared")]
    SimCompareWorlds { a: SimRunId, b: SimRunId },

    #[error("sim runs {a} and {b} kept different draws, so cannot be compared draw by draw")]
    SimCompareDraws { a: SimRunId, b: SimRunId },

    #[error("sim run {run} kept no {matching} draws; rerun it with `--keep-draws`")]
    SimNoKeptDraws {
        run: SimRunId,
        matching: SimMatching,
    },

    #[error(transparent)]
    Sim(#[from] SimError),

    #[error("corrupt match run data: {0}")]
    Corrupt(String),

    #[error(transparent)]
    Engine(#[from] EngineError),

    #[error(transparent)]
    Semantic(#[from] SemanticError),

    #[error(transparent)]
    Store(#[from] StoreError),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}
