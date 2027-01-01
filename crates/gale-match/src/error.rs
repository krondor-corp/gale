//! Errors returned by `gale-match`.

use std::path::PathBuf;

use gale_engine::EngineError;
use gale_semantic::SemanticError;
use gale_store::{Revision, StoreError};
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
