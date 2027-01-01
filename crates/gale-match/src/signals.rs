//! Similarity signals between an applicant and a vacancy: graph-derived
//! Jaccard overlap and free-text embedding cosine similarity.
//!
//! Both sides compare the applicant with the vacancy together with its
//! school, since a school's traits (its borough, grade band, need statement)
//! are part of what a vacancy offers.
//!
//! - **Graph:** `J(N(a), N(v) ∪ N(s))` over outgoing typed neighbours, the
//!   pair's own nodes excluded (as in `gale_semantic::graph_similarity_pair`).
//! - **Semantic:** cosine of the centroid of the applicant's active
//!   embeddings with the best-matching active embedding of the vacancy or its
//!   school (as in `gale_semantic::score_pair`); `None` when either side has
//!   none, for instance before `gale embed` has run.

use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, Utc};
use gale_doe::{Market, MarketApplicant, MarketSchool, MarketVacancy};
use gale_semantic::{cosine_similarity, Embedder, SemanticStore};
use gale_store::{NodeId, SnapshotIndex};

use crate::error::MatchError;

/// Per-node neighbour sets and embeddings for one market.
#[derive(Debug, Default)]
pub struct Signals {
    neighbors: HashMap<NodeId, BTreeSet<NodeId>>,
    centroids: HashMap<NodeId, Vec<f32>>,
    vectors: HashMap<NodeId, Vec<Vec<f32>>>,
}

impl Signals {
    /// Neighbour sets from `index`, and the embeddings `embedder` stored for
    /// every applicant, vacancy and school, as of `at`.
    pub fn load(
        market: &Market,
        index: &SnapshotIndex<'_>,
        store: &SemanticStore,
        embedder: &dyn Embedder,
        at: DateTime<Utc>,
    ) -> Result<Self, MatchError> {
        let nodes = market
            .applicants
            .iter()
            .map(|a| a.node.id)
            .chain(market.vacancies.iter().map(|v| v.node.id))
            .chain(market.schools.iter().map(|s| s.node.id));
        let mut vectors = HashMap::new();
        for node in nodes {
            let records = store.vectors_for_node(node, embedder, Some(at))?;
            if !records.is_empty() {
                vectors.insert(node, records.into_iter().map(|r| r.vector).collect());
            }
        }
        Ok(Self::new(market, index, vectors))
    }

    /// Signals from explicit embeddings (node → its active vectors).
    pub fn new(
        market: &Market,
        index: &SnapshotIndex<'_>,
        vectors: HashMap<NodeId, Vec<Vec<f32>>>,
    ) -> Self {
        let nodes = market
            .applicants
            .iter()
            .map(|a| a.node.id)
            .chain(market.vacancies.iter().map(|v| v.node.id))
            .chain(market.schools.iter().map(|s| s.node.id));
        let neighbors = nodes
            .map(|n| (n, index.all_outgoing(n).iter().map(|e| e.dst).collect()))
            .collect();
        let centroids = market
            .applicants
            .iter()
            .filter_map(|a| {
                vectors
                    .get(&a.node.id)
                    .and_then(|v| centroid(v))
                    .map(|c| (a.node.id, c))
            })
            .collect();
        Self {
            neighbors,
            centroids,
            vectors,
        }
    }

    /* Getters */

    /// Jaccard overlap of `a`'s neighbours with `v`'s and `s`'s, in `[0, 1]`.
    pub fn graph(&self, a: &MarketApplicant, v: &MarketVacancy, s: &MarketSchool) -> f64 {
        let empty = BTreeSet::new();
        let pair = [a.node.id, v.node.id, s.node.id];
        let left: BTreeSet<NodeId> = self
            .neighbors
            .get(&a.node.id)
            .unwrap_or(&empty)
            .iter()
            .copied()
            .filter(|n| !pair.contains(n))
            .collect();
        let right: BTreeSet<NodeId> = [v.node.id, s.node.id]
            .iter()
            .flat_map(|n| self.neighbors.get(n).unwrap_or(&empty).iter().copied())
            .filter(|n| !pair.contains(n))
            .collect();
        let union = left.union(&right).count();
        if union == 0 {
            return 0.0;
        }
        left.intersection(&right).count() as f64 / union as f64
    }

    /// Best cosine similarity of `a`'s embedding centroid with an embedding
    /// of `v` or `s`, or `None` when either side has no embeddings.
    pub fn semantic(
        &self,
        a: &MarketApplicant,
        v: &MarketVacancy,
        s: &MarketSchool,
    ) -> Option<f64> {
        let query = self.centroids.get(&a.node.id)?;
        [v.node.id, s.node.id]
            .iter()
            .filter_map(|n| self.vectors.get(n))
            .flatten()
            .filter_map(|vec| cosine_similarity(query, vec).ok())
            .fold(None, |best: Option<f64>, sim| {
                Some(best.map_or(sim, |b| b.max(sim)))
            })
    }
}

/// The mean of `vectors` (cosine similarity is scale-free, so no need to
/// normalize), or `None` for an empty or ragged set.
fn centroid(vectors: &[Vec<f32>]) -> Option<Vec<f32>> {
    let dims = vectors.first()?.len();
    if vectors.iter().any(|v| v.len() != dims) {
        return None;
    }
    let mut sum = vec![0.0f32; dims];
    for v in vectors {
        for (s, x) in sum.iter_mut().zip(v) {
            *s += x;
        }
    }
    let n = vectors.len() as f32;
    Some(sum.into_iter().map(|s| s / n).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_centroid_of_two_vectors_is_their_mean() {
        assert_eq!(
            centroid(&[vec![1.0, 0.0], vec![0.0, 1.0]]),
            Some(vec![0.5, 0.5])
        );
        assert_eq!(centroid(&[]), None);
        assert_eq!(centroid(&[vec![1.0], vec![1.0, 2.0]]), None);
    }
}
