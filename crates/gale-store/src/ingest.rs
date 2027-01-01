//! JSONL batch ingestion — one node, edge, or scalar attribute per line,
//! applied atomically as a single revision and idempotent on `external_id`.

use std::io::BufRead;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::batch::WriteBatch;
use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{AttrKey, ExternalId, NodeKind, Relation, Revision};
use crate::models::{NodeWriteOutcome, TraitWriteOutcome};

/// Options controlling a single JSONL ingest batch.
#[derive(Debug, Clone)]
pub struct IngestOptions {
    pub default_source: String,
    pub at: DateTime<Utc>,
    pub summary: Option<String>,
}

impl IngestOptions {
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

/// Summary returned after ingesting a JSONL stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestReport {
    pub revision: Revision,
    pub changed: bool,
    pub timestamp: DateTime<Utc>,
    pub lines: usize,
    pub nodes_created: usize,
    pub nodes_updated: usize,
    pub edges_created: usize,
    pub edges_replaced: usize,
    pub edges_closed: usize,
    pub attrs_created: usize,
    pub attrs_replaced: usize,
    pub attrs_closed: usize,
    pub unchanged: usize,
}

/// One JSONL ingest line: a node, an edge, or a scalar attribute.
///
/// Deserialized by [`ingest_reader`]; serialized by generators (such as
/// `gale-seed`) that write ingest files, so both sides share one shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IngestRecord {
    Node {
        kind: String,
        external_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Edge {
        src: String,
        rel: String,
        dst: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weight: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        unset: bool,
    },
    Attr {
        node: String,
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        unset: bool,
    },
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Optional domain schema validator invoked on every JSONL record during ingest.
///
/// Implementations live outside `gale-store` (e.g. `gale_doe::DoeSchema`) so
/// the store remains domain-agnostic while still enforcing strict vocabulary
/// validation atomically inside the ingest transaction.
pub trait IngestValidator {
    fn validate_node(&self, kind: &NodeKind, external_id: &ExternalId) -> Result<(), String>;
    fn validate_edge(
        &self,
        src_kind: &NodeKind,
        rel: &Relation,
        dst_kind: &NodeKind,
    ) -> Result<(), String>;
    fn validate_attr(
        &self,
        node_kind: &NodeKind,
        key: &AttrKey,
        value: Option<&Value>,
    ) -> Result<(), String>;
}

/// Apply all JSONL records from `reader` inside a single revision.
///
/// Blank lines are ignored. Any malformed line or unknown node reference aborts
/// the entire transaction and returns [`StoreError::IngestLine`] with the
/// 1-based line number.
pub fn ingest_reader<R: BufRead>(
    db: &mut Database,
    reader: R,
    options: &IngestOptions,
) -> Result<IngestReport, StoreError> {
    ingest_reader_impl(db, reader, options, None)
}

/// Apply all JSONL records from `reader` inside a single revision, validating
/// every node kind, relation, endpoint pair, and attribute against `validator`.
///
/// Any schema violation aborts the entire transaction and returns
/// [`StoreError::IngestLine`] with the 1-based line number.
pub fn ingest_reader_with_validator<R: BufRead>(
    db: &mut Database,
    reader: R,
    options: &IngestOptions,
    validator: &dyn IngestValidator,
) -> Result<IngestReport, StoreError> {
    ingest_reader_impl(db, reader, options, Some(validator))
}

fn ingest_reader_impl<R: BufRead>(
    db: &mut Database,
    reader: R,
    options: &IngestOptions,
    validator: Option<&dyn IngestValidator>,
) -> Result<IngestReport, StoreError> {
    let mut batch = WriteBatch::begin(db, options.at)?.with_source(&options.default_source);
    if let Some(summary) = &options.summary {
        batch = batch.with_summary(summary);
    }

    let mut report = IngestReport {
        revision: Revision::ZERO,
        changed: false,
        timestamp: options.at,
        lines: 0,
        nodes_created: 0,
        nodes_updated: 0,
        edges_created: 0,
        edges_replaced: 0,
        edges_closed: 0,
        attrs_created: 0,
        attrs_replaced: 0,
        attrs_closed: 0,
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

        let record: IngestRecord =
            serde_json::from_str(trimmed).map_err(|err| StoreError::IngestLine {
                line: line_no,
                message: err.to_string(),
            })?;

        apply_record(
            &mut batch,
            record,
            &options.default_source,
            validator,
            &mut report,
            line_no,
        )?;
    }

    let committed = batch.commit()?;
    report.revision = committed.revision;
    report.changed = committed.changed;
    report.timestamp = committed.timestamp;
    Ok(report)
}

fn apply_record(
    batch: &mut WriteBatch<'_>,
    record: IngestRecord,
    default_source: &str,
    validator: Option<&dyn IngestValidator>,
    report: &mut IngestReport,
    line_no: usize,
) -> Result<(), StoreError> {
    let map_err = |err: StoreError| StoreError::IngestLine {
        line: line_no,
        message: err.to_string(),
    };
    let map_schema_err = |message: String| StoreError::IngestLine {
        line: line_no,
        message,
    };

    match record {
        IngestRecord::Node {
            kind,
            external_id,
            label,
        } => {
            let kind = NodeKind::new(kind).map_err(map_err)?;
            let external_id = ExternalId::new(external_id).map_err(map_err)?;
            if let Some(v) = validator {
                v.validate_node(&kind, &external_id)
                    .map_err(map_schema_err)?;
            }
            let label = label.unwrap_or_else(|| external_id.as_str().to_string());
            let (_, outcome) = batch
                .upsert_node(&kind, &external_id, &label)
                .map_err(map_err)?;
            match outcome {
                NodeWriteOutcome::Created => report.nodes_created += 1,
                NodeWriteOutcome::Updated => report.nodes_updated += 1,
                NodeWriteOutcome::Unchanged => report.unchanged += 1,
            }
        }
        IngestRecord::Edge {
            src,
            rel,
            dst,
            value,
            weight,
            source,
            unset,
        } => {
            let src_ext = ExternalId::new(src).map_err(map_err)?;
            let rel = Relation::new(rel).map_err(map_err)?;
            let dst_ext = ExternalId::new(dst).map_err(map_err)?;

            let src_node = batch
                .node_by_external_id(&src_ext)
                .map_err(map_err)?
                .ok_or_else(|| StoreError::IngestLine {
                    line: line_no,
                    message: format!("unknown src node `{src_ext}`"),
                })?;
            let dst_node = batch
                .node_by_external_id(&dst_ext)
                .map_err(map_err)?
                .ok_or_else(|| StoreError::IngestLine {
                    line: line_no,
                    message: format!("unknown dst node `{dst_ext}`"),
                })?;

            if let Some(v) = validator {
                v.validate_edge(&src_node.kind, &rel, &dst_node.kind)
                    .map_err(map_schema_err)?;
            }

            if unset {
                match batch
                    .unset_edge(src_node.id, &rel, dst_node.id)
                    .map_err(map_err)?
                {
                    Some(_) => report.edges_closed += 1,
                    None => report.unchanged += 1,
                }
            } else {
                let src_prov = source.as_deref().unwrap_or(default_source);
                let (_, outcome) = batch
                    .set_edge(src_node.id, &rel, dst_node.id, value, weight, src_prov)
                    .map_err(map_err)?;
                match outcome {
                    TraitWriteOutcome::Created => report.edges_created += 1,
                    TraitWriteOutcome::Replaced => report.edges_replaced += 1,
                    TraitWriteOutcome::Unchanged => report.unchanged += 1,
                }
            }
        }
        IngestRecord::Attr {
            node,
            key,
            value,
            source,
            unset,
        } => {
            let node_ext = ExternalId::new(node).map_err(map_err)?;
            let key = AttrKey::new(key).map_err(map_err)?;
            let node_row = batch
                .node_by_external_id(&node_ext)
                .map_err(map_err)?
                .ok_or_else(|| StoreError::IngestLine {
                    line: line_no,
                    message: format!("unknown node `{node_ext}`"),
                })?;

            if let Some(v) = validator {
                let val_for_check = if unset { None } else { value.as_ref() };
                v.validate_attr(&node_row.kind, &key, val_for_check)
                    .map_err(map_schema_err)?;
            }

            if unset {
                match batch.unset_attr(node_row.id, &key).map_err(map_err)? {
                    Some(_) => report.attrs_closed += 1,
                    None => report.unchanged += 1,
                }
            } else {
                let val = value.ok_or_else(|| StoreError::IngestLine {
                    line: line_no,
                    message: "attr record requires `value` unless `unset` is true".to_string(),
                })?;
                let src_prov = source.as_deref().unwrap_or(default_source);
                let (_, outcome) = batch
                    .set_attr(node_row.id, &key, val, src_prov)
                    .map_err(map_err)?;
                match outcome {
                    TraitWriteOutcome::Created => report.attrs_created += 1,
                    TraitWriteOutcome::Replaced => report.attrs_replaced += 1,
                    TraitWriteOutcome::Unchanged => report.unchanged += 1,
                }
            }
        }
    }

    Ok(())
}
