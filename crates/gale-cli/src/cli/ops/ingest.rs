//! `gale ingest <file.jsonl>` — apply a JSONL batch of nodes, edges, and attributes
//! as a single revision, idempotent on `external_id`.

use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_store::{ingest_reader, Database, IngestOptions, IngestReport, StoreError};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_store, OpenStoreError};

#[derive(Args, Debug, Clone)]
pub struct Ingest {
    /// Path to a JSONL file (`-` to read from stdin).
    pub file: PathBuf,
    /// Default provenance recorded on traits that omit `source`.
    #[arg(long, default_value = "ingest")]
    pub source: String,
    /// Effective UTC timestamp for this batch (RFC 3339, defaults to now).
    #[arg(long)]
    pub at: Option<DateTime<Utc>>,
}

#[derive(Debug, serde::Serialize)]
pub struct IngestOutput {
    pub file: String,
    #[serde(flatten)]
    pub report: IngestReport,
}

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error(transparent)]
    Open(#[from] OpenStoreError),
    #[error("could not read {path}: {source}")]
    ReadFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[async_trait]
impl Op for Ingest {
    type Context = Database;
    type Output = IngestOutput;
    type Error = IngestError;

    async fn build_context(&self) -> Result<Database, Self::Error> {
        Ok(open_store()?)
    }

    async fn run(&self, mut db: Database) -> Result<Self::Output, Self::Error> {
        let at = self.at.unwrap_or_else(Utc::now);
        let file_label = self.file.display().to_string();
        let options =
            IngestOptions::new(&self.source, at).with_summary(format!("ingest {file_label}"));

        let report = if self.file == Path::new("-") {
            let stdin = std::io::stdin();
            let lock = stdin.lock();
            ingest_reader(&mut db, lock, &options)?
        } else {
            let file = File::open(&self.file).map_err(|source| IngestError::ReadFile {
                path: self.file.clone(),
                source,
            })?;
            ingest_reader(&mut db, BufReader::new(file), &options)?
        };

        Ok(IngestOutput {
            file: file_label,
            report,
        })
    }
}

impl fmt::Display for IngestOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = &self.report;
        let status = if r.changed {
            ui::ok(format!("ingested (revision {})", r.revision))
        } else {
            ui::dim(format!("no changes (revision {})", r.revision))
        };
        writeln!(f, "{status} {}", ui::ident(&self.file))?;
        write!(
            f,
            "  {}  {}  {}  {}",
            ui::label(
                "nodes",
                &format!("+{} ~{}", r.nodes_created, r.nodes_updated)
            ),
            ui::label(
                "edges",
                &format!(
                    "+{} ~{} -{}",
                    r.edges_created, r.edges_replaced, r.edges_closed
                )
            ),
            ui::label(
                "attrs",
                &format!(
                    "+{} ~{} -{}",
                    r.attrs_created, r.attrs_replaced, r.attrs_closed
                )
            ),
            ui::label("unchanged", &r.unchanged.to_string()),
        )
    }
}
