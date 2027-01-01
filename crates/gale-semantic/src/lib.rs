//! `gale-semantic` — semantic embeddings and similarity layer over `gale-store`.
//!
//! Stores dense `f32` vectors for free-text node attributes in the same SQLite
//! file as the typed trait graph using `sqlite-vec` (`vec0` virtual tables),
//! keyed by `(node_id, trait_key, revision, model)` so historical embeddings are
//! preserved for as-of queries. Also provides graph-derived Jaccard similarity
//! over shared typed neighbors and combined semantic + graph scoring.

pub mod embedder;
mod error;
pub mod similarity;
pub mod store;
mod vec_ext;
pub mod vector;

pub use embedder::{Embedder, HashEmbedder, DEFAULT_HASH_DIMENSIONS};
#[cfg(feature = "fastembed")]
pub use embedder::{FastEmbedModel, FastEmbedder};
pub use error::SemanticError;
pub use similarity::{
    find_similar, graph_similar_candidates, graph_similarity_pair, score_pair, GraphSimilarity,
    SimilarMatch, SimilarQuery, SimilarityScore, SimilarityWeights,
};
pub use store::{
    embed_traits, EmbedReport, EmbedScope, EmbeddingId, EmbeddingRecord, SemanticNeighbor,
    SemanticStore,
};
pub use vec_ext::register_sqlite_vec;
pub use vector::cosine_similarity;
