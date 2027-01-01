//! Turn world entities into `gale ingest` rows, validated against the DOE schema.
//!
//! A [`RowSet`] keys nodes, edges and attributes in sorted maps, so rows are
//! deduplicated and come out in one stable order: nodes by external id, then
//! edges by `(src, rel, dst)`, then attributes by `(node, key)`. Every file
//! declares each node it references, so each goes into `gale ingest` alone;
//! a feed day file may also reference nodes an earlier file declared
//! ([`RowSet::validate_with`]), and close edges and attributes (`unset`).

mod entities;
mod vocab;

use std::collections::BTreeMap;

use gale_doe::{DoeNodeKind, DoeRelation, DoeSchema};
use gale_store::{AttrKey, ExternalId, IngestRecord, IngestValidator, NodeKind, Relation};
use serde_json::Value;

pub use entities::{applicant, certificate_value, school, vacancy};

/// Provenance written on every seeded edge and attribute.
pub const SOURCE: &str = "gale-seed";

type EdgeKey = (String, &'static str, String);

/// A deduplicated, sorted set of ingest rows.
#[derive(Debug, Clone, Default)]
pub struct RowSet {
    nodes: BTreeMap<String, (DoeNodeKind, String)>,
    edges: BTreeMap<EdgeKey, EdgeRow>,
    /// `None` closes the attribute (`unset`).
    attrs: BTreeMap<(String, &'static str), Option<Value>>,
}

/// An edge to set, or (`unset`) to close.
#[derive(Debug, Clone, PartialEq)]
struct EdgeRow {
    value: Option<Value>,
    weight: Option<f64>,
    unset: bool,
}

impl RowSet {
    /* Getters */

    /// Check every row against [`DoeSchema`], and every edge and attribute
    /// against the nodes this set declares.
    pub fn validate(&self) -> Result<(), String> {
        self.validate_with(&BTreeMap::new())
    }

    /// [`RowSet::validate`], where a node this set does not declare may be
    /// one declared before, in `known` (external id → kind).
    pub fn validate_with(&self, known: &BTreeMap<String, DoeNodeKind>) -> Result<(), String> {
        let kind_of = |id: &str| -> Result<NodeKind, String> {
            let kind = self
                .nodes
                .get(id)
                .map(|(kind, _)| kind)
                .or_else(|| known.get(id))
                .ok_or_else(|| format!("`{id}` is referenced but not declared"))?;
            NodeKind::new(kind.as_str()).map_err(|e| e.to_string())
        };
        for (id, (kind, _)) in &self.nodes {
            let ext = ExternalId::new(id.as_str()).map_err(|e| e.to_string())?;
            let kind = NodeKind::new(kind.as_str()).map_err(|e| e.to_string())?;
            DoeSchema.validate_node(&kind, &ext)?;
        }
        for ((src, rel, dst), row) in &self.edges {
            let rel = Relation::new(*rel).map_err(|e| e.to_string())?;
            DoeSchema.validate_edge(&kind_of(src)?, &rel, &kind_of(dst)?)?;
            if row.weight.is_some_and(|w| !w.is_finite()) {
                return Err(format!("edge {src} {rel} {dst} has a non-finite weight"));
            }
        }
        for ((node, key), value) in &self.attrs {
            let key = AttrKey::new(*key).map_err(|e| e.to_string())?;
            DoeSchema
                .validate_attr(&kind_of(node)?, &key, value.as_ref())
                .map_err(|e| format!("{node}: {e}"))?;
        }
        Ok(())
    }

    /// The rows as ingest records, in file order.
    pub fn records(&self) -> Vec<IngestRecord> {
        let nodes = self
            .nodes
            .iter()
            .map(|(id, (kind, label))| IngestRecord::Node {
                kind: kind.as_str().to_string(),
                external_id: id.clone(),
                label: Some(label.clone()),
            });
        let edges = self
            .edges
            .iter()
            .map(|((src, rel, dst), row)| IngestRecord::Edge {
                src: src.clone(),
                rel: (*rel).to_string(),
                dst: dst.clone(),
                value: row.value.clone(),
                weight: row.weight,
                source: Some(SOURCE.to_string()),
                unset: row.unset,
            });
        let attrs = self
            .attrs
            .iter()
            .map(|((node, key), value)| IngestRecord::Attr {
                node: node.clone(),
                key: (*key).to_string(),
                value: value.clone(),
                source: Some(SOURCE.to_string()),
                unset: value.is_none(),
            });
        nodes.chain(edges).chain(attrs).collect()
    }

    /// The rows as JSON Lines, one record per `\n`-terminated line.
    pub fn to_jsonl(&self) -> Result<String, serde_json::Error> {
        let mut out = String::new();
        for record in self.records() {
            out.push_str(&serde_json::to_string(&record)?);
            out.push('\n');
        }
        Ok(out)
    }

    /// Every node the set declares, with its kind.
    pub fn declared(&self) -> impl Iterator<Item = (&String, DoeNodeKind)> {
        self.nodes.iter().map(|(id, (kind, _))| (id, *kind))
    }

    /* Setters */

    pub fn node(&mut self, kind: DoeNodeKind, id: &str, label: &str) {
        self.nodes.insert(id.to_string(), (kind, label.to_string()));
    }

    pub fn edge(&mut self, src: &str, rel: DoeRelation, dst: &str, value: Option<Value>) {
        self.put_edge(src, rel, dst, value, None, false);
    }

    pub fn weighted_edge(&mut self, src: &str, rel: DoeRelation, dst: &str, weight: f64) {
        self.put_edge(src, rel, dst, None, Some(weight), false);
    }

    /// Close the edge `(src, rel, dst)`.
    pub fn unset_edge(&mut self, src: &str, rel: DoeRelation, dst: &str) {
        self.put_edge(src, rel, dst, None, None, true);
    }

    pub fn attr(&mut self, node: &str, key: &'static str, value: impl Into<Value>) {
        self.attrs
            .insert((node.to_string(), key), Some(value.into()));
    }

    /// Close the attribute `key` of `node`.
    pub fn unset_attr(&mut self, node: &str, key: &'static str) {
        self.attrs.insert((node.to_string(), key), None);
    }

    /// Add every row of `other`; identical rows collapse into one.
    pub fn merge(&mut self, other: RowSet) {
        self.nodes.extend(other.nodes);
        self.edges.extend(other.edges);
        self.attrs.extend(other.attrs);
    }

    fn put_edge(
        &mut self,
        src: &str,
        rel: DoeRelation,
        dst: &str,
        value: Option<Value>,
        weight: Option<f64>,
        unset: bool,
    ) {
        self.edges.insert(
            (src.to_string(), rel.as_str(), dst.to_string()),
            EdgeRow {
                value,
                weight,
                unset,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_come_out_nodes_first_and_sorted() {
        // Alice holds Math 7-12; the rows are added out of order.
        let mut rows = RowSet::default();
        rows.attr("app:alice", "clearance", "cleared");
        rows.edge(
            "app:alice",
            DoeRelation::HoldsCertificate,
            "cert:5130",
            None,
        );
        rows.node(DoeNodeKind::Certificate, "cert:5130", "Mathematics 7-12");
        rows.node(DoeNodeKind::Applicant, "app:alice", "Alice");
        assert!(rows.validate().is_ok());

        let jsonl = rows.to_jsonl().unwrap();
        let lines: Vec<&str> = jsonl.lines().collect();
        assert!(lines[0].contains("\"app:alice\"") && lines[0].contains("\"node\""));
        assert!(lines[1].contains("\"cert:5130\""));
        assert!(lines[2].contains("\"edge\""));
        assert!(lines[3].contains("\"attr\""));
    }

    #[test]
    fn an_edge_to_an_undeclared_node_or_a_bad_value_fails_validation() {
        let mut rows = RowSet::default();
        rows.node(DoeNodeKind::Applicant, "app:bob", "Bob");
        rows.edge("app:bob", DoeRelation::Speaks, "lang:es", None);
        assert!(rows.validate().unwrap_err().contains("lang:es"));

        let mut rows = RowSet::default();
        rows.node(DoeNodeKind::Applicant, "app:bob", "Bob");
        rows.attr("app:bob", "clearance", "mostly_ok");
        assert!(rows.validate().is_err());
    }
}
