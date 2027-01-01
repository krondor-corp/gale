//! `gale db init` — create `$GALE_HOME/gale.db`, enable WAL mode, and apply migrations.

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use clap::Args;
use gale_store::{Database, Revision, RevisionRecord, StoreError};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::paths::{self, PathsError};

#[derive(Args, Debug, Clone)]
pub struct Init;

#[derive(Debug, serde::Serialize)]
pub struct InitOutput {
    pub db: PathBuf,
    pub created: bool,
    pub schema_version: i64,
    pub revision: Revision,
}

#[derive(Debug, thiserror::Error)]
pub enum InitError {
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[async_trait]
impl Op for Init {
    type Context = PathBuf;
    type Output = InitOutput;
    type Error = InitError;

    async fn build_context(&self) -> Result<PathBuf, Self::Error> {
        Ok(paths::home_dir()?)
    }

    async fn run(&self, home: PathBuf) -> Result<Self::Output, Self::Error> {
        let db_path = paths::db_path(&home);
        let created = !db_path.exists();
        let db = Database::open(&db_path)?;
        let schema_version = db.schema_version()?;
        let revision = RevisionRecord::latest(&db)?;
        Ok(InitOutput {
            db: db_path,
            created,
            schema_version,
            revision,
        })
    }
}

impl fmt::Display for InitOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = if self.created {
            ui::ok("initialized")
        } else {
            ui::dim("already initialized")
        };
        write!(
            f,
            "{status} {} {}",
            ui::ident(self.db.display().to_string()),
            ui::dim(format!(
                "(schema v{}, revision {})",
                self.schema_version, self.revision
            ))
        )
    }
}
