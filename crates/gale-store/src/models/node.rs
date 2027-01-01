//! Graph node model and queries.

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{ExternalId, NodeId, NodeKind, Revision};
use crate::models::known_at::KnownAt;
use crate::time::{format_timestamp, parse_timestamp};

/// A vertex in the trait knowledge graph (applicant, employer, vacancy, credential, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub kind: NodeKind,
    pub external_id: ExternalId,
    pub label: String,
    pub created_at: DateTime<Utc>,
    pub created_revision: Revision,
}

/// Outcome of upserting a node inside a write batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeWriteOutcome {
    Created,
    Updated,
    Unchanged,
}

impl Node {
    /// Fetch a node by internal [`NodeId`].
    pub fn get(id: NodeId, db: &Database) -> Result<Option<Self>, StoreError> {
        db.conn()
            .query_row(
                "SELECT id, kind, external_id, label, created_at, created_revision
                 FROM nodes
                 WHERE id = ?1",
                params![id.as_i64()],
                row_to_node,
            )
            .optional()?
            .transpose()
    }

    /// Fetch a node by its unique [`ExternalId`].
    pub fn by_external_id(
        external_id: &ExternalId,
        db: &Database,
    ) -> Result<Option<Self>, StoreError> {
        by_external_id_in_conn(external_id, db.conn())
    }

    /// Fetch a node by [`ExternalId`] if it existed at or before `as_of`
    /// (or unconditionally when `as_of` is `None`).
    pub fn by_external_id_as_of(
        external_id: &ExternalId,
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Option<Self>, StoreError> {
        let Some(node) = Self::by_external_id(external_id, db)? else {
            return Ok(None);
        };
        if let Some(ts) = as_of {
            if node.created_at > ts {
                return Ok(None);
            }
        }
        Ok(Some(node))
    }

    /// List all nodes existing as of `as_of` (or all nodes when `None`), ordered by `id`.
    pub fn list_as_of(
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        Self::list_by_kind_as_of(None, as_of, db)
    }

    /// All nodes known at `revision` to exist at `valid_ts`, ordered by `id`.
    ///
    /// Nodes are never closed, so this is `created_at <= valid_ts` and
    /// `created_revision <= revision`. Labels are updated in place without a
    /// revision trail, so a node read this way carries its current label.
    pub fn list_known_at(
        valid_ts: DateTime<Utc>,
        revision: Revision,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let known = KnownAt::new(valid_ts, revision);
        let mut stmt = db.conn().prepare(
            "SELECT id, kind, external_id, label, created_at, created_revision
             FROM nodes
             WHERE created_at <= :valid_ts AND created_revision <= :revision
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(&known.params()[..], row_to_node)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// List nodes optionally filtered by `kind`, existing as of `as_of`
    /// (or all matching nodes when `None`), ordered by `id`.
    pub fn list_by_kind_as_of(
        kind: Option<&NodeKind>,
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let mut sql = String::from(
            "SELECT id, kind, external_id, label, created_at, created_revision
             FROM nodes",
        );
        let mut clauses: Vec<String> = Vec::new();
        let mut param_values: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(k) = kind {
            param_values.push(k.as_str().to_string().into());
            clauses.push(format!("kind = ?{}", param_values.len()));
        }
        if let Some(ts) = as_of {
            param_values.push(format_timestamp(ts).into());
            clauses.push(format!("created_at <= ?{}", param_values.len()));
        }
        if !clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&clauses.join(" AND "));
        }
        sql.push_str(" ORDER BY id ASC");

        let mut stmt = db.conn().prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(param_values), row_to_node)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Nodes created strictly after `since`, ordered by `id`.
    pub fn created_since(since: DateTime<Utc>, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, kind, external_id, label, created_at, created_revision
             FROM nodes
             WHERE created_at > ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![format_timestamp(since)], row_to_node)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    pub(crate) fn by_external_id_in_tx(
        external_id: &ExternalId,
        tx: &Transaction<'_>,
    ) -> Result<Option<Self>, StoreError> {
        by_external_id_in_conn(external_id, tx)
    }

    pub(crate) fn insert_in_tx(
        tx: &Transaction<'_>,
        kind: &NodeKind,
        external_id: &ExternalId,
        label: &str,
        at: DateTime<Utc>,
        revision: Revision,
    ) -> Result<Self, StoreError> {
        tx.execute(
            "INSERT INTO nodes (kind, external_id, label, created_at, created_revision)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                kind.as_str(),
                external_id.as_str(),
                label,
                format_timestamp(at),
                revision.as_i64(),
            ],
        )?;
        Ok(Self {
            id: NodeId::new(tx.last_insert_rowid()),
            kind: kind.clone(),
            external_id: external_id.clone(),
            label: label.to_string(),
            created_at: at,
            created_revision: revision,
        })
    }

    pub(crate) fn update_label_in_tx(
        tx: &Transaction<'_>,
        id: NodeId,
        label: &str,
    ) -> Result<(), StoreError> {
        tx.execute(
            "UPDATE nodes SET label = ?1 WHERE id = ?2",
            params![label, id.as_i64()],
        )?;
        Ok(())
    }
}

fn by_external_id_in_conn(
    external_id: &ExternalId,
    conn: &rusqlite::Connection,
) -> Result<Option<Node>, StoreError> {
    conn.query_row(
        "SELECT id, kind, external_id, label, created_at, created_revision
         FROM nodes
         WHERE external_id = ?1",
        params![external_id.as_str()],
        row_to_node,
    )
    .optional()?
    .transpose()
}

pub(crate) fn row_to_node_at(
    row: &Row<'_>,
    offset: usize,
) -> rusqlite::Result<Result<Node, StoreError>> {
    let raw_id: i64 = row.get(offset)?;
    let raw_kind: String = row.get(offset + 1)?;
    let raw_ext: String = row.get(offset + 2)?;
    let label: String = row.get(offset + 3)?;
    let raw_ts: String = row.get(offset + 4)?;
    let raw_rev: i64 = row.get(offset + 5)?;
    Ok(parse_timestamp(&raw_ts).map(|created_at| Node {
        id: NodeId::new(raw_id),
        kind: NodeKind::from_db(raw_kind),
        external_id: ExternalId::from_db(raw_ext),
        label,
        created_at,
        created_revision: Revision::new(raw_rev),
    }))
}

fn row_to_node(row: &Row<'_>) -> rusqlite::Result<Result<Node, StoreError>> {
    row_to_node_at(row, 0)
}
