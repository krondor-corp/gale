//! Domain-agnostic knowledge-graph models and queries.

pub mod attr;
pub mod edge;
pub mod graph;
mod index;
mod known_at;
pub mod node;
pub mod revision;

pub use attr::Attr;
pub use edge::{Direction, Edge, Neighbor, TraitWriteOutcome};
pub use graph::{GraphChanges, GraphSnapshot, NodeView};
pub use index::SnapshotIndex;
pub use node::{Node, NodeWriteOutcome};
pub use revision::RevisionRecord;
