//! Directed trait edge model, neighbor views, and temporal queries.

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{EdgeId, NodeId, Relation, Revision};
use crate::models::known_at::{self, KnownAt};
use crate::models::node::{row_to_node_at, Node};
use crate::time::{format_timestamp, parse_timestamp};

/// A time-versioned directed trait edge between two nodes.
///
/// Validity is half-open `[valid_from, valid_to)`: an edge is active at `t`
/// iff `valid_from <= t` and (`valid_to` is `None` or `valid_to > t`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub id: EdgeId,
    pub src: NodeId,
    pub rel: Relation,
    pub dst: NodeId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    pub source: String,
    pub valid_from: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<DateTime<Utc>>,
    pub created_revision: Revision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_revision: Option<Revision>,
}

/// Traversal direction for neighbor queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Outgoing,
    Incoming,
}

/// A neighboring node paired with the edge connecting it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Neighbor {
    pub node: Node,
    pub edge: Edge,
}

/// Outcome of setting a trait (edge or scalar attribute) inside a write batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraitWriteOutcome {
    Created,
    Replaced,
    Unchanged,
}

impl Edge {
    /* Getters */

    /// Whether this edge row is currently open (`valid_to` is `None`).
    pub fn is_current(&self) -> bool {
        self.valid_to.is_none()
    }

    /* Queries */

    /// All edges active as of `as_of` (or currently open when `None`), ordered by `id`.
    pub fn list_as_of(
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let mut out = Vec::new();
        match as_of {
            Some(ts) => {
                let ts_str = format_timestamp(ts);
                let mut stmt = db.conn().prepare(
                    "SELECT id, src, rel, dst, value, weight, source,
                            valid_from, valid_to, created_revision, closed_revision
                     FROM edges
                     WHERE valid_from <= ?1 AND (valid_to IS NULL OR valid_to > ?1)
                     ORDER BY id ASC",
                )?;
                let rows = stmt.query_map(params![ts_str], row_to_edge)?;
                for row in rows {
                    out.push(row??);
                }
            }
            None => {
                let mut stmt = db.conn().prepare(
                    "SELECT id, src, rel, dst, value, weight, source,
                            valid_from, valid_to, created_revision, closed_revision
                     FROM edges
                     WHERE valid_to IS NULL
                     ORDER BY id ASC",
                )?;
                let rows = stmt.query_map([], row_to_edge)?;
                for row in rows {
                    out.push(row??);
                }
            }
        }
        Ok(out)
    }

    /// All edges known at `revision` to be active at `valid_ts`, ordered by `id`.
    ///
    /// Bitemporal: edges created after `revision` are hidden however early their
    /// `valid_from`, and closes recorded after `revision` are ignored (see
    /// [`crate::GraphSnapshot::known_at`]).
    pub fn list_known_at(
        valid_ts: DateTime<Utc>,
        revision: Revision,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let known = KnownAt::new(valid_ts, revision);
        let mut stmt = db.conn().prepare(&format!(
            "SELECT id, src, rel, dst, value, weight, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM edges
             WHERE {}
             ORDER BY id ASC",
            known_at::predicate("")
        ))?;
        let rows = stmt.query_map(&known.params()[..], row_to_edge)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Neighbors of `node` in `direction`, optionally filtered by `rel`, as of `as_of`
    /// (or current when `as_of` is `None`).
    pub fn neighbors(
        node: NodeId,
        rel: Option<&Relation>,
        direction: Direction,
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Vec<Neighbor>, StoreError> {
        let (join_col, filter_col) = match direction {
            Direction::Outgoing => ("e.dst", "e.src"),
            Direction::Incoming => ("e.src", "e.dst"),
        };

        let mut sql = format!(
            "SELECT e.id, e.src, e.rel, e.dst, e.value, e.weight, e.source,
                    e.valid_from, e.valid_to, e.created_revision, e.closed_revision,
                    n.id, n.kind, n.external_id, n.label, n.created_at, n.created_revision
             FROM edges e
             JOIN nodes n ON n.id = {join_col}
             WHERE {filter_col} = ?1"
        );

        let mut param_values: Vec<rusqlite::types::Value> = vec![node.as_i64().into()];

        if let Some(r) = rel {
            param_values.push(r.as_str().to_string().into());
            sql.push_str(&format!(" AND e.rel = ?{}", param_values.len()));
        }

        match as_of {
            Some(ts) => {
                param_values.push(format_timestamp(ts).into());
                let idx = param_values.len();
                sql.push_str(&format!(
                    " AND e.valid_from <= ?{idx} AND (e.valid_to IS NULL OR e.valid_to > ?{idx})
                      AND n.created_at <= ?{idx}"
                ));
            }
            None => {
                sql.push_str(" AND e.valid_to IS NULL");
            }
        }

        sql.push_str(" ORDER BY e.rel ASC, n.external_id ASC, e.id ASC");

        let mut stmt = db.conn().prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(param_values), row_to_neighbor)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Full append-only history of outgoing edges from `src`, optionally filtered by `rel`.
    pub fn history_neighbors(
        src: NodeId,
        rel: Option<&Relation>,
        db: &Database,
    ) -> Result<Vec<Neighbor>, StoreError> {
        let mut sql = String::from(
            "SELECT e.id, e.src, e.rel, e.dst, e.value, e.weight, e.source,
                    e.valid_from, e.valid_to, e.created_revision, e.closed_revision,
                    n.id, n.kind, n.external_id, n.label, n.created_at, n.created_revision
             FROM edges e
             JOIN nodes n ON n.id = e.dst
             WHERE e.src = ?1",
        );

        let mut param_values: Vec<rusqlite::types::Value> = vec![src.as_i64().into()];
        if let Some(r) = rel {
            param_values.push(r.as_str().to_string().into());
            sql.push_str(&format!(" AND e.rel = ?{}", param_values.len()));
        }
        sql.push_str(" ORDER BY e.rel ASC, n.external_id ASC, e.id ASC");

        let mut stmt = db.conn().prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(param_values), row_to_neighbor)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Edges opened strictly after `since`, ordered by `id`.
    pub fn opened_since(since: DateTime<Utc>, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, src, rel, dst, value, weight, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM edges
             WHERE valid_from > ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![format_timestamp(since)], row_to_edge)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Edges closed strictly after `since`, ordered by `id`.
    pub fn closed_since(since: DateTime<Utc>, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, src, rel, dst, value, weight, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM edges
             WHERE valid_to IS NOT NULL AND valid_to > ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![format_timestamp(since)], row_to_edge)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    pub(crate) fn find_open_in_tx(
        tx: &Transaction<'_>,
        src: NodeId,
        rel: &Relation,
        dst: NodeId,
    ) -> Result<Option<Self>, StoreError> {
        tx.query_row(
            "SELECT id, src, rel, dst, value, weight, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM edges
             WHERE src = ?1 AND rel = ?2 AND dst = ?3 AND valid_to IS NULL",
            params![src.as_i64(), rel.as_str(), dst.as_i64()],
            row_to_edge,
        )
        .optional()?
        .transpose()
    }

    pub(crate) fn close_in_tx(
        tx: &Transaction<'_>,
        id: EdgeId,
        at: DateTime<Utc>,
        revision: Revision,
    ) -> Result<(), StoreError> {
        tx.execute(
            "UPDATE edges SET valid_to = ?1, closed_revision = ?2 WHERE id = ?3",
            params![format_timestamp(at), revision.as_i64(), id.as_i64()],
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_in_tx(
        tx: &Transaction<'_>,
        src: NodeId,
        rel: &Relation,
        dst: NodeId,
        value: Option<Value>,
        weight: Option<f64>,
        source: &str,
        at: DateTime<Utc>,
        revision: Revision,
    ) -> Result<Self, StoreError> {
        let encoded_value = value
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|source| StoreError::CorruptJson { source })?;

        tx.execute(
            "INSERT INTO edges (src, rel, dst, value, weight, source, valid_from, valid_to, created_revision, closed_revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, NULL)",
            params![
                src.as_i64(),
                rel.as_str(),
                dst.as_i64(),
                encoded_value,
                weight,
                source,
                format_timestamp(at),
                revision.as_i64(),
            ],
        )?;

        Ok(Self {
            id: EdgeId::new(tx.last_insert_rowid()),
            src,
            rel: rel.clone(),
            dst,
            value,
            weight,
            source: source.to_string(),
            valid_from: at,
            valid_to: None,
            created_revision: revision,
            closed_revision: None,
        })
    }
}

fn row_to_edge_at(row: &Row<'_>, offset: usize) -> rusqlite::Result<Result<Edge, StoreError>> {
    let raw_id: i64 = row.get(offset)?;
    let raw_src: i64 = row.get(offset + 1)?;
    let raw_rel: String = row.get(offset + 2)?;
    let raw_dst: i64 = row.get(offset + 3)?;
    let raw_value: Option<String> = row.get(offset + 4)?;
    let weight: Option<f64> = row.get(offset + 5)?;
    let source: String = row.get(offset + 6)?;
    let raw_valid_from: String = row.get(offset + 7)?;
    let raw_valid_to: Option<String> = row.get(offset + 8)?;
    let raw_created_rev: i64 = row.get(offset + 9)?;
    let raw_closed_rev: Option<i64> = row.get(offset + 10)?;

    let parsed = (|| -> Result<Edge, StoreError> {
        let value = raw_value
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|source| StoreError::CorruptJson { source })?;
        let valid_from = parse_timestamp(&raw_valid_from)?;
        let valid_to = raw_valid_to.as_deref().map(parse_timestamp).transpose()?;
        Ok(Edge {
            id: EdgeId::new(raw_id),
            src: NodeId::new(raw_src),
            rel: Relation::from_db(raw_rel),
            dst: NodeId::new(raw_dst),
            value,
            weight,
            source,
            valid_from,
            valid_to,
            created_revision: Revision::new(raw_created_rev),
            closed_revision: raw_closed_rev.map(Revision::new),
        })
    })();

    Ok(parsed)
}

fn row_to_edge(row: &Row<'_>) -> rusqlite::Result<Result<Edge, StoreError>> {
    row_to_edge_at(row, 0)
}

fn row_to_neighbor(row: &Row<'_>) -> rusqlite::Result<Result<Neighbor, StoreError>> {
    let edge = row_to_edge_at(row, 0)?;
    let node = row_to_node_at(row, 11)?;
    Ok(edge.and_then(|edge| node.map(|node| Neighbor { node, edge })))
}
