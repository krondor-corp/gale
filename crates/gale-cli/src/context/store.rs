//! Opening the SQLite trait graph store under `$GALE_HOME`.

use gale_match::MatchError;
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
pub enum OpenMatchStoreError {
    #[error(transparent)]
    Open(#[from] OpenStoreError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

/// Open the existing `$GALE_HOME/gale.db` store.
pub fn open_store() -> Result<Database, OpenStoreError> {
    let home = paths::home_dir()?;
    let db = paths::db_path(&home);
    Ok(Database::open_existing(&db)?)
}

/// Open the existing store with the match-run tables migrated.
pub fn open_match_store() -> Result<Database, OpenMatchStoreError> {
    let mut store = open_store()?;
    gale_match::migrate(&mut store)?;
    Ok(store)
}
