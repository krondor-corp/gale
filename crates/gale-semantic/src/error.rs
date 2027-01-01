//! Error types for `gale-semantic`.

use gale_store::StoreError;
use thiserror::Error;

/// Errors returned by semantic embedding and similarity operations.
#[derive(Debug, Error)]
pub enum SemanticError {
    #[error("failed to register sqlite-vec auto-extension (SQLite error code {code})")]
    SqliteVecInit { code: i32 },

    #[error("sqlite-vec extension is not loaded on this connection; open via `SemanticStore` or call `register_sqlite_vec()` first")]
    SqliteVecNotLoaded,

    #[error("embedding dimensions must be positive, got {0}")]
    InvalidDimensions(usize),

    #[error("similarity weights must be finite, non-negative, and have a positive sum (got semantic={semantic}, graph={graph})")]
    InvalidWeights { semantic: f64, graph: f64 },

    #[error("vector dimension mismatch: expected {expected}, got {actual}")]
    DimensionMismatch { expected: usize, actual: usize },

    #[error("embedding vector contains non-finite values (NaN or infinity)")]
    NonFiniteVector,

    #[error("corrupt vector blob in database: {byte_len} bytes is not a multiple of 4")]
    CorruptVector { byte_len: usize },

    #[error("embedder error: {message}")]
    Embedder { message: String },

    #[error(transparent)]
    Store(#[from] StoreError),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}
