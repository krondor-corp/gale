//! A matcher with a graph of its own, in memory: for callers (the mock feed)
//! that build a graph day by day and match on it, without a `gale.db`.

use std::io::Cursor;

use chrono::{DateTime, Utc};
use gale_doe::DoeSchema;
use gale_engine::Proposer;
use gale_semantic::{EmbedScope, HashEmbedder, SemanticError, SemanticStore};
use gale_store::{ingest_reader_with_validator, IngestOptions, StoreError};

use crate::build::BuildOptions;
use crate::error::MatchError;
use crate::pin::AsOf;
use crate::policy::MatchPolicy;
use crate::run::{dry_run, DryRun, MatchRequest};

/// Why a scratch ingest or match failed.
#[derive(Debug, thiserror::Error)]
pub enum ScratchError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Semantic(#[from] SemanticError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

/// An in-memory store matched as `gale ingest --schema doe`, `gale embed`
/// (the default hash embedder) and `gale match` would, applicants proposing.
pub struct Scratch {
    store: SemanticStore,
    embedder: HashEmbedder,
    policy: MatchPolicy,
    options: BuildOptions,
}

impl Scratch {
    /// An empty store matched under `policy` with `options`.
    pub fn new(policy: MatchPolicy, options: BuildOptions) -> Result<Self, ScratchError> {
        Ok(Self {
            store: SemanticStore::open_in_memory()?,
            embedder: HashEmbedder::default(),
            policy,
            options,
        })
    }

    /* Getters */

    /// Match on the graph as of `at` (the revision known then, read then).
    pub fn run(&self, at: DateTime<Utc>) -> Result<DryRun, ScratchError> {
        let request = MatchRequest {
            as_of: AsOf::Timestamp(at),
            proposer: Proposer::Applicants,
            policy: self.policy.clone(),
            options: self.options,
        };
        Ok(dry_run(&self.store, &self.embedder, &request)?)
    }

    /* Setters */

    /// Ingest `jsonl` as one revision stamped `at`, validated against the
    /// DOE schema, then embed any new free text.
    pub fn ingest(&mut self, at: DateTime<Utc>, jsonl: &str) -> Result<(), ScratchError> {
        let options = IngestOptions::new("gale-seed", at);
        ingest_reader_with_validator(
            self.store.db_mut(),
            Cursor::new(jsonl),
            &options,
            &DoeSchema,
        )?;
        self.store.embed(&self.embedder, EmbedScope::Current)?;
        Ok(())
    }
}
