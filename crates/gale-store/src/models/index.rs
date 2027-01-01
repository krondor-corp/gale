//! A borrowed, in-memory index over a [`GraphSnapshot`]: nodes by id and
//! kind, attributes by key, and edges by endpoint.
//!
//! Readers that walk the whole graph (domain hydration, pairwise similarity,
//! diffs between two revisions) build one index per snapshot instead of
//! issuing a query per node.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::ids::NodeId;
use crate::models::edge::Edge;
use crate::models::graph::GraphSnapshot;
use crate::models::node::Node;

/// Lookups over one [`GraphSnapshot`], borrowed from it.
#[derive(Debug)]
pub struct SnapshotIndex<'a> {
    nodes: HashMap<NodeId, &'a Node>,
    attrs: HashMap<NodeId, BTreeMap<&'a str, &'a Value>>,
    outgoing: HashMap<NodeId, Vec<&'a Edge>>,
    incoming: HashMap<NodeId, Vec<&'a Edge>>,
}

impl<'a> SnapshotIndex<'a> {
    /// Index every node, attribute and edge in `snapshot`.
    pub fn new(snapshot: &'a GraphSnapshot) -> Self {
        let mut index = Self {
            nodes: HashMap::with_capacity(snapshot.nodes.len()),
            attrs: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
        };
        for node in &snapshot.nodes {
            index.nodes.insert(node.id, node);
        }
        for attr in &snapshot.attrs {
            index
                .attrs
                .entry(attr.node_id)
                .or_default()
                .insert(attr.key.as_str(), &attr.value);
        }
        for edge in &snapshot.edges {
            index.outgoing.entry(edge.src).or_default().push(edge);
            index.incoming.entry(edge.dst).or_default().push(edge);
        }
        index
    }

    /* Getters */

    /// The node with internal id `id`, if it is in the snapshot.
    pub fn node(&self, id: NodeId) -> Option<&'a Node> {
        self.nodes.get(&id).copied()
    }

    /// Nodes of `kind`, ordered by external id.
    pub fn nodes_of_kind(&self, kind: &str) -> Vec<&'a Node> {
        let mut nodes: Vec<&'a Node> = self
            .nodes
            .values()
            .copied()
            .filter(|n| n.kind.as_str() == kind)
            .collect();
        nodes.sort_by(|a, b| a.external_id.cmp(&b.external_id));
        nodes
    }

    /// The value of attribute `key` on `node`.
    pub fn attr(&self, node: NodeId, key: &str) -> Option<&'a Value> {
        self.attrs.get(&node).and_then(|m| m.get(key)).copied()
    }

    /// Outgoing edges of `node` with relation `rel`, paired with their targets.
    pub fn outgoing(&self, node: NodeId, rel: &str) -> Vec<(&'a Edge, &'a Node)> {
        self.edges(&self.outgoing, node, rel, |e| e.dst)
    }

    /// Incoming edges of `node` with relation `rel`, paired with their sources.
    pub fn incoming(&self, node: NodeId, rel: &str) -> Vec<(&'a Edge, &'a Node)> {
        self.edges(&self.incoming, node, rel, |e| e.src)
    }

    /// Every outgoing edge of `node`, whatever its relation.
    pub fn all_outgoing(&self, node: NodeId) -> &[&'a Edge] {
        self.outgoing.get(&node).map(Vec::as_slice).unwrap_or(&[])
    }

    fn edges(
        &self,
        map: &HashMap<NodeId, Vec<&'a Edge>>,
        node: NodeId,
        rel: &str,
        other: impl Fn(&Edge) -> NodeId,
    ) -> Vec<(&'a Edge, &'a Node)> {
        map.get(&node)
            .into_iter()
            .flatten()
            .filter(|e| e.rel.as_str() == rel)
            .filter_map(|e| self.node(other(e)).map(|n| (*e, n)))
            .collect()
    }
}

impl GraphSnapshot {
    /// An in-memory index over this snapshot.
    pub fn index(&self) -> SnapshotIndex<'_> {
        SnapshotIndex::new(self)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use serde_json::json;

    use crate::batch::WriteBatch;
    use crate::database::Database;
    use crate::ids::{AttrKey, ExternalId, NodeKind, Relation};

    use super::*;

    #[test]
    fn alice_holds_a_math_license_and_ps_11_posts_a_math_vacancy() {
        let mut db = Database::open_in_memory().unwrap();
        let at = Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap();
        let mut batch = WriteBatch::begin(&mut db, at).unwrap();
        let node = |b: &mut WriteBatch<'_>, kind: &str, id: &str| {
            b.upsert_node(
                &NodeKind::new(kind).unwrap(),
                &ExternalId::new(id).unwrap(),
                id,
            )
            .unwrap()
            .0
            .id
        };
        let alice = node(&mut batch, "applicant", "alice");
        let ps_11 = node(&mut batch, "school", "ps-11");
        let vac = node(&mut batch, "vacancy", "ps-11-math");
        let math = node(&mut batch, "license_area", "lic:math_7_12");
        let rel = |r: &str| Relation::new(r).unwrap();
        batch
            .set_edge(alice, &rel("holds_license"), math, None, None, "t")
            .unwrap();
        batch
            .set_edge(ps_11, &rel("has_vacancy"), vac, None, None, "t")
            .unwrap();
        batch
            .set_edge(vac, &rel("requires_license"), math, None, None, "t")
            .unwrap();
        batch
            .set_attr(
                alice,
                &AttrKey::new("years_experience").unwrap(),
                json!(4),
                "t",
            )
            .unwrap();
        batch.commit().unwrap();

        let snapshot = GraphSnapshot::at(None, &db).unwrap();
        let index = snapshot.index();

        // Nodes by kind and external id.
        let applicants: Vec<&str> = index
            .nodes_of_kind("applicant")
            .iter()
            .map(|n| n.external_id.as_str())
            .collect();
        assert_eq!(applicants, ["alice"]);
        assert_eq!(index.node(vac).unwrap().external_id.as_str(), "ps-11-math");

        // Attributes and edges in both directions.
        assert_eq!(index.attr(alice, "years_experience"), Some(&json!(4)));
        let held = index.outgoing(alice, "holds_license");
        assert_eq!(held[0].1.external_id.as_str(), "lic:math_7_12");
        let poster = index.incoming(vac, "has_vacancy");
        assert_eq!(poster[0].1.id, ps_11);
        assert_eq!(index.all_outgoing(vac).len(), 1);
        assert!(index.outgoing(alice, "speaks").is_empty());
    }
}
