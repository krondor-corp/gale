//! `gale history ingest <file.jsonl>` — load dated hiring events as a single
//! revision, idempotent on each event's `external_id`.

use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_store::{
    ingest_history_reader, Database, HistoryIngestOptions, HistoryIngestReport, StoreError,
};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_store, OpenStoreError};

#[derive(Args, Debug, Clone)]
pub struct Ingest {
    /// Path to a history JSONL file (`-` to read from stdin).
    pub file: PathBuf,
    /// Provenance recorded on events that omit `source`
    /// (defaults to `doe:<file name>`; the mock feed passes `mock:gale-seed@<sha>`).
    #[arg(long)]
    pub source: Option<String>,
    /// UTC timestamp the revision is stamped with (RFC 3339, defaults to now).
    /// Replaying dated files, pass the day, as for `gale ingest --at`.
    #[arg(long)]
    pub at: Option<DateTime<Utc>>,
}

#[derive(Debug, serde::Serialize)]
pub struct IngestOutput {
    pub file: String,
    pub source: String,
    #[serde(flatten)]
    pub report: HistoryIngestReport,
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
        let file_label = self.file.display().to_string();
        let source = self.source.clone().unwrap_or_else(|| {
            let name = self
                .file
                .file_name()
                .map_or_else(|| file_label.clone(), |n| n.to_string_lossy().into_owned());
            format!("doe:{name}")
        });
        let options = HistoryIngestOptions::new(&source, self.at.unwrap_or_else(Utc::now))
            .with_summary(format!("history ingest {file_label}"));

        let report = if self.file == Path::new("-") {
            ingest_history_reader(&mut db, std::io::stdin().lock(), &options)?
        } else {
            let file = File::open(&self.file).map_err(|source| IngestError::ReadFile {
                path: self.file.clone(),
                source,
            })?;
            ingest_history_reader(&mut db, BufReader::new(file), &options)?
        };

        Ok(IngestOutput {
            file: file_label,
            source,
            report,
        })
    }
}

impl fmt::Display for IngestOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = &self.report;
        let status = if r.changed {
            ui::ok(format!("ingested history (revision {})", r.revision))
        } else {
            ui::dim(format!("no changes (revision {})", r.revision))
        };
        writeln!(f, "{status} {}", ui::ident(&self.file))?;
        write!(
            f,
            "  {}  {}  {}  {}",
            ui::label("events", &format!("+{}", r.events_created)),
            ui::label("corrections", &r.corrections.to_string()),
            ui::label("unchanged", &r.unchanged.to_string()),
            ui::label("source", &self.source),
        )
    }
}
