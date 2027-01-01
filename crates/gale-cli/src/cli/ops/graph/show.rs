//! `gale graph show <node> [--as-of <TS>] [--rel <REL>]`

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_store::{Database, ExternalId, Neighbor, NodeView, Relation, StoreError};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_store, OpenStoreError};

#[derive(Args, Debug, Clone)]
pub struct Show {
    /// External ID of the node to inspect.
    pub node: String,
    /// Show the graph state as of this UTC timestamp (RFC 3339).
    #[arg(long)]
    pub as_of: Option<DateTime<Utc>>,
    /// Filter incoming and outgoing neighbors to a single relation.
    #[arg(long)]
    pub rel: Option<String>,
}

#[derive(Debug, serde::Serialize)]
#[serde(transparent)]
pub struct ShowOutput(pub NodeView);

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
        let view = NodeView::for_external_id(&external_id, rel.as_ref(), self.as_of, &db)?
            .ok_or_else(|| StoreError::NodeNotFound(external_id.as_str().to_string()))?;
        Ok(ShowOutput(view))
    }
}

impl fmt::Display for ShowOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = &self.0;
        writeln!(
            f,
            "{} {} {}",
            ui::ident(v.node.external_id.as_str()),
            ui::dim(format!("({})", v.node.kind)),
            v.node.label,
        )?;
        write!(f, "{}", ui::label("revision", &v.revision.to_string()))?;
        if let Some(ts) = v.as_of {
            write!(f, "  {}", ui::label("as_of", &ts.to_rfc3339()))?;
        }
        writeln!(f)?;

        writeln!(f, "{}", ui::dim("attributes:"))?;
        if v.attrs.is_empty() {
            writeln!(f, "  {}", ui::dim("(none)"))?;
        } else {
            for attr in &v.attrs {
                writeln!(
                    f,
                    "  {} = {}  {}",
                    ui::rel(attr.key.as_str()),
                    attr.value,
                    ui::dim(format!("[{}]", attr.source)),
                )?;
            }
        }

        writeln!(f, "{}", ui::dim("outgoing:"))?;
        write_neighbors(f, &v.outgoing, true)?;
        writeln!(f)?;

        writeln!(f, "{}", ui::dim("incoming:"))?;
        write_neighbors(f, &v.incoming, false)
    }
}

fn write_neighbors(
    f: &mut fmt::Formatter<'_>,
    neighbors: &[Neighbor],
    outgoing: bool,
) -> fmt::Result {
    if neighbors.is_empty() {
        return write!(f, "  {}", ui::dim("(none)"));
    }
    for (idx, n) in neighbors.iter().enumerate() {
        if idx > 0 {
            writeln!(f)?;
        }
        if outgoing {
            write!(
                f,
                "  --{}--> {} {}",
                ui::rel(n.edge.rel.as_str()),
                ui::ident(n.node.external_id.as_str()),
                ui::dim(format!("({}: {})", n.node.kind, n.node.label)),
            )?;
        } else {
            write!(
                f,
                "  <--{}-- {} {}",
                ui::rel(n.edge.rel.as_str()),
                ui::ident(n.node.external_id.as_str()),
                ui::dim(format!("({}: {})", n.node.kind, n.node.label)),
            )?;
        }
        if let Some(w) = n.edge.weight {
            write!(f, " {}", ui::dim(format!("weight={w}")))?;
        }
        if let Some(val) = &n.edge.value {
            write!(f, " {}", ui::dim(format!("value={val}")))?;
        }
        write!(f, " {}", ui::dim(format!("[{}]", n.edge.source)))?;
    }
    Ok(())
}
