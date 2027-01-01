//! `gale db path` — where the database lives. A stub until
//! `gale-store` lands: it resolves the path, it doesn't open or
//! create the file.

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use clap::Args;

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::paths::{self, PathsError};

#[derive(Args, Debug, Clone)]
pub struct Path;

#[derive(Debug, serde::Serialize)]
pub struct PathOutput {
    pub home: PathBuf,
    pub db: PathBuf,
    pub exists: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error(transparent)]
    Paths(#[from] PathsError),
}

#[async_trait]
impl Op for Path {
    /// The resolved `$GALE_HOME`.
    type Context = PathBuf;
    type Output = PathOutput;
    type Error = PathError;

    async fn build_context(&self) -> Result<PathBuf, Self::Error> {
        Ok(paths::home_dir()?)
    }

    async fn run(&self, home: PathBuf) -> Result<Self::Output, Self::Error> {
        let db = paths::db_path(&home);
        let exists = db.exists();
        Ok(PathOutput { home, db, exists })
    }
}

impl fmt::Display for PathOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", ui::ident(self.db.display().to_string()))?;
        if !self.exists {
            write!(f, " {}", ui::dim("(not created yet)"))?;
        }
        Ok(())
    }
}
