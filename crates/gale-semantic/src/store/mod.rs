//! Semantic store wrapping [`gale_store::Database`] in the same SQLite file
//! with `sqlite-vec` loaded and semantic tables migrated.

use std::path::Path;

use chrono::{DateTime, Utc};
use gale_store::{Database, NodeId, NodeKind, Relation};

use crate::embedder::Embedder;
use crate::error::SemanticError;
use crate::similarity::{
    find_similar, graph_similarity_pair, score_pair, GraphSimilarity, SimilarMatch, SimilarQuery,
    SimilarityScore,
};
use crate::vec_ext::register_sqlite_vec;
use crate::vector::normalized_centroid;

pub mod embed;
pub mod lookup;
mod migrate;

pub use embed::{embed_traits, EmbedReport, EmbedScope};
pub use lookup::{EmbeddingId, EmbeddingRecord, SemanticNeighbor};

/// Handle to the shared SQLite knowledge graph + `sqlite-vec` semantic layer.
#[derive(Debug)]
pub struct SemanticStore {
    db: Database,
}

impl SemanticStore {
    /// Register `sqlite-vec`, open (or create) the SQLite database at `path`,
    /// and apply both graph and semantic migrations.
    pub fn open(path: &Path) -> Result<Self, SemanticError> {
        register_sqlite_vec()?;
        let db = Database::open(path)?;
        Self::from_database(db)
    }

    /// Register `sqlite-vec`, open an existing SQLite database at `path`,
    /// and apply any pending semantic migrations.
    pub fn open_existing(path: &Path) -> Result<Self, SemanticError> {
        register_sqlite_vec()?;
        let db = Database::open_existing(path)?;
        Self::from_database(db)
    }

    /// Register `sqlite-vec`, open an in-memory SQLite database, and apply both
    /// graph and semantic migrations.
    pub fn open_in_memory() -> Result<Self, SemanticError> {
        register_sqlite_vec()?;
        let db = Database::open_in_memory()?;
        Self::from_database(db)
    }

    /// Wrap an already-open [`Database`], verifying that `sqlite-vec` is loaded
    /// on its connection and applying any pending semantic migrations.
    pub fn from_database(mut db: Database) -> Result<Self, SemanticError> {
        verify_sqlite_vec_loaded(&db)?;
        migrate::run(db.conn_mut())?;
        Ok(Self { db })
    }

    /* Getters */

    /// Borrow the underlying [`Database`].
    pub fn db(&self) -> &Database {
        &self.db
    }

    /// Mutably borrow the underlying [`Database`].
    pub fn db_mut(&mut self) -> &mut Database {
        &mut self.db
    }

    /// Consume the handle and return the underlying [`Database`].
    pub fn into_database(self) -> Database {
        self.db
    }

    /// Version string reported by the loaded `sqlite-vec` extension.
    pub fn vec_version(&self) -> Result<String, SemanticError> {
        verify_sqlite_vec_loaded(&self.db)
    }

    /// Highest applied semantic schema migration version.
    pub fn semantic_schema_version(&self) -> Result<i64, SemanticError> {
        migrate::current_version(self.db.conn())
    }

    /* Embedding & Lookup Operations */

    /// Embed unembedded free-text node attributes matching `scope`.
    pub fn embed(
        &mut self,
        embedder: &dyn Embedder,
        scope: EmbedScope,
    ) -> Result<EmbedReport, SemanticError> {
        embed::embed_traits(self, embedder, scope)
    }

    /// Retrieve active embeddings for `node_id` and `embedder` as of `as_of`
    /// (or current when `None`).
    pub fn vectors_for_node(
        &self,
        node_id: NodeId,
        embedder: &dyn Embedder,
        as_of: Option<DateTime<Utc>>,
    ) -> Result<Vec<EmbeddingRecord>, SemanticError> {
        EmbeddingRecord::for_node(
            node_id,
            embedder.model_name(),
            embedder.dimensions(),
            as_of,
            &self.db,
        )
    }

    /// Retrieve the full append-only history of embeddings for `node_id` and `embedder`.
    pub fn vector_history_for_node(
        &self,
        node_id: NodeId,
        embedder: &dyn Embedder,
    ) -> Result<Vec<EmbeddingRecord>, SemanticError> {
        EmbeddingRecord::history_for_node(
            node_id,
            embedder.model_name(),
            embedder.dimensions(),
            &self.db,
        )
    }

    /// Semantic nearest neighbors of `node_id` using `sqlite-vec` (`vec0`)
    /// cosine distance, evaluated at `as_of` (or current when `None`).
    ///
    /// When `node_id` has multiple active free-text traits, their L2-normalized
    /// centroid is used as the query vector. Returns an empty list if `node_id`
    /// has no active embeddings for `embedder`.
    pub fn semantic_similar(
        &self,
        node_id: NodeId,
        embedder: &dyn Embedder,
        kind: Option<&NodeKind>,
        as_of: Option<DateTime<Utc>>,
        limit: usize,
    ) -> Result<Vec<SemanticNeighbor>, SemanticError> {
        let records = self.vectors_for_node(node_id, embedder, as_of)?;
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let vectors: Vec<Vec<f32>> = records.into_iter().map(|r| r.vector).collect();
        let query_vec = normalized_centroid(&vectors, embedder.dimensions())?;
        lookup::semantic_knn(
            &lookup::KnnQuery {
                exclude_node: node_id,
                query_vec: &query_vec,
                model: embedder.model_name(),
                dims: embedder.dimensions(),
                kind,
                as_of,
                limit,
            },
            &self.db,
        )
    }

    /// Graph-derived Jaccard similarity between two nodes over their shared
    /// outgoing typed neighbors at `as_of` (or current when `None`).
    pub fn graph_similarity(
        &self,
        left: NodeId,
        right: NodeId,
        relations: &[Relation],
        as_of: Option<DateTime<Utc>>,
    ) -> Result<GraphSimilarity, SemanticError> {
        graph_similarity_pair(left, right, relations, as_of, &self.db)
    }

    /// Combined semantic + graph similarity score between two specific nodes,
    /// intended for preference builders ranking applicant–vacancy pairs.
    pub fn score_pair(
        &self,
        left: NodeId,
        right: NodeId,
        embedder: &dyn Embedder,
        query: &SimilarQuery,
    ) -> Result<SimilarityScore, SemanticError> {
        score_pair(self, left, right, embedder, query)
    }

    /// Find the top-`k` nodes most similar to `node_id`, combining semantic
    /// embeddings and shared typed graph neighbors according to `query`.
    pub fn similar(
        &self,
        node_id: NodeId,
        embedder: &dyn Embedder,
        query: &SimilarQuery,
    ) -> Result<Vec<SimilarMatch>, SemanticError> {
        find_similar(self, node_id, embedder, query)
    }
}

fn verify_sqlite_vec_loaded(db: &Database) -> Result<String, SemanticError> {
    db.conn()
        .query_row("SELECT vec_version()", [], |row| row.get::<_, String>(0))
        .map_err(|_| SemanticError::SqliteVecNotLoaded)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use gale_store::{AttrKey, ExternalId, NodeKind, WriteBatch};
    use serde_json::json;

    use crate::embedder::HashEmbedder;

    use super::*;

    fn ts(hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 4, 1, hour, 0, 0).unwrap()
    }

    #[test]
    fn changed_text_re_embeds_and_as_of_returns_old_vector() {
        let mut store = SemanticStore::open_in_memory().unwrap();
        let embedder = HashEmbedder::default();

        // Revision 1 (09:00): Alice writes a math-focused statement; two vacancies exist.
        let (alice_id, math_vac_id, art_vac_id) = {
            let mut batch = WriteBatch::begin(store.db_mut(), ts(9)).unwrap();
            let (alice, _) = batch
                .upsert_node(
                    &NodeKind::new("applicant").unwrap(),
                    &ExternalId::new("alice").unwrap(),
                    "Alice Rivera",
                )
                .unwrap();
            let (vac_math, _) = batch
                .upsert_node(
                    &NodeKind::new("vacancy").unwrap(),
                    &ExternalId::new("vac-math").unwrap(),
                    "Math Teacher",
                )
                .unwrap();
            let (vac_art, _) = batch
                .upsert_node(
                    &NodeKind::new("vacancy").unwrap(),
                    &ExternalId::new("vac-art").unwrap(),
                    "Art Teacher",
                )
                .unwrap();
            batch
                .set_attr(
                    alice.id,
                    &AttrKey::new("statement").unwrap(),
                    json!("Bilingual algebra and calculus mathematics teacher"),
                    "portal",
                )
                .unwrap();
            batch
                .set_attr(
                    vac_math.id,
                    &AttrKey::new("description").unwrap(),
                    json!("Seeking bilingual mathematics teacher for algebra and calculus"),
                    "doe-hr",
                )
                .unwrap();
            batch
                .set_attr(
                    vac_art.id,
                    &AttrKey::new("description").unwrap(),
                    json!("Elementary watercolor painting and ceramics studio art instructor"),
                    "doe-hr",
                )
                .unwrap();
            batch.commit().unwrap();
            (alice.id, vac_math.id, vac_art.id)
        };

        let first = store.embed(&embedder, EmbedScope::Current).unwrap();
        assert_eq!(first.embedded, 3);
        assert_eq!(first.skipped, 0);

        // Re-running embed with no changes is a no-op.
        let repeat = store.embed(&embedder, EmbedScope::Current).unwrap();
        assert_eq!(repeat.embedded, 0);
        assert_eq!(repeat.skipped, 3);

        let rev1_vec = store
            .vectors_for_node(alice_id, &embedder, None)
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(rev1_vec.revision.as_i64(), 1);

        // Revision 2 (11:00): Alice rewrites her statement to focus on studio art.
        {
            let mut batch = WriteBatch::begin(store.db_mut(), ts(11)).unwrap();
            batch
                .set_attr(
                    alice_id,
                    &AttrKey::new("statement").unwrap(),
                    json!("Elementary watercolor painting and ceramics studio art teacher"),
                    "portal",
                )
                .unwrap();
            batch.commit().unwrap();
        }

        let second = store.embed(&embedder, EmbedScope::Current).unwrap();
        assert_eq!(second.embedded, 1);
        assert_eq!(second.skipped, 2);

        // Current lookup returns the new revision 2 vector and ranks vac-art #1.
        let current_vec = store
            .vectors_for_node(alice_id, &embedder, None)
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(current_vec.revision.as_i64(), 2);
        assert_ne!(current_vec.vector, rev1_vec.vector);

        let current_knn = store
            .semantic_similar(
                alice_id,
                &embedder,
                Some(&NodeKind::new("vacancy").unwrap()),
                None,
                5,
            )
            .unwrap();
        assert_eq!(current_knn.len(), 2);
        assert_eq!(current_knn[0].node.id, art_vac_id);

        // As-of 10:00 lookup returns the exact old revision 1 vector and ranks vac-math #1.
        let as_of_vec = store
            .vectors_for_node(alice_id, &embedder, Some(ts(10)))
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(as_of_vec.revision.as_i64(), 1);
        assert_eq!(as_of_vec.vector, rev1_vec.vector);

        let as_of_knn = store
            .semantic_similar(
                alice_id,
                &embedder,
                Some(&NodeKind::new("vacancy").unwrap()),
                Some(ts(10)),
                5,
            )
            .unwrap();
        assert_eq!(as_of_knn.len(), 2);
        assert_eq!(as_of_knn[0].node.id, math_vac_id);

        // History retains both embeddings.
        let history = store.vector_history_for_node(alice_id, &embedder).unwrap();
        assert_eq!(history.len(), 2);
    }
}
