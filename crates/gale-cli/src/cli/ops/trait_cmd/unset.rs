//! `gale trait unset <node> <rel-or-key> [dst]`

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_store::{
    Attr, AttrKey, Database, Edge, ExternalId, Node, Relation, Revision, StoreError, WriteBatch,
};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_store, OpenStoreError};

#[derive(Args, Debug, Clone)]
pub struct Unset {
    /// External ID of the subject node.
    pub node: String,
    /// Relation name (for an edge) or attribute key (for a scalar attribute).
    #[arg(value_name = "REL_OR_KEY")]
    pub name: String,
    /// External ID of the target node (omit to unset a scalar attribute).
    pub dst: Option<String>,
    /// Effective UTC timestamp (RFC 3339, defaults to now).
    #[arg(long)]
    pub at: Option<DateTime<Utc>>,
}

#[derive(Debug, serde::Serialize)]
pub struct UnsetOutput {
    pub revision: Revision,
    pub changed: bool,
    #[serde(flatten)]
    pub data: UnsetTraitData,
}

#[derive(Debug, serde::Serialize)]
#[serde(tag = "trait_kind", rename_all = "snake_case")]
pub enum UnsetTraitData {
    Edge {
        src: ExternalId,
        rel: Relation,
        dst: ExternalId,
        #[serde(skip_serializing_if = "Option::is_none")]
        closed: Option<Edge>,
    },
    Attr {
        node: ExternalId,
        key: AttrKey,
        #[serde(skip_serializing_if = "Option::is_none")]
        closed: Option<Attr>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum UnsetError {
    #[error(transparent)]
    Open(#[from] OpenStoreError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[async_trait]
impl Op for Unset {
    type Context = Database;
    type Output = UnsetOutput;
    type Error = UnsetError;

    async fn build_context(&self) -> Result<Database, Self::Error> {
        Ok(open_store()?)
    }

    async fn run(&self, mut db: Database) -> Result<Self::Output, Self::Error> {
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
                    .with_source("cli")
                    .with_summary(format!("trait unset {node_ext} {rel} {dst_ext}"));
                let closed = batch.unset_edge(node.id, &rel, dst.id)?;
                let commit = batch.commit()?;

                Ok(UnsetOutput {
                    revision: commit.revision,
                    changed: commit.changed,
                    data: UnsetTraitData::Edge {
                        src: node.external_id,
                        rel,
                        dst: dst.external_id,
                        closed,
                    },
                })
            }
            None => {
                let key = AttrKey::new(&self.name)?;
                let mut batch = WriteBatch::begin(&mut db, at)?
                    .with_source("cli")
                    .with_summary(format!("trait unset {node_ext}.{key}"));
                let closed = batch.unset_attr(node.id, &key)?;
                let commit = batch.commit()?;

                Ok(UnsetOutput {
                    revision: commit.revision,
                    changed: commit.changed,
                    data: UnsetTraitData::Attr {
                        node: node.external_id,
                        key,
                        closed,
                    },
                })
            }
        }
    }
}

impl fmt::Display for UnsetOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = if self.changed {
            ui::ok("closed")
        } else {
            ui::dim("not set")
        };
        match &self.data {
            UnsetTraitData::Edge { src, rel, dst, .. } => write!(
                f,
                "{status} {} {} {} {}",
                ui::ident(src.as_str()),
                ui::rel(rel.as_str()),
                ui::ident(dst.as_str()),
                ui::dim(format!("(revision {})", self.revision)),
            ),
            UnsetTraitData::Attr { node, key, .. } => write!(
                f,
                "{status} {}.{} {}",
                ui::ident(node.as_str()),
                ui::rel(key.as_str()),
                ui::dim(format!("(revision {})", self.revision)),
            ),
        }
    }
}
