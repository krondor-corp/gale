//! Temporal embedding lookups and `sqlite-vec` (`vec0`) KNN similarity queries.

use std::collections::HashMap;
use std::fmt;

use chrono::{DateTime, Utc};
use gale_store::{
    format_timestamp, parse_timestamp, AttrId, AttrKey, Database, Node, NodeId, NodeKind, Revision,
};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::error::SemanticError;
use crate::store::migrate::{vec_table_exists, vec_table_name};
use crate::vector::{bytes_to_f32_vec, f32_slice_to_bytes, validate_vector};

/// Internal integer primary key for a stored embedding row (matches `vec0.rowid`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EmbeddingId(i64);

impl EmbeddingId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for EmbeddingId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A stored free-text trait embedding paired with its provenance and vector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmbeddingRecord {
    pub id: EmbeddingId,
    pub node_id: NodeId,
    pub trait_key: AttrKey,
    pub revision: Revision,
    pub attr_id: AttrId,
    pub model: String,
    pub dimensions: usize,
    pub valid_from: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub vector: Vec<f32>,
}

/// Result of a semantic (`vec0`) nearest-neighbor lookup for one candidate node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticNeighbor {
    pub node: Node,
    pub matched_trait: AttrKey,
    pub revision: Revision,
    pub similarity: f64,
    pub distance: f64,
}

impl EmbeddingRecord {
    /// Active embeddings for `node_id` and `model` as of `as_of` (or currently
    /// open when `None`), ordered by `trait_key ASC, id ASC`.
    pub fn for_node(
        node_id: NodeId,
        model: &str,
        dims: usize,
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Vec<Self>, SemanticError> {
        if !vec_table_exists(db.conn(), dims)? {
            return Ok(Vec::new());
        }
        let vec_table = vec_table_name(dims)?;

        let mut sql = format!(
            "SELECT e.id, e.node_id, e.trait_key, e.revision, e.attr_id,
                    e.model, e.dims, a.valid_from, a.valid_to, e.created_at, v.embedding
             FROM embeddings e
             JOIN attrs a ON a.id = e.attr_id
             JOIN {vec_table} v ON v.rowid = e.id
             WHERE e.node_id = ?1 AND e.model = ?2"
        );
        let mut param_values: Vec<rusqlite::types::Value> =
            vec![node_id.as_i64().into(), model.to_string().into()];

        match as_of {
            Some(ts) => {
                param_values.push(format_timestamp(ts).into());
                sql.push_str(" AND a.valid_from <= ?3 AND (a.valid_to IS NULL OR a.valid_to > ?3)");
            }
            None => {
                sql.push_str(" AND a.valid_to IS NULL");
            }
        }
        sql.push_str(" ORDER BY e.trait_key ASC, e.id ASC");

        let mut stmt = db.conn().prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(param_values), row_to_record)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Full append-only history of embeddings for `node_id` and `model`,
    /// ordered by `trait_key ASC, revision ASC, id ASC`.
    pub fn history_for_node(
        node_id: NodeId,
        model: &str,
        dims: usize,
        db: &Database,
    ) -> Result<Vec<Self>, SemanticError> {
        if !vec_table_exists(db.conn(), dims)? {
            return Ok(Vec::new());
        }
        let vec_table = vec_table_name(dims)?;

        let sql = format!(
            "SELECT e.id, e.node_id, e.trait_key, e.revision, e.attr_id,
                    e.model, e.dims, a.valid_from, a.valid_to, e.created_at, v.embedding
             FROM embeddings e
             JOIN attrs a ON a.id = e.attr_id
             JOIN {vec_table} v ON v.rowid = e.id
             WHERE e.node_id = ?1 AND e.model = ?2
             ORDER BY e.trait_key ASC, e.revision ASC, e.id ASC"
        );
        let mut stmt = db.conn().prepare(&sql)?;
        let rows = stmt.query_map(params![node_id.as_i64(), model], row_to_record)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }
}

/// Metadata for a candidate embedding eligible for a KNN search.
struct CandidateMeta {
    node_id: NodeId,
    trait_key: AttrKey,
    revision: Revision,
}

/// Parameters for a `sqlite-vec` `vec0` cosine-distance KNN lookup.
pub(crate) struct KnnQuery<'a> {
    pub exclude_node: NodeId,
    pub query_vec: &'a [f32],
    pub model: &'a str,
    pub dims: usize,
    pub kind: Option<&'a NodeKind>,
    pub as_of: Option<DateTime<Utc>>,
    pub limit: usize,
}

/// Run a `sqlite-vec` `vec0` cosine-distance KNN search against eligible active
/// candidate embeddings (filtered by `model`, optional `kind`, `as_of`, and
/// excluding `exclude_node`), returning up to `limit` distinct nodes ordered by
/// descending cosine similarity.
pub(crate) fn semantic_knn(
    query: &KnnQuery<'_>,
    db: &Database,
) -> Result<Vec<SemanticNeighbor>, SemanticError> {
    if query.limit == 0 {
        return Ok(Vec::new());
    }
    validate_vector(query.query_vec, query.dims)?;
    if !vec_table_exists(db.conn(), query.dims)? {
        return Ok(Vec::new());
    }

    let (candidates, max_traits_per_node) = eligible_candidates(
        query.exclude_node,
        query.model,
        query.dims,
        query.kind,
        query.as_of,
        db,
    )?;
    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    let vec_table = vec_table_name(query.dims)?;
    let vec_k = candidates
        .len()
        .min(query.limit.saturating_mul(max_traits_per_node.max(1)));
    let query_blob = f32_slice_to_bytes(query.query_vec);

    // Filter vec0 KNN to the exact eligible rowids using `rowid IN (...)`
    // (supported natively by sqlite-vec's `sqlite3_vtab_in` bitmap filter).
    let (filter_sql, filter_params) = candidate_filter_subquery(
        query.exclude_node,
        query.model,
        query.dims,
        query.kind,
        query.as_of,
    );
    let knn_sql = format!(
        "SELECT rowid, distance
         FROM {vec_table}
         WHERE embedding MATCH ?1
           AND k = ?2
           AND rowid IN ({filter_sql})"
    );

    let mut all_params: Vec<rusqlite::types::Value> =
        vec![query_blob.into(), (vec_k as i64).into()];
    all_params.extend(filter_params);

    let mut stmt = db.conn().prepare(&knn_sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(all_params), |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
    })?;

    // Deduplicate by candidate node, keeping the closest matching trait per node.
    let mut best_by_node: HashMap<NodeId, (f64, AttrKey, Revision)> = HashMap::new();
    for row in rows {
        let (rowid, distance) = row?;
        let Some(meta) = candidates.get(&rowid) else {
            continue;
        };
        let replace = match best_by_node.get(&meta.node_id) {
            None => true,
            Some((prev_dist, _, _)) => distance < *prev_dist,
        };
        if replace {
            best_by_node.insert(
                meta.node_id,
                (distance, meta.trait_key.clone(), meta.revision),
            );
        }
    }

    let mut neighbors = Vec::with_capacity(best_by_node.len());
    for (node_id, (distance, matched_trait, revision)) in best_by_node {
        let Some(node) = Node::get(node_id, db)? else {
            continue;
        };
        let similarity = (1.0 - distance).clamp(-1.0, 1.0);
        neighbors.push(SemanticNeighbor {
            node,
            matched_trait,
            revision,
            similarity,
            distance,
        });
    }

    neighbors.sort_by(|a, b| {
        b.similarity
            .total_cmp(&a.similarity)
            .then_with(|| a.node.external_id.cmp(&b.node.external_id))
    });
    neighbors.truncate(query.limit);
    Ok(neighbors)
}

/// Best cosine similarity between `query_vec` and `candidate_node`'s active
/// embeddings (computed via `sqlite-vec`'s `vec_distance_cosine`), returning
/// `(similarity, matched_trait, revision)` if the candidate has any active
/// embeddings for `(model, dims)`.
pub(crate) fn best_semantic_similarity_for_node(
    query_vec: &[f32],
    candidate_node: NodeId,
    model: &str,
    dims: usize,
    as_of: Option<DateTime<Utc>>,
    db: &Database,
) -> Result<Option<(f64, AttrKey, Revision)>, SemanticError> {
    validate_vector(query_vec, dims)?;
    if !vec_table_exists(db.conn(), dims)? {
        return Ok(None);
    }
    let vec_table = vec_table_name(dims)?;
    let query_blob = f32_slice_to_bytes(query_vec);

    let mut sql = format!(
        "SELECT e.trait_key, e.revision, vec_distance_cosine(v.embedding, ?1) AS dist
         FROM embeddings e
         JOIN attrs a ON a.id = e.attr_id
         JOIN {vec_table} v ON v.rowid = e.id
         WHERE e.node_id = ?2 AND e.model = ?3 AND e.dims = ?4"
    );
    let mut param_values: Vec<rusqlite::types::Value> = vec![
        query_blob.into(),
        candidate_node.as_i64().into(),
        model.to_string().into(),
        (dims as i64).into(),
    ];

    match as_of {
        Some(ts) => {
            param_values.push(format_timestamp(ts).into());
            sql.push_str(" AND a.valid_from <= ?5 AND (a.valid_to IS NULL OR a.valid_to > ?5)");
        }
        None => {
            sql.push_str(" AND a.valid_to IS NULL");
        }
    }
    sql.push_str(" ORDER BY dist ASC, e.id ASC LIMIT 1");

    let row: Option<(String, i64, f64)> = db
        .conn()
        .query_row(&sql, rusqlite::params_from_iter(param_values), |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .optional()?;

    match row {
        Some((raw_key, raw_rev, distance)) => {
            let key = AttrKey::new(raw_key)?;
            let similarity = (1.0 - distance).clamp(-1.0, 1.0);
            Ok(Some((similarity, key, Revision::new(raw_rev))))
        }
        None => Ok(None),
    }
}

fn eligible_candidates(
    exclude_node: NodeId,
    model: &str,
    dims: usize,
    kind: Option<&NodeKind>,
    as_of: Option<DateTime<Utc>>,
    db: &Database,
) -> Result<(HashMap<i64, CandidateMeta>, usize), SemanticError> {
    let mut sql = String::from(
        "SELECT e.id, e.node_id, e.trait_key, e.revision
         FROM embeddings e
         JOIN attrs a ON a.id = e.attr_id
         JOIN nodes n ON n.id = e.node_id
         WHERE e.model = ?1
           AND e.dims = ?2
           AND e.node_id != ?3",
    );
    let mut param_values: Vec<rusqlite::types::Value> = vec![
        model.to_string().into(),
        (dims as i64).into(),
        exclude_node.as_i64().into(),
    ];

    if let Some(k) = kind {
        param_values.push(k.as_str().to_string().into());
        sql.push_str(&format!(" AND n.kind = ?{}", param_values.len()));
    }

    match as_of {
        Some(ts) => {
            param_values.push(format_timestamp(ts).into());
            let idx = param_values.len();
            sql.push_str(&format!(
                " AND a.valid_from <= ?{idx} AND (a.valid_to IS NULL OR a.valid_to > ?{idx})
                  AND n.created_at <= ?{idx}"
            ));
        }
        None => {
            sql.push_str(" AND a.valid_to IS NULL");
        }
    }

    let mut stmt = db.conn().prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(param_values), |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
        ))
    })?;

    let mut map = HashMap::new();
    let mut per_node_counts: HashMap<NodeId, usize> = HashMap::new();
    for row in rows {
        let (emb_id, raw_node_id, raw_key, raw_rev) = row?;
        let node_id = NodeId::new(raw_node_id);
        let trait_key = AttrKey::new(raw_key)?;
        *per_node_counts.entry(node_id).or_insert(0) += 1;
        map.insert(
            emb_id,
            CandidateMeta {
                node_id,
                trait_key,
                revision: Revision::new(raw_rev),
            },
        );
    }

    let max_traits = per_node_counts.values().copied().max().unwrap_or(1);
    Ok((map, max_traits))
}

fn candidate_filter_subquery(
    exclude_node: NodeId,
    model: &str,
    dims: usize,
    kind: Option<&NodeKind>,
    as_of: Option<DateTime<Utc>>,
) -> (String, Vec<rusqlite::types::Value>) {
    // Parameter indices start at ?3 because ?1 is MATCH vector and ?2 is k.
    let mut sql = String::from(
        "SELECT e.id
         FROM embeddings e
         JOIN attrs a ON a.id = e.attr_id
         JOIN nodes n ON n.id = e.node_id
         WHERE e.model = ?3
           AND e.dims = ?4
           AND e.node_id != ?5",
    );
    let mut params: Vec<rusqlite::types::Value> = vec![
        model.to_string().into(),
        (dims as i64).into(),
        exclude_node.as_i64().into(),
    ];

    if let Some(k) = kind {
        params.push(k.as_str().to_string().into());
        sql.push_str(&format!(" AND n.kind = ?{}", params.len() + 2));
    }

    match as_of {
        Some(ts) => {
            params.push(format_timestamp(ts).into());
            let idx = params.len() + 2;
            sql.push_str(&format!(
                " AND a.valid_from <= ?{idx} AND (a.valid_to IS NULL OR a.valid_to > ?{idx})
                  AND n.created_at <= ?{idx}"
            ));
        }
        None => {
            sql.push_str(" AND a.valid_to IS NULL");
        }
    }

    (sql, params)
}

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<Result<EmbeddingRecord, SemanticError>> {
    let raw_id: i64 = row.get(0)?;
    let raw_node_id: i64 = row.get(1)?;
    let raw_key: String = row.get(2)?;
    let raw_rev: i64 = row.get(3)?;
    let raw_attr_id: i64 = row.get(4)?;
    let model: String = row.get(5)?;
    let raw_dims: i64 = row.get(6)?;
    let raw_valid_from: String = row.get(7)?;
    let raw_valid_to: Option<String> = row.get(8)?;
    let raw_created_at: String = row.get(9)?;
    let raw_blob: Vec<u8> = row.get(10)?;

    let parsed = (|| -> Result<EmbeddingRecord, SemanticError> {
        let trait_key = AttrKey::new(raw_key)?;
        let valid_from = parse_timestamp(&raw_valid_from)?;
        let valid_to = raw_valid_to.as_deref().map(parse_timestamp).transpose()?;
        let created_at = parse_timestamp(&raw_created_at)?;
        let vector = bytes_to_f32_vec(&raw_blob)?;
        let dimensions =
            usize::try_from(raw_dims).map_err(|_| SemanticError::InvalidDimensions(0))?;
        validate_vector(&vector, dimensions)?;
        Ok(EmbeddingRecord {
            id: EmbeddingId::new(raw_id),
            node_id: NodeId::new(raw_node_id),
            trait_key,
            revision: Revision::new(raw_rev),
            attr_id: AttrId::new(raw_attr_id),
            model,
            dimensions,
            valid_from,
            valid_to,
            created_at,
            vector,
        })
    })();

    Ok(parsed)
}
