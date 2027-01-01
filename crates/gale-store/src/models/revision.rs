//! Change-log revision records — one monotonically increasing revision per write batch.

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::Revision;
use crate::time::{format_timestamp, parse_timestamp};

/// Metadata recorded for a single write-batch revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionRecord {
    pub revision: Revision,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl RevisionRecord {
    /// Latest revision in the store, or [`Revision::ZERO`] if no writes have occurred.
    pub fn latest(db: &Database) -> Result<Revision, StoreError> {
        latest_in_conn(db.conn())
    }

    /// Latest revision active at or before `ts`, or [`Revision::ZERO`] if none.
    pub fn as_of(ts: DateTime<Utc>, db: &Database) -> Result<Revision, StoreError> {
        let ts_str = format_timestamp(ts);
        let rev: Option<i64> = db.conn().query_row(
            "SELECT MAX(revision) FROM revisions WHERE created_at <= ?1",
            params![ts_str],
            |row| row.get(0),
        )?;
        Ok(rev.map(Revision::new).unwrap_or(Revision::ZERO))
    }

    /// The valid time a read pinned to `rev` sees: the latest batch timestamp
    /// among revisions `1..=rev` (batches can be back-dated, so this is not
    /// always `rev`'s own timestamp). `None` if no such revision exists.
    pub fn valid_through(
        rev: Revision,
        db: &Database,
    ) -> Result<Option<DateTime<Utc>>, StoreError> {
        let raw: Option<String> = db.conn().query_row(
            "SELECT MAX(created_at) FROM revisions WHERE revision <= ?1",
            params![rev.as_i64()],
            |row| row.get(0),
        )?;
        raw.map(|r| parse_timestamp(&r)).transpose()
    }

    /// Fetch a single revision record by number.
    pub fn get(rev: Revision, db: &Database) -> Result<Option<Self>, StoreError> {
        db.conn()
            .query_row(
                "SELECT revision, created_at, source, summary
                 FROM revisions
                 WHERE revision = ?1",
                params![rev.as_i64()],
                row_to_revision,
            )
            .optional()?
            .transpose()
    }

    /// All revision records created strictly after `since`, ordered ascending.
    pub fn list_since(since: DateTime<Utc>, db: &Database) -> Result<Vec<Self>, StoreError> {
        let since_str = format_timestamp(since);
        let mut stmt = db.conn().prepare(
            "SELECT revision, created_at, source, summary
             FROM revisions
             WHERE created_at > ?1
             ORDER BY revision ASC",
        )?;
        let rows = stmt.query_map(params![since_str], row_to_revision)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    pub(crate) fn insert_in_tx(
        tx: &Transaction<'_>,
        at: DateTime<Utc>,
        source: Option<&str>,
        summary: Option<&str>,
    ) -> Result<Revision, StoreError> {
        tx.execute(
            "INSERT INTO revisions (created_at, source, summary) VALUES (?1, ?2, ?3)",
            params![format_timestamp(at), source, summary],
        )?;
        Ok(Revision::new(tx.last_insert_rowid()))
    }
}

pub(crate) fn latest_in_conn(conn: &rusqlite::Connection) -> Result<Revision, StoreError> {
    let rev: Option<i64> =
        conn.query_row("SELECT MAX(revision) FROM revisions", [], |row| row.get(0))?;
    Ok(rev.map(Revision::new).unwrap_or(Revision::ZERO))
}

fn row_to_revision(row: &Row<'_>) -> rusqlite::Result<Result<RevisionRecord, StoreError>> {
    let raw_rev: i64 = row.get(0)?;
    let raw_ts: String = row.get(1)?;
    let source: Option<String> = row.get(2)?;
    let summary: Option<String> = row.get(3)?;
    Ok(parse_timestamp(&raw_ts).map(|created_at| RevisionRecord {
        revision: Revision::new(raw_rev),
        created_at,
        source,
        summary,
    }))
}
