//! `gale-store` — SQLite time-versioned knowledge graph of applicant and
//! employer traits.
//!
//! All mutations are append-only inside transactional [`WriteBatch`]es, each
//! stamped with a monotonically increasing [`Revision`]. Temporal queries
//! support "as of" snapshots, neighbor lookups by relation, and incremental
//! changes since a timestamp.

mod batch;
mod database;
mod error;
mod history;
mod ids;
mod ingest;
mod models;
mod time;

pub use batch::{BatchCommit, WriteBatch};
pub use database::Database;
pub use error::StoreError;
pub use history::{
    ingest_history_reader, HistoryIngestOptions, HistoryIngestReport, HistoryRecord,
};
pub use ids::{
    AttrId, AttrKey, EdgeId, ExternalId, HistEventId, NodeId, NodeKind, Relation, Revision,
    SimDrawId, SimPolicyId, SimResultId, SimRunId,
};
pub use ingest::{
    ingest_reader, ingest_reader_with_validator, IngestOptions, IngestRecord, IngestReport,
    IngestValidator,
};
pub use models::{
    Attr, Direction, Edge, GraphChanges, GraphSnapshot, HistCoverage, HistEvent, HistKind,
    HistKindCoverage, HistWriteOutcome, Neighbor, NewSimResult, NewSimRun, Node, NodeView,
    NodeWriteOutcome, RevisionRecord, SimDraw, SimMatching, SimPolicy, SimResult, SimRun,
    SimRunKind, SnapshotIndex, TraitWriteOutcome,
};
pub use time::{format_timestamp, parse_timestamp};
