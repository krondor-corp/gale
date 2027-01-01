//! Semantic, graph-derived, and combined similarity scoring.

mod combined;
mod graph;

use chrono::{DateTime, Utc};
use gale_store::{AttrKey, ExternalId, Node, NodeKind, Relation, Revision};
use serde::{Deserialize, Serialize};

use crate::error::SemanticError;

pub use combined::{find_similar, score_pair};
pub use graph::{graph_similar_candidates, graph_similarity_pair, GraphSimilarity};

/// Relative weights for blending semantic (embedding cosine) and graph-derived
/// (shared typed neighbor Jaccard) similarity scores.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SimilarityWeights {
    pub semantic: f64,
    pub graph: f64,
}

impl SimilarityWeights {
    /// Create validated weights. Both weights must be finite and non-negative,
    /// with a strictly positive sum.
    pub fn new(semantic: f64, graph: f64) -> Result<Self, SemanticError> {
        if !semantic.is_finite()
            || !graph.is_finite()
            || semantic < 0.0
            || graph < 0.0
            || (semantic + graph) <= 0.0
        {
            return Err(SemanticError::InvalidWeights { semantic, graph });
        }
        Ok(Self { semantic, graph })
    }

    /// Equal weight (`0.5` semantic, `0.5` graph).
    pub const fn balanced() -> Self {
        Self {
            semantic: 0.5,
            graph: 0.5,
        }
    }

    /// Pure semantic embedding similarity (`1.0` semantic, `0.0` graph).
    pub const fn semantic_only() -> Self {
        Self {
            semantic: 1.0,
            graph: 0.0,
        }
    }

    /// Pure graph-derived Jaccard similarity (`0.0` semantic, `1.0` graph).
    pub const fn graph_only() -> Self {
        Self {
            semantic: 0.0,
            graph: 1.0,
        }
    }

    /// Compute the weighted blend of an optional semantic score and a graph score.
    pub fn combine(self, semantic: Option<f64>, graph: f64) -> f64 {
        let total = self.semantic + self.graph;
        (self.semantic * semantic.unwrap_or(0.0) + self.graph * graph) / total
    }
}

impl Default for SimilarityWeights {
    fn default() -> Self {
        Self::balanced()
    }
}

/// Breakdown of semantic and graph-derived similarity between two nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimilarityScore {
    /// Weighted combination of `semantic` and `graph`.
    pub combined: f64,
    /// Cosine similarity from free-text embeddings, if both nodes have active embeddings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semantic: Option<f64>,
    /// Trait key on the candidate node that produced the highest semantic similarity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_trait: Option<AttrKey>,
    /// Revision of the candidate embedding that produced `semantic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_revision: Option<Revision>,
    /// Jaccard similarity over shared typed graph neighbors.
    pub graph: f64,
    /// External IDs of shared typed neighbor nodes contributing to `graph`.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub shared_neighbors: Vec<ExternalId>,
}

/// A candidate node paired with its similarity score breakdown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimilarMatch {
    pub node: Node,
    pub score: SimilarityScore,
}

/// Parameters controlling a similarity lookup or pairwise score.
#[derive(Debug, Clone)]
pub struct SimilarQuery {
    pub kind: Option<NodeKind>,
    pub limit: usize,
    pub as_of: Option<DateTime<Utc>>,
    pub relations: Vec<Relation>,
    pub weights: SimilarityWeights,
}

impl SimilarQuery {
    /// Build a similarity query returning up to `limit` matches with balanced
    /// semantic and graph weights across all outgoing relations.
    pub fn new(limit: usize) -> Self {
        Self {
            kind: None,
            limit,
            as_of: None,
            relations: Vec::new(),
            weights: SimilarityWeights::default(),
        }
    }

    pub fn with_kind(mut self, kind: NodeKind) -> Self {
        self.kind = Some(kind);
        self
    }

    pub fn with_as_of(mut self, as_of: DateTime<Utc>) -> Self {
        self.as_of = Some(as_of);
        self
    }

    pub fn with_relations(mut self, relations: Vec<Relation>) -> Self {
        self.relations = relations;
        self
    }

    pub fn with_weights(mut self, weights: SimilarityWeights) -> Self {
        self.weights = weights;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_weights_validate_and_combine() {
        assert!(SimilarityWeights::new(0.0, 0.0).is_err());
        assert!(SimilarityWeights::new(-0.1, 1.0).is_err());
        assert!(SimilarityWeights::new(f64::NAN, 1.0).is_err());

        let w = SimilarityWeights::new(0.7, 0.3).unwrap();
        let blended = w.combine(Some(0.8), 0.5);
        assert!((blended - 0.71).abs() < 1e-12);

        let graph_only = SimilarityWeights::graph_only();
        assert!((graph_only.combine(None, 0.6) - 0.6).abs() < 1e-12);
    }
}
