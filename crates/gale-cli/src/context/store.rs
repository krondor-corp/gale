//! Opening the SQLite trait graph store under `$GALE_HOME`.

use gale_store::{Database, StoreError};

use crate::context::paths::{self, PathsError};

#[derive(Debug, thiserror::Error)]
pub enum OpenStoreError {
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Open the existing `$GALE_HOME/gale.db` store.
pub fn open_store() -> Result<Database, OpenStoreError> {
    let home = paths::home_dir()?;
    let db = paths::db_path(&home);
    Ok(Database::open_existing(&db)?)
}
