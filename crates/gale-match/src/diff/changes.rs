//! Trait changes between two pinned snapshots, by external id.
//!
//! Comparing the two graphs (rather than scanning revision numbers) keeps
//! back-dated corrections and closes straight: a change is whatever the
//! later pin believes that the earlier one did not.

use std::collections::{BTreeMap, BTreeSet};

use gale_store::{ExternalId, GraphSnapshot, NodeId};
use serde::Serialize;
use serde_json::{json, Value};

/// One trait that differs between two snapshots.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraitChange {
    /// The node the trait is on (an attribute's node, an edge's source).
    pub node: ExternalId,
    /// The attribute key, or `rel dst` for an edge, or `node` for the node itself.
    #[serde(rename = "trait")]
    pub trait_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
}

type Facts = BTreeMap<(ExternalId, String), Value>;

/// Every trait that differs from `a` to `b`, ordered by node then trait.
pub fn trait_changes(a: &GraphSnapshot, b: &GraphSnapshot) -> Vec<TraitChange> {
    let (fa, fb) = (facts(a), facts(b));
    let keys: BTreeSet<&(ExternalId, String)> = fa.keys().chain(fb.keys()).collect();
    keys.into_iter()
        .filter_map(|key| {
            let (before, after) = (fa.get(key), fb.get(key));
            (before != after).then(|| TraitChange {
                node: key.0.clone(),
                trait_name: key.1.clone(),
                before: before.cloned(),
                after: after.cloned(),
            })
        })
        .collect()
}

fn facts(snapshot: &GraphSnapshot) -> Facts {
    let ids: BTreeMap<NodeId, &ExternalId> = snapshot
        .nodes
        .iter()
        .map(|n| (n.id, &n.external_id))
        .collect();
    let mut out = Facts::new();
    for n in &snapshot.nodes {
        out.insert((n.external_id.clone(), "node".to_string()), json!(n.label));
    }
    for a in &snapshot.attrs {
        if let Some(id) = ids.get(&a.node_id) {
            out.insert(((*id).clone(), a.key.as_str().to_string()), a.value.clone());
        }
    }
    for e in &snapshot.edges {
        let (Some(src), Some(dst)) = (ids.get(&e.src), ids.get(&e.dst)) else {
            continue;
        };
        let value = match (&e.value, e.weight) {
            (None, None) => json!(true),
            (v, w) => {
                let mut m = serde_json::Map::new();
                if let Some(v) = v {
                    m.insert("value".into(), v.clone());
                }
                if let Some(w) = w {
                    m.insert("weight".into(), json!(w));
                }
                Value::Object(m)
            }
        };
        out.insert(((*src).clone(), format!("{} {}", e.rel, dst)), value);
    }
    out
}
