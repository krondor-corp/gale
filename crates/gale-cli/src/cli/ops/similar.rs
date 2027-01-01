//! `gale similar <node> [--kind <KIND>] [-k <N>] [--as-of <TS>] [--rel <REL>...]`

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use clap::Args;
use gale_semantic::{SemanticError, SemanticStore, SimilarMatch, SimilarQuery, SimilarityWeights};
use gale_store::{AttrKey, ExternalId, Node, NodeKind, Relation, StoreError};

use crate::cli::op::Op;
use crate::cli::ops::embed::{build_embedder, EmbedderChoice, EmbedderError};
use crate::cli::ui;
use crate::context::store::{open_semantic_store, OpenSemanticStoreError};

#[derive(Args, Debug, Clone)]
pub struct Similar {
    /// External ID of the query node.
    pub node: String,
    /// Restrict candidate matches to a single node kind (e.g. `vacancy`).
    #[arg(long)]
    pub kind: Option<String>,
    /// Maximum number of matches to return.
    #[arg(short = 'k', long = "top-k", default_value_t = 10)]
    pub top_k: usize,
    /// Evaluate embeddings and graph neighbors as of this UTC timestamp (RFC 3339).
    #[arg(long)]
    pub as_of: Option<DateTime<Utc>>,
    /// Restrict graph-derived Jaccard similarity to these edge relations (repeatable).
    #[arg(long = "rel", value_name = "REL")]
    pub relations: Vec<String>,
    /// Embedding backend whose stored vectors are queried.
    #[arg(long, value_enum, default_value_t = EmbedderChoice::Hash)]
    pub embedder: EmbedderChoice,
}

#[derive(Debug, serde::Serialize)]
pub struct SimilarOutput {
    pub query: Node,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<NodeKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<DateTime<Utc>>,
    pub weights: SimilarityWeights,
    pub query_traits: Vec<AttrKey>,
    pub matches: Vec<SimilarMatch>,
}

#[derive(Debug, thiserror::Error)]
pub enum SimilarError {
    #[error(transparent)]
    Open(#[from] OpenSemanticStoreError),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Semantic(#[from] SemanticError),
}

#[async_trait]
impl Op for Similar {
    type Context = SemanticStore;
    type Output = SimilarOutput;
    type Error = SimilarError;

    async fn build_context(&self) -> Result<SemanticStore, Self::Error> {
        Ok(open_semantic_store()?)
    }

    async fn run(&self, store: SemanticStore) -> Result<Self::Output, Self::Error> {
        let external_id = ExternalId::new(&self.node)?;
        let kind = self.kind.as_deref().map(NodeKind::new).transpose()?;
        let relations: Vec<Relation> = self
            .relations
            .iter()
            .map(Relation::new)
            .collect::<Result<Vec<_>, _>>()?;

        let node = Node::by_external_id_as_of(&external_id, self.as_of, store.db())?
            .ok_or_else(|| StoreError::NodeNotFound(external_id.as_str().to_string()))?;

        let embedder = build_embedder(self.embedder)?;
        let query_traits: Vec<AttrKey> = store
            .vectors_for_node(node.id, embedder.as_ref(), self.as_of)?
            .into_iter()
            .map(|r| r.trait_key)
            .collect();

        let weights = SimilarityWeights::default();
        let mut query = SimilarQuery::new(self.top_k)
            .with_relations(relations)
            .with_weights(weights);
        if let Some(k) = kind.clone() {
            query = query.with_kind(k);
        }
        if let Some(ts) = self.as_of {
            query = query.with_as_of(ts);
        }

        let matches = store.similar(node.id, embedder.as_ref(), &query)?;

        Ok(SimilarOutput {
            query: node,
            model: embedder.model_name().to_string(),
            kind,
            as_of: self.as_of,
            weights,
            query_traits,
            matches,
        })
    }
}

impl fmt::Display for SimilarOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} {} {}",
            ui::ident(self.query.external_id.as_str()),
            ui::dim(format!("({})", self.query.kind)),
            self.query.label,
        )?;
        write!(f, "{}", ui::label("model", &self.model))?;
        if let Some(kind) = &self.kind {
            write!(f, "  {}", ui::label("kind", kind.as_str()))?;
        }
        if let Some(ts) = self.as_of {
            write!(f, "  {}", ui::label("as_of", &ts.to_rfc3339()))?;
        }
        writeln!(f)?;

        if self.matches.is_empty() {
            if self.query_traits.is_empty() {
                return write!(
                    f,
                    "  {}",
                    ui::dim(format!(
                        "(no matches — no embeddings for {}; run `gale embed` first)",
                        self.query.external_id,
                    )),
                );
            }
            return write!(f, "  {}", ui::dim("(no matches)"));
        }

        for (idx, m) in self.matches.iter().enumerate() {
            if idx > 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "  {}. {} {}  {}",
                idx + 1,
                ui::ident(m.node.external_id.as_str()),
                ui::dim(format!("({}: {})", m.node.kind, m.node.label)),
                ui::label("score", &format!("{:.3}", m.score.combined)),
            )?;
            if let Some(sem) = m.score.semantic {
                write!(f, "  {}", ui::label("semantic", &format!("{sem:.3}")))?;
                if let (Some(tr), Some(rev)) = (&m.score.matched_trait, m.score.matched_revision) {
                    write!(f, " {}", ui::dim(format!("({tr}@r{rev})")))?;
                }
            }
            write!(
                f,
                "  {}",
                ui::label("graph", &format!("{:.3}", m.score.graph))
            )?;
            if !m.score.shared_neighbors.is_empty() {
                let shared: Vec<&str> = m
                    .score
                    .shared_neighbors
                    .iter()
                    .map(ExternalId::as_str)
                    .collect();
                write!(f, " {}", ui::dim(format!("[{}]", shared.join(", "))))?;
            }
        }
        Ok(())
    }
}
