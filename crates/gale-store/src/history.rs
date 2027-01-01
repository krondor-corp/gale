//! Hiring-history JSONL ingest — one dated event per line, applied atomically
//! as a single revision and idempotent on the event's `external_id`.

use std::io::BufRead;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::batch::WriteBatch;
use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{ExternalId, NodeId, Revision};
use crate::models::{HistKind, HistWriteOutcome, NewHistEvent};

/// Options controlling a single history ingest batch.
#[derive(Debug, Clone)]
pub struct HistoryIngestOptions {
    /// Provenance recorded on events that omit `source`
    /// (`mock:gale-seed@<sha>` or `doe:<file>`).
    pub default_source: String,
    /// Timestamp of the revision the batch creates: when the store learned it.
    pub at: DateTime<Utc>,
    pub summary: Option<String>,
}

impl HistoryIngestOptions {
    pub fn new(default_source: impl Into<String>, at: DateTime<Utc>) -> Self {
        Self {
            default_source: default_source.into(),
            at,
            summary: None,
        }
    }

    pub fn with_summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }
}

/// Summary returned after ingesting a history JSONL stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryIngestReport {
    pub revision: Revision,
    pub changed: bool,
    pub timestamp: DateTime<Utc>,
    pub lines: usize,
    pub events_created: usize,
    /// New events that correct an earlier one (`payload.supersedes`).
    pub corrections: usize,
    pub unchanged: usize,
}

/// One history JSONL line: a dated event about a teacher and/or school.
///
/// Deserialized by [`ingest_history_reader`]; serialized by generators that
/// write history files, so both sides share one shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryRecord {
    pub external_id: String,
    pub kind: HistKind,
    /// When the event happened.
    pub at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teacher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub school: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vacancy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Apply every history event from `reader` inside a single revision.
///
/// Blank lines are ignored. A malformed line, an unknown `kind`, an unknown
/// teacher or school node, a missing or stray teacher, a `supersedes` naming
/// no known event, or a changed event under an existing `external_id` aborts
/// the whole batch (nothing is written) and returns
/// [`StoreError::IngestLine`] with the 1-based line number. Reloading the same
/// events creates nothing and allocates no revision.
pub fn ingest_history_reader<R: BufRead>(
    db: &mut Database,
    reader: R,
    options: &HistoryIngestOptions,
) -> Result<HistoryIngestReport, StoreError> {
    let mut batch = WriteBatch::begin(db, options.at)?.with_source(&options.default_source);
    if let Some(summary) = &options.summary {
        batch = batch.with_summary(summary);
    }

    let mut report = HistoryIngestReport {
        revision: Revision::ZERO,
        changed: false,
        timestamp: options.at,
        lines: 0,
        events_created: 0,
        corrections: 0,
        unchanged: 0,
    };

    for (idx, line_result) in reader.lines().enumerate() {
        let line_no = idx + 1;
        let line = line_result?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        report.lines += 1;

        let line_err = |message: String| StoreError::IngestLine {
            line: line_no,
            message,
        };
        let record: HistoryRecord =
            serde_json::from_str(trimmed).map_err(|err| line_err(err.to_string()))?;
        let event = resolve(&batch, record, &options.default_source).map_err(line_err)?;
        let is_correction = event
            .payload
            .as_ref()
            .is_some_and(|p| p.get("supersedes").is_some());

        let (_, outcome) = batch
            .record_hist_event(event)
            .map_err(|err| line_err(err.to_string()))?;
        match outcome {
            HistWriteOutcome::Created => {
                report.events_created += 1;
                if is_correction {
                    report.corrections += 1;
                }
            }
            HistWriteOutcome::Unchanged => report.unchanged += 1,
        }
    }

    let committed = batch.commit()?;
    report.revision = committed.revision;
    report.changed = committed.changed;
    report.timestamp = committed.timestamp;
    Ok(report)
}

/// Check one record against the table's rules and resolve its nodes.
fn resolve(
    batch: &WriteBatch<'_>,
    record: HistoryRecord,
    default_source: &str,
) -> Result<NewHistEvent, String> {
    let external_id = ExternalId::new(record.external_id).map_err(|e| e.to_string())?;
    let kind = record.kind;

    let teacher = match (kind.has_teacher(), record.teacher) {
        (true, Some(t)) => Some(node(batch, "teacher", t)?),
        (true, None) => return Err(format!("`{kind}` event requires `teacher`")),
        (false, Some(_)) => return Err(format!("`{kind}` event takes no `teacher`")),
        (false, None) => None,
    };
    let school = match record.school {
        Some(s) => Some(node(batch, "school", s)?),
        None => return Err(format!("`{kind}` event requires `school`")),
    };

    if let Some(supersedes) = record.payload.as_ref().and_then(|p| p.get("supersedes")) {
        let target = supersedes
            .as_str()
            .ok_or("`payload.supersedes` must be an event external_id string")?;
        let target = ExternalId::new(target).map_err(|e| e.to_string())?;
        if target == external_id {
            return Err(format!("event `{external_id}` cannot supersede itself"));
        }
        if batch
            .hist_event_by_external_id(&target)
            .map_err(|e| e.to_string())?
            .is_none()
        {
            return Err(format!(
                "`payload.supersedes` names unknown event `{target}`"
            ));
        }
    }

    Ok(NewHistEvent {
        external_id,
        kind,
        occurred_at: record.at,
        teacher,
        school,
        vacancy: record.vacancy,
        outcome: record.outcome,
        payload: record.payload.filter(|p| !p.is_null()),
        source: record.source.unwrap_or_else(|| default_source.to_string()),
    })
}

fn node(batch: &WriteBatch<'_>, role: &str, raw: String) -> Result<(NodeId, ExternalId), String> {
    let external_id = ExternalId::new(raw).map_err(|e| e.to_string())?;
    let node = batch
        .node_by_external_id(&external_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("unknown {role} node `{external_id}`"))?;
    Ok((node.id, external_id))
}
