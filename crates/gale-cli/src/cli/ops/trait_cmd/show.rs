//! `gale trait show <node> [--rel <REL>] [--as-of <TS>] [--history]`

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_store::{
    Attr, Database, Direction, Edge, ExternalId, Neighbor, Node, Relation, Revision,
    RevisionRecord, StoreError,
};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_store, OpenStoreError};

#[derive(Args, Debug, Clone)]
pub struct Show {
    /// External ID of the node to inspect.
    pub node: String,
    /// Filter trait edges to a single relation.
    #[arg(long)]
    pub rel: Option<String>,
    /// Show traits active as of this UTC timestamp (RFC 3339).
    #[arg(long, conflicts_with = "history")]
    pub as_of: Option<DateTime<Utc>>,
    /// Show full append-only trait history including closed rows.
    #[arg(long)]
    pub history: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct ShowOutput {
    pub node: Node,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<DateTime<Utc>>,
    pub history: bool,
    pub revision: Revision,
    pub attrs: Vec<Attr>,
    pub edges: Vec<Neighbor>,
}

#[derive(Debug, thiserror::Error)]
pub enum ShowError {
    #[error(transparent)]
    Open(#[from] OpenStoreError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[async_trait]
impl Op for Show {
    type Context = Database;
    type Output = ShowOutput;
    type Error = ShowError;

    async fn build_context(&self) -> Result<Database, Self::Error> {
        Ok(open_store()?)
    }

    async fn run(&self, db: Database) -> Result<Self::Output, Self::Error> {
        let external_id = ExternalId::new(&self.node)?;
        let rel = self.rel.as_deref().map(Relation::new).transpose()?;

        let node = Node::by_external_id_as_of(&external_id, self.as_of, &db)?
            .ok_or_else(|| StoreError::NodeNotFound(external_id.as_str().to_string()))?;

        let revision = match self.as_of {
            Some(ts) => RevisionRecord::as_of(ts, &db)?,
            None => RevisionRecord::latest(&db)?,
        };

        let (attrs, edges) = if self.history {
            (
                Attr::history_for_node(node.id, &db)?,
                Edge::history_neighbors(node.id, rel.as_ref(), &db)?,
            )
        } else {
            (
                Attr::for_node(node.id, self.as_of, &db)?,
                Edge::neighbors(node.id, rel.as_ref(), Direction::Outgoing, self.as_of, &db)?,
            )
        };

        Ok(ShowOutput {
            node,
            as_of: self.as_of,
            history: self.history,
            revision,
            attrs,
            edges,
        })
    }
}

impl fmt::Display for ShowOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} {} {}",
            ui::ident(self.node.external_id.as_str()),
            ui::dim(format!("({})", self.node.kind)),
            self.node.label,
        )?;
        write!(f, "{}", ui::label("revision", &self.revision.to_string()))?;
        if let Some(ts) = self.as_of {
            write!(f, "  {}", ui::label("as_of", &ts.to_rfc3339()))?;
        }
        if self.history {
            write!(f, "  {}", ui::dim("(full history)"))?;
        }
        writeln!(f)?;

        writeln!(f, "{}", ui::dim("attributes:"))?;
        if self.attrs.is_empty() {
            writeln!(f, "  {}", ui::dim("(none)"))?;
        } else {
            for attr in &self.attrs {
                write!(f, "  {} = {}", ui::rel(attr.key.as_str()), attr.value)?;
                write!(f, "  {}", ui::dim(format!("[{}]", attr.source)))?;
                if let Some(closed) = attr.valid_to {
                    write!(
                        f,
                        " {}",
                        ui::dim(format!(
                            "({}..{})",
                            attr.valid_from.to_rfc3339(),
                            closed.to_rfc3339()
                        ))
                    )?;
                }
                writeln!(f)?;
            }
        }

        writeln!(f, "{}", ui::dim("traits:"))?;
        if self.edges.is_empty() {
            write!(f, "  {}", ui::dim("(none)"))?;
        } else {
            for (idx, neighbor) in self.edges.iter().enumerate() {
                if idx > 0 {
                    writeln!(f)?;
                }
                write!(
                    f,
                    "  {} -> {} {}",
                    ui::rel(neighbor.edge.rel.as_str()),
                    ui::ident(neighbor.node.external_id.as_str()),
                    ui::dim(format!("({})", neighbor.node.label)),
                )?;
                if let Some(w) = neighbor.edge.weight {
                    write!(f, " {}", ui::dim(format!("weight={w}")))?;
                }
                if let Some(v) = &neighbor.edge.value {
                    write!(f, " {}", ui::dim(format!("value={v}")))?;
                }
                write!(f, " {}", ui::dim(format!("[{}]", neighbor.edge.source)))?;
                if let Some(closed) = neighbor.edge.valid_to {
                    write!(
                        f,
                        " {}",
                        ui::dim(format!(
                            "({}..{})",
                            neighbor.edge.valid_from.to_rfc3339(),
                            closed.to_rfc3339()
                        ))
                    )?;
                }
            }
        }
        Ok(())
    }
}
