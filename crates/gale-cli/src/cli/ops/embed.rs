//! `gale embed [--all|--since <REV>]` — embed free-text node attributes into `sqlite-vec`.

use std::fmt;

use async_trait::async_trait;
use clap::{Args, ValueEnum};
use gale_semantic::{
    EmbedReport, EmbedScope, Embedder, HashEmbedder, SemanticError, SemanticStore,
};
use gale_store::Revision;

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_semantic_store, OpenSemanticStoreError};

/// CLI-selectable embedding backend.
#[derive(ValueEnum, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EmbedderChoice {
    /// Deterministic feature-hashed bag-of-words embedder (default, offline).
    #[default]
    Hash,
    /// Local ONNX model via `fastembed` (`bge-small`, requires `--features fastembed`).
    Fastembed,
}

/// Construct the chosen [`Embedder`] backend.
pub(crate) fn build_embedder(choice: EmbedderChoice) -> Result<Box<dyn Embedder>, EmbedderError> {
    match choice {
        EmbedderChoice::Hash => Ok(Box::new(HashEmbedder::default())),
        EmbedderChoice::Fastembed => build_fastembed(),
    }
}

#[cfg(feature = "fastembed")]
fn build_fastembed() -> Result<Box<dyn Embedder>, EmbedderError> {
    Ok(Box::new(gale_semantic::FastEmbedder::bge_small()?))
}

#[cfg(not(feature = "fastembed"))]
fn build_fastembed() -> Result<Box<dyn Embedder>, EmbedderError> {
    Err(EmbedderError::FastembedNotEnabled)
}

#[derive(Debug, thiserror::Error)]
pub enum EmbedderError {
    #[cfg(not(feature = "fastembed"))]
    #[error(
        "`fastembed` support is not enabled in this build; rebuild with `--features fastembed`"
    )]
    FastembedNotEnabled,
    #[cfg(feature = "fastembed")]
    #[error(transparent)]
    Semantic(#[from] SemanticError),
}

#[derive(Args, Debug, Clone)]
pub struct Embed {
    /// Embed all free-text traits across every revision (including historical closed rows).
    #[arg(long, conflicts_with = "since")]
    pub all: bool,
    /// Embed free-text traits created strictly after this revision number.
    #[arg(long, value_name = "REV", conflicts_with = "all")]
    pub since: Option<i64>,
    /// Embedding backend to use.
    #[arg(long, value_enum, default_value_t = EmbedderChoice::Hash)]
    pub embedder: EmbedderChoice,
}

#[derive(Debug, serde::Serialize)]
#[serde(transparent)]
pub struct EmbedOutput(pub EmbedReport);

#[derive(Debug, thiserror::Error)]
pub enum EmbedError {
    #[error(transparent)]
    Open(#[from] OpenSemanticStoreError),
    #[error("`--since` revision must be non-negative, got {0}")]
    NegativeRevision(i64),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Semantic(#[from] SemanticError),
}

#[async_trait]
impl Op for Embed {
    type Context = SemanticStore;
    type Output = EmbedOutput;
    type Error = EmbedError;

    async fn build_context(&self) -> Result<SemanticStore, Self::Error> {
        Ok(open_semantic_store()?)
    }

    async fn run(&self, mut store: SemanticStore) -> Result<Self::Output, Self::Error> {
        let scope = if self.all {
            EmbedScope::All
        } else if let Some(raw_rev) = self.since {
            if raw_rev < 0 {
                return Err(EmbedError::NegativeRevision(raw_rev));
            }
            EmbedScope::Since {
                revision: Revision::new(raw_rev),
            }
        } else {
            EmbedScope::Current
        };

        let embedder = build_embedder(self.embedder)?;
        let report = store.embed(embedder.as_ref(), scope)?;
        Ok(EmbedOutput(report))
    }
}

impl fmt::Display for EmbedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = &self.0;
        let status = if r.embedded > 0 {
            ui::ok(format!(
                "embedded {} {} (revision {})",
                r.embedded,
                if r.embedded == 1 { "trait" } else { "traits" },
                r.latest_revision,
            ))
        } else {
            ui::dim(format!("up to date (revision {})", r.latest_revision,))
        };
        writeln!(f, "{status}")?;
        write!(
            f,
            "  {}  {}  {}  {}",
            ui::label(
                "model",
                &format!("{} ({}d)", ui::ident(&r.model), r.dimensions),
            ),
            ui::label("scanned", &r.scanned.to_string()),
            ui::label("embedded", &r.embedded.to_string()),
            ui::label("skipped", &r.skipped.to_string()),
        )
    }
}
