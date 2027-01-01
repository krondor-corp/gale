//! `gale trait set <node> <rel-or-key> [dst] [--value <JSON>] [--weight <W>]`

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_store::{
    Attr, AttrKey, Database, Edge, ExternalId, Node, Relation, Revision, StoreError,
    TraitWriteOutcome, WriteBatch,
};
use serde_json::Value;

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_store, OpenStoreError};

#[derive(Args, Debug, Clone)]
pub struct Set {
    /// External ID of the subject node.
    pub node: String,
    /// Relation name (for an edge) or attribute key (for a scalar attribute).
    #[arg(value_name = "REL_OR_KEY")]
    pub name: String,
    /// External ID of the target node (omit to set a scalar attribute with `--value`).
    pub dst: Option<String>,
    /// JSON value (required for scalar attributes; optional payload on edges).
    #[arg(long)]
    pub value: Option<String>,
    /// Numeric weight on an edge trait.
    #[arg(long)]
    pub weight: Option<f64>,
    /// Provenance recorded on this trait.
    #[arg(long, default_value = "cli")]
    pub source: String,
    /// Effective UTC timestamp (RFC 3339, defaults to now).
    #[arg(long)]
    pub at: Option<DateTime<Utc>>,
}

#[derive(Debug, serde::Serialize)]
pub struct SetOutput {
    pub revision: Revision,
    pub changed: bool,
    pub outcome: &'static str,
    #[serde(flatten)]
    pub data: SetTraitData,
}

#[derive(Debug, serde::Serialize)]
#[serde(tag = "trait_kind", rename_all = "snake_case")]
pub enum SetTraitData {
    Edge {
        src: ExternalId,
        dst: ExternalId,
        edge: Edge,
    },
    Attr {
        node: ExternalId,
        attr: Attr,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum SetError {
    #[error(transparent)]
    Open(#[from] OpenStoreError),
    #[error("provide a target node `<dst>` for an edge trait, or `--value <JSON>` for a scalar attribute")]
    MissingTargetOrValue,
    #[error("`--weight` only applies to edge traits (provide a target node `<dst>`)")]
    WeightWithoutDst,
    #[error("invalid JSON for `--value` (wrap plain strings in quotes, e.g. '\"math\"'): {0}")]
    InvalidValueJson(#[source] serde_json::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[async_trait]
impl Op for Set {
    type Context = Database;
    type Output = SetOutput;
    type Error = SetError;

    async fn build_context(&self) -> Result<Database, Self::Error> {
        Ok(open_store()?)
    }

    async fn run(&self, mut db: Database) -> Result<Self::Output, Self::Error> {
        let parsed_value = self
            .value
            .as_deref()
            .map(serde_json::from_str::<Value>)
            .transpose()
            .map_err(SetError::InvalidValueJson)?;

        if self.dst.is_none() && self.weight.is_some() {
            return Err(SetError::WeightWithoutDst);
        }
        if self.dst.is_none() && parsed_value.is_none() {
            return Err(SetError::MissingTargetOrValue);
        }

        let node_ext = ExternalId::new(&self.node)?;
        let node = Node::by_external_id(&node_ext, &db)?
            .ok_or_else(|| StoreError::NodeNotFound(node_ext.as_str().to_string()))?;

        let at = self.at.unwrap_or_else(Utc::now);

        match &self.dst {
            Some(dst_raw) => {
                let rel = Relation::new(&self.name)?;
                let dst_ext = ExternalId::new(dst_raw)?;
                let dst = Node::by_external_id(&dst_ext, &db)?
                    .ok_or_else(|| StoreError::NodeNotFound(dst_ext.as_str().to_string()))?;

                let mut batch = WriteBatch::begin(&mut db, at)?
                    .with_source(&self.source)
                    .with_summary(format!("trait set {node_ext} {rel} {dst_ext}"));
                let (edge, outcome) = batch.set_edge(
                    node.id,
                    &rel,
                    dst.id,
                    parsed_value,
                    self.weight,
                    &self.source,
                )?;
                let commit = batch.commit()?;
                Ok(SetOutput {
                    revision: commit.revision,
                    changed: commit.changed,
                    outcome: outcome_str(outcome),
                    data: SetTraitData::Edge {
                        src: node.external_id,
                        dst: dst.external_id,
                        edge,
                    },
                })
            }
            None => {
                let key = AttrKey::new(&self.name)?;
                let value = parsed_value.expect("checked non-none above");

                let mut batch = WriteBatch::begin(&mut db, at)?
                    .with_source(&self.source)
                    .with_summary(format!("trait set {node_ext}.{key}"));
                let (attr, outcome) = batch.set_attr(node.id, &key, value, &self.source)?;
                let commit = batch.commit()?;
                Ok(SetOutput {
                    revision: commit.revision,
                    changed: commit.changed,
                    outcome: outcome_str(outcome),
                    data: SetTraitData::Attr {
                        node: node.external_id,
                        attr,
                    },
                })
            }
        }
    }
}

fn outcome_str(outcome: TraitWriteOutcome) -> &'static str {
    match outcome {
        TraitWriteOutcome::Created => "created",
        TraitWriteOutcome::Replaced => "replaced",
        TraitWriteOutcome::Unchanged => "unchanged",
    }
}

impl fmt::Display for SetOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = if self.changed {
            ui::ok(self.outcome)
        } else {
            ui::dim(self.outcome)
        };
        match &self.data {
            SetTraitData::Edge { src, dst, edge } => {
                write!(
                    f,
                    "{status} {} {} {}",
                    ui::ident(src.as_str()),
                    ui::rel(edge.rel.as_str()),
                    ui::ident(dst.as_str()),
                )?;
                if let Some(w) = edge.weight {
                    write!(f, " {}", ui::dim(format!("weight={w}")))?;
                }
                if let Some(v) = &edge.value {
                    write!(f, " {}", ui::dim(format!("value={v}")))?;
                }
                write!(f, " {}", ui::dim(format!("(revision {})", self.revision)))
            }
            SetTraitData::Attr { node, attr } => {
                write!(
                    f,
                    "{status} {}.{} = {} {}",
                    ui::ident(node.as_str()),
                    ui::rel(attr.key.as_str()),
                    attr.value,
                    ui::dim(format!("(revision {})", self.revision)),
                )
            }
        }
    }
}
