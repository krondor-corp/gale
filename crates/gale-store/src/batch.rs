//! Transactional write batches with lazy, monotonically increasing revisions.
//!
//! Every write to the trait graph runs through a [`WriteBatch`]. A batch opens
//! a SQLite transaction, stamps every mutation with the batch's timestamp and
//! single [`Revision`], and only allocates a new revision if at least one row
//! actually changes.

use chrono::{DateTime, Utc};
use rusqlite::{Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{AttrKey, ExternalId, NodeId, NodeKind, Relation, Revision};
use crate::models::attr::Attr;
use crate::models::edge::{Edge, TraitWriteOutcome};
use crate::models::history::{HistEvent, HistWriteOutcome, NewHistEvent};
use crate::models::node::{Node, NodeWriteOutcome};
use crate::models::revision::{latest_in_conn, RevisionRecord};

/// Result returned when committing a [`WriteBatch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchCommit {
    pub revision: Revision,
    pub changed: bool,
    pub timestamp: DateTime<Utc>,
}

/// An atomic batch of graph mutations sharing one timestamp and one revision.
pub struct WriteBatch<'a> {
    tx: Transaction<'a>,
    at: DateTime<Utc>,
    source: Option<String>,
    summary: Option<String>,
    revision: Option<Revision>,
}

impl<'a> WriteBatch<'a> {
    /// Start a write batch stamped with an explicit UTC timestamp.
    pub fn begin(db: &'a mut Database, at: DateTime<Utc>) -> Result<Self, StoreError> {
        // Take the write lock now, so a concurrent writer waits (busy_timeout)
        // instead of failing when this transaction's first write upgrades it.
        let tx = db
            .conn_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Ok(Self {
            tx,
            at,
            source: None,
            summary: None,
            revision: None,
        })
    }

    /// Start a write batch stamped with `Utc::now()`.
    pub fn begin_now(db: &'a mut Database) -> Result<Self, StoreError> {
        Self::begin(db, Utc::now())
    }

    /// Attach a provenance label to the batch's revision record.
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// Attach a short summary to the batch's revision record.
    pub fn with_summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /* Getters */

    /// Look up a node by external ID inside the open transaction (seeing uncommitted writes).
    pub fn node_by_external_id(
        &self,
        external_id: &ExternalId,
    ) -> Result<Option<Node>, StoreError> {
        Node::by_external_id_in_tx(external_id, &self.tx)
    }

    /// Look up a hiring-history event by external ID inside the open transaction.
    pub fn hist_event_by_external_id(
        &self,
        external_id: &ExternalId,
    ) -> Result<Option<HistEvent>, StoreError> {
        HistEvent::by_external_id_in_tx(external_id, &self.tx)
    }

    /* Setters */

    /// Record an immutable hiring-history event, keyed by its external id.
    ///
    /// If the same fact is already stored under that id, does nothing and
    /// returns [`HistWriteOutcome::Unchanged`]; a different fact under the same
    /// id fails with [`StoreError::HistEventConflict`].
    pub(crate) fn record_hist_event(
        &mut self,
        event: NewHistEvent,
    ) -> Result<(HistEvent, HistWriteOutcome), StoreError> {
        if let Some(existing) = HistEvent::by_external_id_in_tx(&event.external_id, &self.tx)? {
            if existing.same_fact(&event) {
                return Ok((existing, HistWriteOutcome::Unchanged));
            }
            return Err(StoreError::HistEventConflict(
                event.external_id.as_str().to_string(),
            ));
        }
        let rev = self.ensure_revision()?;
        let inserted = HistEvent::insert_in_tx(&self.tx, event, rev)?;
        Ok((inserted, HistWriteOutcome::Created))
    }

    /// Create a node or verify/update an existing one keyed by `external_id`.
    ///
    /// Fails with [`StoreError::NodeKindMismatch`] if a node with `external_id`
    /// already exists under a different `kind`.
    pub fn upsert_node(
        &mut self,
        kind: &NodeKind,
        external_id: &ExternalId,
        label: &str,
    ) -> Result<(Node, NodeWriteOutcome), StoreError> {
        if let Some(mut existing) = Node::by_external_id_in_tx(external_id, &self.tx)? {
            if existing.kind != *kind {
                return Err(StoreError::NodeKindMismatch {
                    external_id: external_id.as_str().to_string(),
                    existing: existing.kind.as_str().to_string(),
                    incoming: kind.as_str().to_string(),
                });
            }
            if existing.label == label {
                return Ok((existing, NodeWriteOutcome::Unchanged));
            }
            self.ensure_revision()?;
            Node::update_label_in_tx(&self.tx, existing.id, label)?;
            existing.label = label.to_string();
            return Ok((existing, NodeWriteOutcome::Updated));
        }

        let rev = self.ensure_revision()?;
        let node = Node::insert_in_tx(&self.tx, kind, external_id, label, self.at, rev)?;
        Ok((node, NodeWriteOutcome::Created))
    }

    /// Set a trait edge `(src, rel, dst)`.
    ///
    /// Append-only: if an open edge exists with different `value`, `weight`, or
    /// `source`, closes the open row (`valid_to = at`) and opens a new row
    /// (`valid_from = at`). If an identical open edge already exists, does
    /// nothing and returns [`TraitWriteOutcome::Unchanged`].
    pub fn set_edge(
        &mut self,
        src: NodeId,
        rel: &Relation,
        dst: NodeId,
        value: Option<Value>,
        weight: Option<f64>,
        source: &str,
    ) -> Result<(Edge, TraitWriteOutcome), StoreError> {
        let weight = normalize_weight(weight)?;

        if let Some(existing) = Edge::find_open_in_tx(&self.tx, src, rel, dst)? {
            if existing.value == value && existing.weight == weight && existing.source == source {
                return Ok((existing, TraitWriteOutcome::Unchanged));
            }
            let rev = self.ensure_revision()?;
            Edge::close_in_tx(&self.tx, existing.id, self.at, rev)?;
            let inserted =
                Edge::insert_in_tx(&self.tx, src, rel, dst, value, weight, source, self.at, rev)?;
            return Ok((inserted, TraitWriteOutcome::Replaced));
        }

        let rev = self.ensure_revision()?;
        let inserted =
            Edge::insert_in_tx(&self.tx, src, rel, dst, value, weight, source, self.at, rev)?;
        Ok((inserted, TraitWriteOutcome::Created))
    }

    /// Close the currently open edge for `(src, rel, dst)`, if any. Nothing is deleted.
    pub fn unset_edge(
        &mut self,
        src: NodeId,
        rel: &Relation,
        dst: NodeId,
    ) -> Result<Option<Edge>, StoreError> {
        let Some(mut existing) = Edge::find_open_in_tx(&self.tx, src, rel, dst)? else {
            return Ok(None);
        };
        let rev = self.ensure_revision()?;
        Edge::close_in_tx(&self.tx, existing.id, self.at, rev)?;
        existing.valid_to = Some(self.at);
        existing.closed_revision = Some(rev);
        Ok(Some(existing))
    }

    /// Set a scalar attribute `(node_id, key)`.
    ///
    /// Append-only: closes any open row with a different `value` or `source` and
    /// inserts a new row. Identical open rows are left untouched.
    pub fn set_attr(
        &mut self,
        node_id: NodeId,
        key: &AttrKey,
        value: Value,
        source: &str,
    ) -> Result<(Attr, TraitWriteOutcome), StoreError> {
        if let Some(existing) = Attr::find_open_in_tx(&self.tx, node_id, key)? {
            if existing.value == value && existing.source == source {
                return Ok((existing, TraitWriteOutcome::Unchanged));
            }
            let rev = self.ensure_revision()?;
            Attr::close_in_tx(&self.tx, existing.id, self.at, rev)?;
            let inserted = Attr::insert_in_tx(&self.tx, node_id, key, value, source, self.at, rev)?;
            return Ok((inserted, TraitWriteOutcome::Replaced));
        }

        let rev = self.ensure_revision()?;
        let inserted = Attr::insert_in_tx(&self.tx, node_id, key, value, source, self.at, rev)?;
        Ok((inserted, TraitWriteOutcome::Created))
    }

    /// Close the currently open attribute for `(node_id, key)`, if any. Nothing is deleted.
    pub fn unset_attr(
        &mut self,
        node_id: NodeId,
        key: &AttrKey,
    ) -> Result<Option<Attr>, StoreError> {
        let Some(mut existing) = Attr::find_open_in_tx(&self.tx, node_id, key)? else {
            return Ok(None);
        };
        let rev = self.ensure_revision()?;
        Attr::close_in_tx(&self.tx, existing.id, self.at, rev)?;
        existing.valid_to = Some(self.at);
        existing.closed_revision = Some(rev);
        Ok(Some(existing))
    }

    /// Commit the batch. If nothing changed, no new revision row is created and
    /// `changed` is `false`.
    pub fn commit(self) -> Result<BatchCommit, StoreError> {
        let (revision, changed) = match self.revision {
            Some(rev) => (rev, true),
            None => (latest_in_conn(&self.tx)?, false),
        };
        let timestamp = self.at;
        self.tx.commit()?;
        Ok(BatchCommit {
            revision,
            changed,
            timestamp,
        })
    }

    fn ensure_revision(&mut self) -> Result<Revision, StoreError> {
        if let Some(rev) = self.revision {
            return Ok(rev);
        }
        let rev = RevisionRecord::insert_in_tx(
            &self.tx,
            self.at,
            self.source.as_deref(),
            self.summary.as_deref(),
        )?;
        self.revision = Some(rev);
        Ok(rev)
    }
}

fn normalize_weight(weight: Option<f64>) -> Result<Option<f64>, StoreError> {
    match weight {
        None => Ok(None),
        Some(w) if !w.is_finite() => Err(StoreError::InvalidWeight(w)),
        Some(0.0) => Ok(Some(0.0)),
        Some(w) => Ok(Some(w)),
    }
}
