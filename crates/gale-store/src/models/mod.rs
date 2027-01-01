//! Domain-agnostic knowledge-graph models and queries.

pub mod attr;
pub mod edge;
pub mod graph;
mod known_at;
pub mod node;
pub mod revision;
pub mod sim;

pub use attr::Attr;
pub use edge::{Direction, Edge, Neighbor, TraitWriteOutcome};
pub use graph::{GraphChanges, GraphSnapshot, NodeView};
pub use node::{Node, NodeWriteOutcome};
pub use revision::RevisionRecord;
pub use sim::{
    NewSimResult, NewSimRun, SimDraw, SimMatching, SimPolicy, SimResult, SimRun, SimRunKind,
};
