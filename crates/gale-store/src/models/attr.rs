//! Scalar node attribute model and temporal queries.

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{AttrId, AttrKey, NodeId, Revision};
use crate::models::known_at::{self, KnownAt};
use crate::time::{format_timestamp, parse_timestamp};

/// A time-versioned scalar attribute attached to a node.
///
/// Uses the same append-only `[valid_from, valid_to)` validity semantics as [`crate::Edge`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attr {
    pub id: AttrId,
    pub node_id: NodeId,
    pub key: AttrKey,
    pub value: Value,
    pub source: String,
    pub valid_from: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<DateTime<Utc>>,
    pub created_revision: Revision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_revision: Option<Revision>,
}

impl Attr {
    /* Getters */

    /// Whether this attribute row is currently open (`valid_to` is `None`).
    pub fn is_current(&self) -> bool {
        self.valid_to.is_none()
    }

    /* Queries */

    /// All attributes active as of `as_of` (or currently open when `None`), ordered by `id`.
    pub fn list_as_of(
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let mut out = Vec::new();
        match as_of {
            Some(ts) => {
                let ts_str = format_timestamp(ts);
                let mut stmt = db.conn().prepare(
                    "SELECT id, node_id, key, value, source,
                            valid_from, valid_to, created_revision, closed_revision
                     FROM attrs
                     WHERE valid_from <= ?1 AND (valid_to IS NULL OR valid_to > ?1)
                     ORDER BY id ASC",
                )?;
                let rows = stmt.query_map(params![ts_str], row_to_attr)?;
                for row in rows {
                    out.push(row??);
                }
            }
            None => {
                let mut stmt = db.conn().prepare(
                    "SELECT id, node_id, key, value, source,
                            valid_from, valid_to, created_revision, closed_revision
                     FROM attrs
                     WHERE valid_to IS NULL
                     ORDER BY id ASC",
                )?;
                let rows = stmt.query_map([], row_to_attr)?;
                for row in rows {
                    out.push(row??);
                }
            }
        }
        Ok(out)
    }

    /// All attributes known at `revision` to be active at `valid_ts`, ordered by `id`.
    ///
    /// Same bitemporal semantics as [`crate::Edge::list_known_at`].
    pub fn list_known_at(
        valid_ts: DateTime<Utc>,
        revision: Revision,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let known = KnownAt::new(valid_ts, revision);
        let mut stmt = db.conn().prepare(&format!(
            "SELECT id, node_id, key, value, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM attrs
             WHERE {}
             ORDER BY id ASC",
            known_at::predicate("")
        ))?;
        let rows = stmt.query_map(&known.params()[..], row_to_attr)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Attributes on `node_id` active as of `as_of` (or current when `None`), ordered by key.
    pub fn for_node(
        node_id: NodeId,
        as_of: Option<DateTime<Utc>>,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let mut out = Vec::new();
        match as_of {
            Some(ts) => {
                let ts_str = format_timestamp(ts);
                let mut stmt = db.conn().prepare(
                    "SELECT id, node_id, key, value, source,
                            valid_from, valid_to, created_revision, closed_revision
                     FROM attrs
                     WHERE node_id = ?1
                       AND valid_from <= ?2
                       AND (valid_to IS NULL OR valid_to > ?2)
                     ORDER BY key ASC, id ASC",
                )?;
                let rows = stmt.query_map(params![node_id.as_i64(), ts_str], row_to_attr)?;
                for row in rows {
                    out.push(row??);
                }
            }
            None => {
                let mut stmt = db.conn().prepare(
                    "SELECT id, node_id, key, value, source,
                            valid_from, valid_to, created_revision, closed_revision
                     FROM attrs
                     WHERE node_id = ?1 AND valid_to IS NULL
                     ORDER BY key ASC, id ASC",
                )?;
                let rows = stmt.query_map(params![node_id.as_i64()], row_to_attr)?;
                for row in rows {
                    out.push(row??);
                }
            }
        }
        Ok(out)
    }

    /// Full append-only history of attributes on `node_id`, ordered by key then `id`.
    pub fn history_for_node(node_id: NodeId, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, node_id, key, value, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM attrs
             WHERE node_id = ?1
             ORDER BY key ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![node_id.as_i64()], row_to_attr)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Every attribute row ever recorded (both open and closed), ordered by `id`.
    pub fn list_all(db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, node_id, key, value, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM attrs
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], row_to_attr)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Attribute rows created strictly after `revision`, ordered by `id`.
    pub fn created_after_revision(
        revision: Revision,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, node_id, key, value, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM attrs
             WHERE created_revision > ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![revision.as_i64()], row_to_attr)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Attributes opened strictly after `since`, ordered by `id`.
    pub fn opened_since(since: DateTime<Utc>, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, node_id, key, value, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM attrs
             WHERE valid_from > ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![format_timestamp(since)], row_to_attr)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Attributes closed strictly after `since`, ordered by `id`.
    pub fn closed_since(since: DateTime<Utc>, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, node_id, key, value, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM attrs
             WHERE valid_to IS NOT NULL AND valid_to > ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![format_timestamp(since)], row_to_attr)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    pub(crate) fn find_open_in_tx(
        tx: &Transaction<'_>,
        node_id: NodeId,
        key: &AttrKey,
    ) -> Result<Option<Self>, StoreError> {
        tx.query_row(
            "SELECT id, node_id, key, value, source,
                    valid_from, valid_to, created_revision, closed_revision
             FROM attrs
             WHERE node_id = ?1 AND key = ?2 AND valid_to IS NULL",
            params![node_id.as_i64(), key.as_str()],
            row_to_attr,
        )
        .optional()?
        .transpose()
    }

    pub(crate) fn close_in_tx(
        tx: &Transaction<'_>,
        id: AttrId,
        at: DateTime<Utc>,
        revision: Revision,
    ) -> Result<(), StoreError> {
        tx.execute(
            "UPDATE attrs SET valid_to = ?1, closed_revision = ?2 WHERE id = ?3",
            params![format_timestamp(at), revision.as_i64(), id.as_i64()],
        )?;
        Ok(())
    }

    pub(crate) fn insert_in_tx(
        tx: &Transaction<'_>,
        node_id: NodeId,
        key: &AttrKey,
        value: Value,
        source: &str,
        at: DateTime<Utc>,
        revision: Revision,
    ) -> Result<Self, StoreError> {
        let encoded_value =
            serde_json::to_string(&value).map_err(|source| StoreError::CorruptJson { source })?;

        tx.execute(
            "INSERT INTO attrs (node_id, key, value, source, valid_from, valid_to, created_revision, closed_revision)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, NULL)",
            params![
                node_id.as_i64(),
                key.as_str(),
                encoded_value,
                source,
                format_timestamp(at),
                revision.as_i64(),
            ],
        )?;

        Ok(Self {
            id: AttrId::new(tx.last_insert_rowid()),
            node_id,
            key: key.clone(),
            value,
            source: source.to_string(),
            valid_from: at,
            valid_to: None,
            created_revision: revision,
            closed_revision: None,
        })
    }
}

fn row_to_attr(row: &Row<'_>) -> rusqlite::Result<Result<Attr, StoreError>> {
    let raw_id: i64 = row.get(0)?;
    let raw_node_id: i64 = row.get(1)?;
    let raw_key: String = row.get(2)?;
    let raw_value: String = row.get(3)?;
    let source: String = row.get(4)?;
    let raw_valid_from: String = row.get(5)?;
    let raw_valid_to: Option<String> = row.get(6)?;
    let raw_created_rev: i64 = row.get(7)?;
    let raw_closed_rev: Option<i64> = row.get(8)?;

    let parsed = (|| -> Result<Attr, StoreError> {
        let value = serde_json::from_str(&raw_value)
            .map_err(|source| StoreError::CorruptJson { source })?;
        let valid_from = parse_timestamp(&raw_valid_from)?;
        let valid_to = raw_valid_to.as_deref().map(parse_timestamp).transpose()?;
        Ok(Attr {
            id: AttrId::new(raw_id),
            node_id: NodeId::new(raw_node_id),
            key: AttrKey::from_db(raw_key),
            value,
            source,
            valid_from,
            valid_to,
            created_revision: Revision::new(raw_created_rev),
            closed_revision: raw_closed_rev.map(Revision::new),
        })
    })();

    Ok(parsed)
}
