//! Combined semantic (embedding) + graph-derived (Jaccard) similarity lookup
//! and pairwise scoring for preference building.

use std::collections::HashMap;

use gale_store::{AttrKey, Node, NodeId, Revision};

use crate::embedder::Embedder;
use crate::error::SemanticError;
use crate::similarity::graph::{graph_similar_candidates, graph_similarity_pair, GraphSimilarity};
use crate::similarity::{SimilarMatch, SimilarQuery, SimilarityScore, SimilarityWeights};
use crate::store::lookup::{best_semantic_similarity_for_node, semantic_knn, KnnQuery};
use crate::store::SemanticStore;
use crate::vector::normalized_centroid;

/// Score one `(left, right)` node pair using both semantic embeddings and
/// graph-derived Jaccard overlap over shared typed neighbors.
pub fn score_pair(
    store: &SemanticStore,
    left: NodeId,
    right: NodeId,
    embedder: &dyn Embedder,
    query: &SimilarQuery,
) -> Result<SimilarityScore, SemanticError> {
    let semantic_match = if query.weights.semantic > 0.0 {
        let left_vecs = store.vectors_for_node(left, embedder, query.as_of)?;
        if left_vecs.is_empty() {
            None
        } else {
            let vectors: Vec<Vec<f32>> = left_vecs.into_iter().map(|r| r.vector).collect();
            let centroid = normalized_centroid(&vectors, embedder.dimensions())?;
            best_semantic_similarity_for_node(
                &centroid,
                right,
                embedder.model_name(),
                embedder.dimensions(),
                query.as_of,
                store.db(),
            )?
        }
    } else {
        None
    };

    let graph = if query.weights.graph > 0.0 {
        graph_similarity_pair(left, right, &query.relations, query.as_of, store.db())?
    } else {
        GraphSimilarity {
            score: 0.0,
            shared_neighbors: Vec::new(),
            union_size: 0,
        }
    };

    let (semantic, matched_trait, matched_revision) = match semantic_match {
        Some((sim, key, rev)) => (Some(sim), Some(key), Some(rev)),
        None => (None, None, None),
    };

    Ok(build_score(
        query.weights,
        semantic,
        matched_trait,
        matched_revision,
        graph,
    ))
}

/// Find the top-`k` nodes most similar to `query_node`, combining `sqlite-vec`
/// cosine similarity and graph-derived Jaccard similarity according to
/// `query.weights`.
pub fn find_similar(
    store: &SemanticStore,
    query_node: NodeId,
    embedder: &dyn Embedder,
    query: &SimilarQuery,
) -> Result<Vec<SimilarMatch>, SemanticError> {
    if query.limit == 0 {
        return Ok(Vec::new());
    }

    // 1. Semantic candidates via sqlite-vec `vec0` KNN.
    let mut query_centroid: Option<Vec<f32>> = None;
    let mut semantic_by_node: HashMap<NodeId, (Node, f64, AttrKey, Revision)> = HashMap::new();

    if query.weights.semantic > 0.0 {
        let records = store.vectors_for_node(query_node, embedder, query.as_of)?;
        if !records.is_empty() {
            let vectors: Vec<Vec<f32>> = records.into_iter().map(|r| r.vector).collect();
            let centroid = normalized_centroid(&vectors, embedder.dimensions())?;
            // Over-fetch when blending with graph similarity so candidates boosted
            // by shared neighbors are not prematurely cut off.
            let knn_limit = if query.weights.graph > 0.0 {
                query.limit.saturating_mul(4).max(32)
            } else {
                query.limit
            };
            let knn = semantic_knn(
                &KnnQuery {
                    exclude_node: query_node,
                    query_vec: &centroid,
                    model: embedder.model_name(),
                    dims: embedder.dimensions(),
                    kind: query.kind.as_ref(),
                    as_of: query.as_of,
                    limit: knn_limit,
                },
                store.db(),
            )?;
            for hit in knn {
                semantic_by_node.insert(
                    hit.node.id,
                    (hit.node, hit.similarity, hit.matched_trait, hit.revision),
                );
            }
            query_centroid = Some(centroid);
        }
    }

    // 2. Graph-derived candidates via shared typed neighbors (Jaccard).
    let mut graph_by_node: HashMap<NodeId, (Node, GraphSimilarity)> = HashMap::new();
    if query.weights.graph > 0.0 {
        let graph_hits = graph_similar_candidates(
            query_node,
            query.kind.as_ref(),
            &query.relations,
            query.as_of,
            store.db(),
        )?;
        for (node, sim) in graph_hits {
            graph_by_node.insert(node.id, (node, sim));
        }
    }

    // 3. Merge both candidate sets and fill in exact semantic scores for
    //    graph-discovered candidates that were outside the initial KNN window.
    let mut candidate_nodes: HashMap<NodeId, Node> = HashMap::new();
    for (id, (node, _, _, _)) in &semantic_by_node {
        candidate_nodes.insert(*id, node.clone());
    }
    for (id, (node, _)) in &graph_by_node {
        candidate_nodes.entry(*id).or_insert_with(|| node.clone());
    }

    let mut matches = Vec::with_capacity(candidate_nodes.len());
    for (node_id, node) in candidate_nodes {
        let (semantic, matched_trait, matched_revision) =
            if let Some((_, sim, key, rev)) = semantic_by_node.remove(&node_id) {
                (Some(sim), Some(key), Some(rev))
            } else if let Some(centroid) = query_centroid.as_deref() {
                match best_semantic_similarity_for_node(
                    centroid,
                    node_id,
                    embedder.model_name(),
                    embedder.dimensions(),
                    query.as_of,
                    store.db(),
                )? {
                    Some((sim, key, rev)) => (Some(sim), Some(key), Some(rev)),
                    None => (None, None, None),
                }
            } else {
                (None, None, None)
            };

        let graph = graph_by_node
            .remove(&node_id)
            .map(|(_, sim)| sim)
            .unwrap_or(GraphSimilarity {
                score: 0.0,
                shared_neighbors: Vec::new(),
                union_size: 0,
            });

        let score = build_score(
            query.weights,
            semantic,
            matched_trait,
            matched_revision,
            graph,
        );
        matches.push(SimilarMatch { node, score });
    }

    matches.sort_by(|a, b| {
        b.score
            .combined
            .total_cmp(&a.score.combined)
            .then_with(|| {
                b.score
                    .semantic
                    .unwrap_or(f64::NEG_INFINITY)
                    .total_cmp(&a.score.semantic.unwrap_or(f64::NEG_INFINITY))
            })
            .then_with(|| b.score.graph.total_cmp(&a.score.graph))
            .then_with(|| a.node.external_id.cmp(&b.node.external_id))
    });
    matches.truncate(query.limit);
    Ok(matches)
}

fn build_score(
    weights: SimilarityWeights,
    semantic: Option<f64>,
    matched_trait: Option<AttrKey>,
    matched_revision: Option<Revision>,
    graph: GraphSimilarity,
) -> SimilarityScore {
    let combined = weights.combine(semantic, graph.score);
    SimilarityScore {
        combined,
        semantic,
        matched_trait,
        matched_revision,
        graph: graph.score,
        shared_neighbors: graph.shared_neighbors,
    }
}
