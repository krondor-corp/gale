//! Whole-graph and per-node temporal query views: as-of snapshots, node views, and diffs.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{ExternalId, Relation, Revision};
use crate::models::attr::Attr;
use crate::models::edge::{Direction, Edge, Neighbor};
use crate::models::node::Node;
use crate::models::revision::RevisionRecord;

/// The full knowledge graph as of a timestamp (or current when `as_of` is `None`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<DateTime<Utc>>,
    pub revision: Revision,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub attrs: Vec<Attr>,
}

impl GraphSnapshot {
    /// Materialize the graph valid at `as_of` (or the current graph when `None`).
    pub fn at(as_of: Option<DateTime<Utc>>, db: &Database) -> Result<Self, StoreError> {
        let revision = match as_of {
            Some(ts) => RevisionRecord::as_of(ts, db)?,
            None => RevisionRecord::latest(db)?,
        };
        let nodes = Node::list_as_of(as_of, db)?;
        let edges = Edge::list_as_of(as_of, db)?;
        let attrs = Attr::list_as_of(as_of, db)?;
        Ok(Self {
            as_of,
            revision,
            nodes,
            edges,
            attrs,
        })
    }

    /// Materialize the graph the store knew at `revision` to be valid at `valid_ts`.
    ///
    /// Unlike [`GraphSnapshot::at`], which filters on valid time only, this
    /// hides rows written after `revision` (such as a back-dated correction
    /// ingested later) and ignores closes recorded after `revision`, so a
    /// back-test "as of revision R" cannot see the future. Reading at the
    /// latest revision gives the same nodes, edges and attrs as
    /// [`GraphSnapshot::at`].
    pub fn known_at(
        valid_ts: DateTime<Utc>,
        revision: Revision,
        db: &Database,
    ) -> Result<Self, StoreError> {
        Ok(Self {
            as_of: Some(valid_ts),
            revision,
            nodes: Node::list_known_at(valid_ts, revision, db)?,
            edges: Edge::list_known_at(valid_ts, revision, db)?,
            attrs: Attr::list_known_at(valid_ts, revision, db)?,
        })
    }
}

/// A single node together with its attributes and incoming/outgoing edges as of a timestamp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeView {
    pub node: Node,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<DateTime<Utc>>,
    pub revision: Revision,
    pub attrs: Vec<Attr>,
    pub outgoing: Vec<Neighbor>,
    pub incoming: Vec<Neighbor>,
}

impl NodeView {
    /// Build a view for the node with `external_id` as of `as_of` (or current when `None`).
    ///
    /// Returns `Ok(None)` if the node does not exist (or did not exist yet at `as_of`).
    pub fn for_external_id(
        external_id: &ExternalId,
        rel: Option<&Relation>,
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Option<Self>, StoreError> {
        let Some(node) = Node::by_external_id_as_of(external_id, as_of, db)? else {
            return Ok(None);
        };
        let revision = match as_of {
            Some(ts) => RevisionRecord::as_of(ts, db)?,
            None => RevisionRecord::latest(db)?,
        };
        let attrs = Attr::for_node(node.id, as_of, db)?;
        let outgoing = Edge::neighbors(node.id, rel, Direction::Outgoing, as_of, db)?;
        let incoming = Edge::neighbors(node.id, rel, Direction::Incoming, as_of, db)?;
        Ok(Some(Self {
            node,
            as_of,
            revision,
            attrs,
            outgoing,
            incoming,
        }))
    }
}

/// All changes recorded strictly after a timestamp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphChanges {
    pub since: DateTime<Utc>,
    pub latest_revision: Revision,
    pub revisions: Vec<RevisionRecord>,
    pub nodes: Vec<Node>,
    pub edges_opened: Vec<Edge>,
    pub edges_closed: Vec<Edge>,
    pub attrs_opened: Vec<Attr>,
    pub attrs_closed: Vec<Attr>,
}

impl GraphChanges {
    /// Query every revision, node, edge, and attribute change strictly after `since`.
    pub fn since(since: DateTime<Utc>, db: &Database) -> Result<Self, StoreError> {
        Ok(Self {
            since,
            latest_revision: RevisionRecord::latest(db)?,
            revisions: RevisionRecord::list_since(since, db)?,
            nodes: Node::created_since(since, db)?,
            edges_opened: Edge::opened_since(since, db)?,
            edges_closed: Edge::closed_since(since, db)?,
            attrs_opened: Attr::opened_since(since, db)?,
            attrs_closed: Attr::closed_since(since, db)?,
        })
    }

    /* Getters */

    /// True if nothing changed after `since`.
    pub fn is_empty(&self) -> bool {
        self.revisions.is_empty()
            && self.nodes.is_empty()
            && self.edges_opened.is_empty()
            && self.edges_closed.is_empty()
            && self.attrs_opened.is_empty()
            && self.attrs_closed.is_empty()
    }
}
