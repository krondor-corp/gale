//! Domain-agnostic knowledge-graph models and queries.

pub mod attr;
pub mod edge;
pub mod graph;
pub mod history;
mod index;
mod known_at;
pub mod node;
pub mod revision;
pub mod sim;

pub use attr::Attr;
pub use edge::{Direction, Edge, Neighbor, TraitWriteOutcome};
pub use graph::{GraphChanges, GraphSnapshot, NodeView};
pub(crate) use history::NewHistEvent;
pub use history::{HistCoverage, HistEvent, HistKind, HistKindCoverage, HistWriteOutcome};
pub use index::SnapshotIndex;
pub use node::{Node, NodeWriteOutcome};
pub use revision::RevisionRecord;
pub use sim::{
    NewSimResult, NewSimRun, SimDraw, SimMatching, SimPolicy, SimResult, SimRun, SimRunKind,
};
