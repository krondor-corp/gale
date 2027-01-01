//! Hiring-history event rows: immutable, dated facts about vacancies,
//! applications, offers, hires, transfers and exits.
//!
//! Two clocks, as in the trait graph: `occurred_at` is when the event
//! happened, `created_revision` is the revision at which the store learned it.

use chrono::{DateTime, Utc};
use rusqlite::{named_params, params, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{ExternalId, HistEventId, NodeId, Revision};
use crate::time::{format_timestamp, parse_timestamp};

use super::kind::HistKind;

/// A stored hiring-history event, with its teacher and school resolved back to
/// node external ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistEvent {
    pub id: HistEventId,
    pub external_id: ExternalId,
    pub kind: HistKind,
    /// When the event happened.
    pub occurred_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teacher: Option<ExternalId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub school: Option<ExternalId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacancy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
    pub source: String,
    /// The revision at which the store learned of the event.
    pub created_revision: Revision,
}

/// What recording an event did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistWriteOutcome {
    Created,
    /// The same fact was already stored under this external id.
    Unchanged,
}

/// An event to store: teacher and school already resolved to node ids.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewHistEvent {
    pub external_id: ExternalId,
    pub kind: HistKind,
    pub occurred_at: DateTime<Utc>,
    pub teacher: Option<(NodeId, ExternalId)>,
    pub school: Option<(NodeId, ExternalId)>,
    pub vacancy: Option<String>,
    pub outcome: Option<String>,
    pub payload: Option<Value>,
    pub source: String,
}

impl HistEvent {
    /// The external id of the event this one corrects (`payload.supersedes`).
    pub fn supersedes(&self) -> Option<&str> {
        self.payload.as_ref()?.get("supersedes")?.as_str()
    }

    /// Fetch an event by its external id.
    pub fn by_external_id(
        external_id: &ExternalId,
        db: &Database,
    ) -> Result<Option<Self>, StoreError> {
        by_external_id_in_conn(external_id, db.conn())
    }

    /// Every event the store knew of at `revision` that had happened by
    /// `valid_ts`, ordered by `occurred_at` then `id`.
    ///
    /// Bitemporal like [`crate::GraphSnapshot::known_at`]: events loaded after
    /// `revision` are hidden however early they happened, so a fit made as of
    /// `revision` cannot see history learned later. Events are never closed, so
    /// there is no close to ignore.
    pub fn list_known_at(
        valid_ts: DateTime<Utc>,
        revision: Revision,
        db: &Database,
    ) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(&format!(
            "{SELECT_EVENT}
             WHERE h.occurred_at <= :valid_ts AND h.created_revision <= :revision
             ORDER BY h.occurred_at ASC, h.id ASC"
        ))?;
        let rows = stmt.query_map(
            named_params! {
                ":valid_ts": format_timestamp(valid_ts),
                ":revision": revision.as_i64(),
            },
            row_to_event,
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Look up an event inside an open transaction (seeing uncommitted writes).
    pub(crate) fn by_external_id_in_tx(
        external_id: &ExternalId,
        tx: &Transaction<'_>,
    ) -> Result<Option<Self>, StoreError> {
        by_external_id_in_conn(external_id, tx)
    }

    pub(crate) fn insert_in_tx(
        tx: &Transaction<'_>,
        event: NewHistEvent,
        revision: Revision,
    ) -> Result<Self, StoreError> {
        let payload = event.payload.as_ref().map(Value::to_string);
        tx.execute(
            "INSERT INTO hist_event (external_id, kind, occurred_at, teacher_id, school_id,
                                     vacancy_ref, outcome, payload_json, source, created_revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                event.external_id.as_str(),
                event.kind.as_str(),
                format_timestamp(event.occurred_at),
                event.teacher.as_ref().map(|(id, _)| id.as_i64()),
                event.school.as_ref().map(|(id, _)| id.as_i64()),
                event.vacancy,
                event.outcome,
                payload,
                event.source,
                revision.as_i64(),
            ],
        )?;
        Ok(Self {
            id: HistEventId::new(tx.last_insert_rowid()),
            external_id: event.external_id,
            kind: event.kind,
            occurred_at: event.occurred_at,
            teacher: event.teacher.map(|(_, ext)| ext),
            school: event.school.map(|(_, ext)| ext),
            vacancy: event.vacancy,
            outcome: event.outcome,
            payload: event.payload,
            source: event.source,
            created_revision: revision,
        })
    }

    /// Whether `event` records the same fact as this stored row. Provenance
    /// (`source`) is not part of the fact, so reloading a renamed file is a
    /// no-op.
    pub(crate) fn same_fact(&self, event: &NewHistEvent) -> bool {
        self.kind == event.kind
            && self.occurred_at == event.occurred_at
            && self.teacher.as_ref() == event.teacher.as_ref().map(|(_, ext)| ext)
            && self.school.as_ref() == event.school.as_ref().map(|(_, ext)| ext)
            && self.vacancy == event.vacancy
            && self.outcome == event.outcome
            && self.payload == event.payload
    }
}

const SELECT_EVENT: &str = "SELECT h.id, h.external_id, h.kind, h.occurred_at, t.external_id,
        s.external_id, h.vacancy_ref, h.outcome, h.payload_json, h.source, h.created_revision
 FROM hist_event h
 LEFT JOIN nodes t ON t.id = h.teacher_id
 LEFT JOIN nodes s ON s.id = h.school_id";

fn by_external_id_in_conn(
    external_id: &ExternalId,
    conn: &rusqlite::Connection,
) -> Result<Option<HistEvent>, StoreError> {
    conn.query_row(
        &format!("{SELECT_EVENT} WHERE h.external_id = ?1"),
        params![external_id.as_str()],
        row_to_event,
    )
    .optional()?
    .transpose()
}

fn row_to_event(row: &Row<'_>) -> rusqlite::Result<Result<HistEvent, StoreError>> {
    let id = HistEventId::new(row.get(0)?);
    let external_id = ExternalId::from_db(row.get(1)?);
    let raw_kind: String = row.get(2)?;
    let raw_occurred_at: String = row.get(3)?;
    let teacher = row.get::<_, Option<String>>(4)?.map(ExternalId::from_db);
    let school = row.get::<_, Option<String>>(5)?.map(ExternalId::from_db);
    let vacancy: Option<String> = row.get(6)?;
    let outcome: Option<String> = row.get(7)?;
    let raw_payload: Option<String> = row.get(8)?;
    let source: String = row.get(9)?;
    let created_revision = Revision::new(row.get(10)?);
    Ok((|| {
        Ok(HistEvent {
            id,
            external_id,
            kind: HistKind::from_db(&raw_kind)?,
            occurred_at: parse_timestamp(&raw_occurred_at)?,
            teacher,
            school,
            vacancy,
            outcome,
            payload: raw_payload
                .map(|raw| serde_json::from_str(&raw))
                .transpose()
                .map_err(|source| StoreError::CorruptJson { source })?,
            source,
            created_revision,
        })
    })())
}
