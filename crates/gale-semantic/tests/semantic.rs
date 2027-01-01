//! Story-based integration tests for `gale-semantic`.
//!
//! Actors: Alice Rivera and Bob Chen (applicants), P.S. 11 and P.S. 42
//! (employers), Math / Bilingual / Art vacancies, and NYSED credentials.

use std::io::Cursor;

use chrono::{DateTime, TimeZone, Utc};
use gale_semantic::{
    EmbedScope, Embedder, HashEmbedder, SemanticStore, SimilarQuery, SimilarityWeights,
};
use gale_store::{
    ingest_reader, AttrKey, Database, ExternalId, IngestOptions, Node, NodeKind, Relation,
    Revision, WriteBatch,
};
use serde_json::json;

fn ts(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 4, 1, hour, 0, 0).unwrap()
}

fn ext(s: &str) -> ExternalId {
    ExternalId::new(s).unwrap()
}

fn kind(s: &str) -> NodeKind {
    NodeKind::new(s).unwrap()
}

fn rel(s: &str) -> Relation {
    Relation::new(s).unwrap()
}

fn key(s: &str) -> AttrKey {
    AttrKey::new(s).unwrap()
}

/// Seed a DOE hiring graph at 09:00 with applicants, vacancies, credentials,
/// typed edges (`holds`, `requires`), and free-text traits.
fn seed_doe_semantic_store() -> SemanticStore {
    let mut store = SemanticStore::open_in_memory().unwrap();
    let jsonl = r#"
{"type": "node", "kind": "credential", "external_id": "cert-math", "label": "Mathematics 7-12"}
{"type": "node", "kind": "credential", "external_id": "cert-bilingual", "label": "Bilingual Education Ext."}
{"type": "node", "kind": "credential", "external_id": "cert-art", "label": "Visual Arts K-12"}
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "applicant", "external_id": "bob", "label": "Bob Chen"}
{"type": "node", "kind": "vacancy", "external_id": "vac-ps11-math", "label": "Bilingual Math (P.S. 11)"}
{"type": "node", "kind": "vacancy", "external_id": "vac-ps42-math", "label": "Algebra Math (P.S. 42)"}
{"type": "node", "kind": "vacancy", "external_id": "vac-ps42-art", "label": "Studio Art (P.S. 42)"}

{"type": "edge", "src": "alice", "rel": "holds", "dst": "cert-math", "source": "nysed"}
{"type": "edge", "src": "alice", "rel": "holds", "dst": "cert-bilingual", "source": "nysed"}
{"type": "edge", "src": "bob", "rel": "holds", "dst": "cert-art", "source": "nysed"}

{"type": "edge", "src": "vac-ps11-math", "rel": "requires", "dst": "cert-math", "source": "doe-hr"}
{"type": "edge", "src": "vac-ps11-math", "rel": "requires", "dst": "cert-bilingual", "source": "doe-hr"}
{"type": "edge", "src": "vac-ps42-math", "rel": "requires", "dst": "cert-math", "source": "doe-hr"}
{"type": "edge", "src": "vac-ps42-art", "rel": "requires", "dst": "cert-art", "source": "doe-hr"}

{"type": "attr", "node": "alice", "key": "years_experience", "value": 6, "source": "doe-hr"}
{"type": "attr", "node": "alice", "key": "statement", "value": "Bilingual mathematics educator teaching algebra geometry and dual language STEM in Bronx schools", "source": "portal"}
{"type": "attr", "node": "bob", "key": "statement", "value": "Elementary studio art ceramics watercolor painting and sculpture instructor", "source": "portal"}
{"type": "attr", "node": "vac-ps11-math", "key": "description", "value": "Seeking bilingual mathematics teacher for algebra geometry and dual language STEM classes", "source": "doe-hr"}
{"type": "attr", "node": "vac-ps42-math", "key": "description", "value": "Middle school mathematics teacher for foundational algebra and test preparation", "source": "doe-hr"}
{"type": "attr", "node": "vac-ps42-art", "key": "description", "value": "Visual arts teacher leading ceramics studio watercolor painting and sculpture", "source": "doe-hr"}
"#;
    let opts = IngestOptions::new("seed", ts(9)).with_summary("initial DOE semantic seed");
    let report = ingest_reader(store.db_mut(), Cursor::new(jsonl), &opts).unwrap();
    assert_eq!(report.revision.as_i64(), 1);
    store
}

#[test]
fn hash_embedder_is_deterministic_across_instances_and_batches() {
    let e1 = HashEmbedder::default();
    let e2 = HashEmbedder::default();

    let inputs = [
        "Bilingual mathematics educator teaching algebra in Bronx high schools",
        "Visual arts ceramics and watercolor studio instructor",
    ];

    let batch_1 = e1.embed_batch(&inputs).unwrap();
    let batch_2 = e2.embed_batch(&inputs).unwrap();
    assert_eq!(batch_1, batch_2);
    assert_eq!(batch_1[0], e1.embed_one(inputs[0]).unwrap());
    assert_eq!(batch_1[1], e2.embed_one(inputs[1]).unwrap());
}

#[test]
fn changed_text_re_embeds_and_as_of_lookups_return_the_old_vector() {
    let mut store = seed_doe_semantic_store();
    let embedder = HashEmbedder::default();

    let alice = Node::by_external_id(&ext("alice"), store.db())
        .unwrap()
        .unwrap();

    // Revision 1: embed all 5 free-text statements/descriptions (skipping numeric `years_experience`).
    let r1 = store.embed(&embedder, EmbedScope::Current).unwrap();
    assert_eq!(r1.scanned, 5);
    assert_eq!(r1.embedded, 5);
    assert_eq!(r1.skipped, 0);

    let alice_rev1 = store
        .vectors_for_node(alice.id, &embedder, None)
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(alice_rev1.revision.as_i64(), 1);
    assert_eq!(alice_rev1.trait_key.as_str(), "statement");

    // Revision 2 (11:00): Alice updates her statement to focus on ceramics and studio art.
    {
        let mut batch = WriteBatch::begin(store.db_mut(), ts(11))
            .unwrap()
            .with_source("portal");
        batch
            .set_attr(
                alice.id,
                &key("statement"),
                json!(
                    "Visual arts teacher leading ceramics studio watercolor painting and sculpture"
                ),
                "portal",
            )
            .unwrap();
        let commit = batch.commit().unwrap();
        assert_eq!(commit.revision.as_i64(), 2);
    }

    // Incremental `embed --since 1` picks up only Alice's changed statement.
    let r2 = store
        .embed(
            &embedder,
            EmbedScope::Since {
                revision: Revision::new(1),
            },
        )
        .unwrap();
    assert_eq!(r2.scanned, 1);
    assert_eq!(r2.embedded, 1);
    assert_eq!(r2.skipped, 0);

    // Current vector is the revision 2 embedding; pure semantic search now puts vac-ps42-art #1.
    let alice_current = store
        .vectors_for_node(alice.id, &embedder, None)
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(alice_current.revision.as_i64(), 2);
    assert_ne!(alice_current.vector, alice_rev1.vector);

    let current_matches = store
        .similar(
            alice.id,
            &embedder,
            &SimilarQuery::new(3)
                .with_kind(kind("vacancy"))
                .with_weights(SimilarityWeights::semantic_only()),
        )
        .unwrap();
    assert_eq!(current_matches[0].node.external_id.as_str(), "vac-ps42-art");

    // As-of 10:00 returns the exact revision 1 vector and puts vac-ps11-math #1.
    let alice_at_10 = store
        .vectors_for_node(alice.id, &embedder, Some(ts(10)))
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(alice_at_10.revision.as_i64(), 1);
    assert_eq!(alice_at_10.vector, alice_rev1.vector);

    let historical_matches = store
        .similar(
            alice.id,
            &embedder,
            &SimilarQuery::new(3)
                .with_kind(kind("vacancy"))
                .with_as_of(ts(10))
                .with_weights(SimilarityWeights::semantic_only()),
        )
        .unwrap();
    assert_eq!(
        historical_matches[0].node.external_id.as_str(),
        "vac-ps11-math"
    );

    // Revision 3 (13:00): Alice unsets her statement; current lookup sees no active vector,
    // while as-of 12:00 still returns her revision 2 vector.
    {
        let mut batch = WriteBatch::begin(store.db_mut(), ts(13)).unwrap();
        batch.unset_attr(alice.id, &key("statement")).unwrap();
        batch.commit().unwrap();
    }
    assert!(store
        .vectors_for_node(alice.id, &embedder, None)
        .unwrap()
        .is_empty());
    let alice_at_12 = store
        .vectors_for_node(alice.id, &embedder, Some(ts(12)))
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(alice_at_12.revision.as_i64(), 2);
}

#[test]
fn embed_all_backfills_historical_revisions_that_were_superseded_before_embedding() {
    let mut store = seed_doe_semantic_store();
    let embedder = HashEmbedder::default();
    let alice = Node::by_external_id(&ext("alice"), store.db())
        .unwrap()
        .unwrap();

    // Update Alice's statement BEFORE ever calling `embed`.
    {
        let mut batch = WriteBatch::begin(store.db_mut(), ts(11)).unwrap();
        batch
            .set_attr(
                alice.id,
                &key("statement"),
                json!("Updated statement focusing on robotics and AP computer science"),
                "portal",
            )
            .unwrap();
        batch.commit().unwrap();
    }

    // `EmbedScope::Current` embeds only the 5 currently open traits.
    let current = store.embed(&embedder, EmbedScope::Current).unwrap();
    assert_eq!(current.embedded, 5);
    assert!(store
        .vectors_for_node(alice.id, &embedder, Some(ts(10)))
        .unwrap()
        .is_empty());

    // `EmbedScope::All` backfills the superseded revision 1 statement without re-embedding the 5 current ones.
    let all = store.embed(&embedder, EmbedScope::All).unwrap();
    assert_eq!(all.scanned, 6);
    assert_eq!(all.embedded, 1);
    assert_eq!(all.skipped, 5);

    let rev1 = store
        .vectors_for_node(alice.id, &embedder, Some(ts(10)))
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(rev1.revision.as_i64(), 1);
}

#[test]
fn graph_jaccard_similarity_scores_shared_holds_and_requires_neighbors_across_time() {
    let mut store = seed_doe_semantic_store();
    let alice = Node::by_external_id(&ext("alice"), store.db())
        .unwrap()
        .unwrap();
    let vac_ps11 = Node::by_external_id(&ext("vac-ps11-math"), store.db())
        .unwrap()
        .unwrap();
    let vac_ps42_math = Node::by_external_id(&ext("vac-ps42-math"), store.db())
        .unwrap()
        .unwrap();
    let vac_ps42_art = Node::by_external_id(&ext("vac-ps42-art"), store.db())
        .unwrap()
        .unwrap();

    let rels = vec![rel("holds"), rel("requires")];

    // Alice holds {cert-math, cert-bilingual}.
    // vac-ps11-math requires {cert-math, cert-bilingual} => Jaccard = 2/2 = 1.0.
    let ps11_sim = store
        .graph_similarity(alice.id, vac_ps11.id, &rels, None)
        .unwrap();
    assert!((ps11_sim.score - 1.0).abs() < 1e-12);
    assert_eq!(
        ps11_sim
            .shared_neighbors
            .iter()
            .map(ExternalId::as_str)
            .collect::<Vec<_>>(),
        vec!["cert-bilingual", "cert-math"]
    );

    // vac-ps42-math requires {cert-math} => Jaccard = 1/2 = 0.5.
    let ps42_sim = store
        .graph_similarity(alice.id, vac_ps42_math.id, &rels, None)
        .unwrap();
    assert!((ps42_sim.score - 0.5).abs() < 1e-12);
    assert_eq!(
        ps42_sim
            .shared_neighbors
            .iter()
            .map(ExternalId::as_str)
            .collect::<Vec<_>>(),
        vec!["cert-math"]
    );

    // vac-ps42-art requires {cert-art} => Jaccard = 0/3 = 0.0.
    let art_sim = store
        .graph_similarity(alice.id, vac_ps42_art.id, &rels, None)
        .unwrap();
    assert_eq!(art_sim.score, 0.0);
    assert!(art_sim.shared_neighbors.is_empty());

    // At 12:00, Alice lets her bilingual extension lapse; current Jaccard with vac-ps11 drops to 0.5,
    // while as-of 10:00 it remains 1.0.
    let cert_bilingual = Node::by_external_id(&ext("cert-bilingual"), store.db())
        .unwrap()
        .unwrap();
    {
        let mut batch = WriteBatch::begin(store.db_mut(), ts(12)).unwrap();
        batch
            .unset_edge(alice.id, &rel("holds"), cert_bilingual.id)
            .unwrap();
        batch.commit().unwrap();
    }

    let now_ps11 = store
        .graph_similarity(alice.id, vac_ps11.id, &rels, None)
        .unwrap();
    assert!((now_ps11.score - 0.5).abs() < 1e-12);

    let past_ps11 = store
        .graph_similarity(alice.id, vac_ps11.id, &rels, Some(ts(10)))
        .unwrap();
    assert!((past_ps11.score - 1.0).abs() < 1e-12);
}

#[test]
fn combined_similarity_blends_semantic_embeddings_and_graph_overlap_for_preference_building() {
    let mut store = seed_doe_semantic_store();
    let embedder = HashEmbedder::default();
    store.embed(&embedder, EmbedScope::Current).unwrap();

    let alice = Node::by_external_id(&ext("alice"), store.db())
        .unwrap()
        .unwrap();
    let vac_ps11 = Node::by_external_id(&ext("vac-ps11-math"), store.db())
        .unwrap()
        .unwrap();
    let vac_ps42_math = Node::by_external_id(&ext("vac-ps42-math"), store.db())
        .unwrap()
        .unwrap();

    let query = SimilarQuery::new(5)
        .with_kind(kind("vacancy"))
        .with_relations(vec![rel("holds"), rel("requires")])
        .with_weights(SimilarityWeights::new(0.6, 0.4).unwrap());

    let matches = store.similar(alice.id, &embedder, &query).unwrap();
    assert_eq!(matches.len(), 3);
    assert_eq!(matches[0].node.external_id.as_str(), "vac-ps11-math");
    assert_eq!(matches[1].node.external_id.as_str(), "vac-ps42-math");
    assert_eq!(matches[2].node.external_id.as_str(), "vac-ps42-art");

    // `score_pair` matches the exact breakdown returned by `similar`.
    let pair_ps11 = store
        .score_pair(alice.id, vac_ps11.id, &embedder, &query)
        .unwrap();
    let pair_ps42 = store
        .score_pair(alice.id, vac_ps42_math.id, &embedder, &query)
        .unwrap();
    assert!((pair_ps11.combined - matches[0].score.combined).abs() < 1e-12);
    assert!((pair_ps42.combined - matches[1].score.combined).abs() < 1e-12);
    assert!(pair_ps11.combined > pair_ps42.combined);
    assert!(pair_ps11.semantic.unwrap() > 0.5);
    assert!((pair_ps11.graph - 1.0).abs() < 1e-12);
}

#[test]
fn file_backed_store_persists_vectors_and_remains_readable_by_gale_store() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("gale.db");
    let embedder = HashEmbedder::default();

    // Open file-backed SemanticStore, write Alice + statement, and embed.
    let expected_vec = {
        let mut store = SemanticStore::open(&db_path).unwrap();
        let mut batch = WriteBatch::begin(store.db_mut(), ts(9)).unwrap();
        let (alice, _) = batch
            .upsert_node(&kind("applicant"), &ext("alice"), "Alice Rivera")
            .unwrap();
        batch
            .set_attr(
                alice.id,
                &key("statement"),
                json!("Dedicated special education and bilingual literacy specialist"),
                "portal",
            )
            .unwrap();
        batch.commit().unwrap();

        let report = store.embed(&embedder, EmbedScope::Current).unwrap();
        assert_eq!(report.embedded, 1);
        store
            .vectors_for_node(alice.id, &embedder, None)
            .unwrap()
            .pop()
            .unwrap()
            .vector
    };

    // Reopen with SemanticStore: vector persists across close/reopen.
    {
        let store = SemanticStore::open_existing(&db_path).unwrap();
        assert_eq!(store.db().schema_version().unwrap(), 2);
        assert_eq!(store.semantic_schema_version().unwrap(), 1);
        let alice = Node::by_external_id(&ext("alice"), store.db())
            .unwrap()
            .unwrap();
        let loaded = store
            .vectors_for_node(alice.id, &embedder, None)
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(loaded.vector, expected_vec);
    }

    // Plain `gale_store::Database` can still read the typed graph in the same SQLite file.
    {
        let db = Database::open_existing(&db_path).unwrap();
        let alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
        assert_eq!(alice.label, "Alice Rivera");
    }
}
