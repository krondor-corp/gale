//! Opening the SQLite trait graph store (and semantic layer) under `$GALE_HOME`.

use gale_match::MatchError;
use gale_semantic::{SemanticError, SemanticStore};
use gale_store::{Database, StoreError};

use crate::context::paths::{self, PathsError};

#[derive(Debug, thiserror::Error)]
pub enum OpenStoreError {
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[derive(Debug, thiserror::Error)]
pub enum OpenSemanticStoreError {
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error(transparent)]
    Semantic(#[from] SemanticError),
}

#[derive(Debug, thiserror::Error)]
pub enum OpenMatchStoreError {
    #[error(transparent)]
    Open(#[from] OpenSemanticStoreError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

/// Open the existing `$GALE_HOME/gale.db` store.
pub fn open_store() -> Result<Database, OpenStoreError> {
    let home = paths::home_dir()?;
    let db = paths::db_path(&home);
    Ok(Database::open_existing(&db)?)
}

/// Open the existing `$GALE_HOME/gale.db` store with `sqlite-vec` loaded and
/// semantic tables migrated.
pub fn open_semantic_store() -> Result<SemanticStore, OpenSemanticStoreError> {
    let home = paths::home_dir()?;
    let db = paths::db_path(&home);
    Ok(SemanticStore::open_existing(&db)?)
}

/// Open the existing store with `sqlite-vec` loaded and the semantic and
/// match-run tables migrated.
pub fn open_match_store() -> Result<SemanticStore, OpenMatchStoreError> {
    let mut store = open_semantic_store()?;
    gale_match::migrate(store.db_mut())?;
    Ok(store)
}
