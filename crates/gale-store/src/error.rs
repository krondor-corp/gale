//! Error types for `gale-store`.

use std::path::PathBuf;

use thiserror::Error;

/// Errors returned by store operations.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database not found at {0}; run `gale db init` first")]
    DatabaseNotFound(PathBuf),

    #[error("invalid identifier for {field}: must be non-empty")]
    EmptyIdentifier { field: &'static str },

    #[error("invalid weight: {0} (must be a finite number)")]
    InvalidWeight(f64),

    #[error("node not found: {0}")]
    NodeNotFound(String),

    #[error(
        "node `{external_id}` already exists with kind `{existing}`, cannot change to `{incoming}`"
    )]
    NodeKindMismatch {
        external_id: String,
        existing: String,
        incoming: String,
    },

    #[error(
        "event `{0}` already exists with different content; events are immutable, \
         so send a correction as a new event with `payload.supersedes`"
    )]
    HistEventConflict(String),

    #[error("corrupt timestamp in database: `{raw}`")]
    CorruptTimestamp {
        raw: String,
        #[source]
        source: chrono::ParseError,
    },

    #[error("corrupt JSON in database: {source}")]
    CorruptJson {
        #[source]
        source: serde_json::Error,
    },

    #[error("corrupt {field} in database: `{raw}`")]
    CorruptEnum { field: &'static str, raw: String },

    #[error("ingest line {line}: {message}")]
    IngestLine { line: usize, message: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}
