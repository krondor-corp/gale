//! Graph-derived similarity from shared typed neighbors (Jaccard index).
//!
//! Two nodes (e.g., an applicant with `holds` edges and a vacancy with
//! `requires` edges) are compared by the Jaccard overlap of their outgoing
//! typed neighbors active at a given point in time:
//!
//! `J(a, b) = |N(a) ∩ N(b)| / |N(a) ∪ N(b)|`

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use gale_store::{format_timestamp, Database, ExternalId, Node, NodeId, NodeKind, Relation};
use rusqlite::types::Value as SqlValue;
use serde::{Deserialize, Serialize};

use crate::error::SemanticError;

/// Jaccard similarity between two nodes over their shared typed neighbors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphSimilarity {
    /// Jaccard overlap in `[0.0, 1.0]` (`0.0` when both neighbor sets are empty).
    pub score: f64,
    /// External IDs of shared typed neighbors, sorted ascending.
    pub shared_neighbors: Vec<ExternalId>,
    /// Size of the neighbor union `|N(a) ∪ N(b)|`.
    pub union_size: usize,
}

/// Compute Jaccard similarity between `left` and `right` over their active
/// outgoing typed neighbors at `as_of` (or current when `None`).
///
/// When `relations` is non-empty, only edges whose `rel` is in `relations`
/// (e.g., `["holds", "requires"]`) are considered. Direct edges between `left`
/// and `right` themselves are excluded so they do not skew the union size.
pub fn graph_similarity_pair(
    left: NodeId,
    right: NodeId,
    relations: &[Relation],
    as_of: Option<DateTime<Utc>>,
    db: &Database,
) -> Result<GraphSimilarity, SemanticError> {
    let mut left_neighbors = outgoing_neighbor_map(left, relations, as_of, db)?;
    let mut right_neighbors = outgoing_neighbor_map(right, relations, as_of, db)?;

    left_neighbors.remove(&right);
    right_neighbors.remove(&left);

    Ok(jaccard_from_maps(&left_neighbors, &right_neighbors))
}

/// Find all candidate nodes (optionally filtered by `kind`, excluding
/// `query_node`) that share at least one active typed outgoing neighbor with
/// `query_node`, scored by Jaccard similarity.
pub fn graph_similar_candidates(
    query_node: NodeId,
    kind: Option<&NodeKind>,
    relations: &[Relation],
    as_of: Option<DateTime<Utc>>,
    db: &Database,
) -> Result<Vec<(Node, GraphSimilarity)>, SemanticError> {
    let query_neighbors = outgoing_neighbor_map(query_node, relations, as_of, db)?;
    if query_neighbors.is_empty() {
        return Ok(Vec::new());
    }

    let candidate_ids =
        nodes_sharing_any_neighbor(query_node, &query_neighbors, kind, relations, as_of, db)?;
    if candidate_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut out = Vec::with_capacity(candidate_ids.len());
    for candidate_id in candidate_ids {
        let Some(node) = Node::get(candidate_id, db)? else {
            continue;
        };
        let mut left = query_neighbors.clone();
        left.remove(&candidate_id);
        let mut right = outgoing_neighbor_map(candidate_id, relations, as_of, db)?;
        right.remove(&query_node);

        let sim = jaccard_from_maps(&left, &right);
        if sim.score > 0.0 {
            out.push((node, sim));
        }
    }

    out.sort_by(|(a_node, a_sim), (b_node, b_sim)| {
        b_sim
            .score
            .total_cmp(&a_sim.score)
            .then_with(|| a_node.external_id.cmp(&b_node.external_id))
    });
    Ok(out)
}

fn jaccard_from_maps(
    left: &BTreeMap<NodeId, ExternalId>,
    right: &BTreeMap<NodeId, ExternalId>,
) -> GraphSimilarity {
    let mut shared: Vec<ExternalId> = left
        .iter()
        .filter(|(id, _)| right.contains_key(id))
        .map(|(_, ext)| ext.clone())
        .collect();
    shared.sort();

    let mut union_ids: BTreeSet<NodeId> = left.keys().copied().collect();
    union_ids.extend(right.keys().copied());
    let union_size = union_ids.len();

    let score = if union_size == 0 {
        0.0
    } else {
        shared.len() as f64 / union_size as f64
    };

    GraphSimilarity {
        score,
        shared_neighbors: shared,
        union_size,
    }
}

fn outgoing_neighbor_map(
    src: NodeId,
    relations: &[Relation],
    as_of: Option<DateTime<Utc>>,
    db: &Database,
) -> Result<BTreeMap<NodeId, ExternalId>, SemanticError> {
    let mut sql = String::from(
        "SELECT DISTINCT n.id, n.external_id
         FROM edges e
         JOIN nodes n ON n.id = e.dst
         WHERE e.src = ?1",
    );
    let mut params: Vec<SqlValue> = vec![src.as_i64().into()];

    append_relation_filter(&mut sql, &mut params, "e.rel", relations);
    append_temporal_edge_filter(&mut sql, &mut params, "e", "n", as_of);

    let mut stmt = db.conn().prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;

    let mut map = BTreeMap::new();
    for row in rows {
        let (id, raw_ext) = row?;
        map.insert(NodeId::new(id), ExternalId::new(raw_ext)?);
    }
    Ok(map)
}

fn nodes_sharing_any_neighbor(
    query_node: NodeId,
    query_neighbors: &BTreeMap<NodeId, ExternalId>,
    kind: Option<&NodeKind>,
    relations: &[Relation],
    as_of: Option<DateTime<Utc>>,
    db: &Database,
) -> Result<Vec<NodeId>, SemanticError> {
    let mut sql = String::from(
        "SELECT DISTINCT e.src
         FROM edges e
         JOIN nodes n ON n.id = e.src
         WHERE e.src != ?1",
    );
    let mut params: Vec<SqlValue> = vec![query_node.as_i64().into()];

    // dst IN (?2, ?3, ...)
    let placeholders: Vec<String> = query_neighbors
        .keys()
        .map(|dst| {
            params.push(dst.as_i64().into());
            format!("?{}", params.len())
        })
        .collect();
    sql.push_str(&format!(" AND e.dst IN ({})", placeholders.join(", ")));

    if let Some(k) = kind {
        params.push(k.as_str().to_string().into());
        sql.push_str(&format!(" AND n.kind = ?{}", params.len()));
    }

    append_relation_filter(&mut sql, &mut params, "e.rel", relations);
    append_temporal_edge_filter(&mut sql, &mut params, "e", "n", as_of);
    sql.push_str(" ORDER BY e.src ASC");

    let mut stmt = db.conn().prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), |row| {
        row.get::<_, i64>(0)
    })?;

    let mut ids = Vec::new();
    for row in rows {
        ids.push(NodeId::new(row?));
    }
    Ok(ids)
}

fn append_relation_filter(
    sql: &mut String,
    params: &mut Vec<SqlValue>,
    col: &str,
    relations: &[Relation],
) {
    if relations.is_empty() {
        return;
    }
    let placeholders: Vec<String> = relations
        .iter()
        .map(|r| {
            params.push(r.as_str().to_string().into());
            format!("?{}", params.len())
        })
        .collect();
    sql.push_str(&format!(" AND {col} IN ({})", placeholders.join(", ")));
}

fn append_temporal_edge_filter(
    sql: &mut String,
    params: &mut Vec<SqlValue>,
    edge_alias: &str,
    node_alias: &str,
    as_of: Option<DateTime<Utc>>,
) {
    match as_of {
        Some(ts) => {
            params.push(format_timestamp(ts).into());
            let idx = params.len();
            sql.push_str(&format!(
                " AND {edge_alias}.valid_from <= ?{idx}
                  AND ({edge_alias}.valid_to IS NULL OR {edge_alias}.valid_to > ?{idx})
                  AND {node_alias}.created_at <= ?{idx}"
            ));
        }
        None => {
            sql.push_str(&format!(" AND {edge_alias}.valid_to IS NULL"));
        }
    }
}
