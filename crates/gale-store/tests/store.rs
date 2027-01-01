//! Story-based integration tests for `gale-store`.
//!
//! Actors: Alice and Bob (applicants), P.S. 11 and P.S. 42 (employers),
//! District 2, Math 7–12 credential, and an open Math vacancy.

use std::io::Cursor;

use chrono::{DateTime, TimeZone, Utc};
use serde_json::json;

use gale_store::{
    ingest_reader, Attr, AttrKey, Database, Direction, Edge, ExternalId, GraphChanges,
    GraphSnapshot, IngestOptions, IngestRecord, Node, NodeKind, NodeView, Relation, Revision,
    RevisionRecord, StoreError, TraitWriteOutcome, WriteBatch,
};

fn ts(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 4, 1, hour, 0, 0).unwrap()
}

fn kind(s: &str) -> NodeKind {
    NodeKind::new(s).unwrap()
}

fn ext(s: &str) -> ExternalId {
    ExternalId::new(s).unwrap()
}

fn rel(s: &str) -> Relation {
    Relation::new(s).unwrap()
}

fn key(s: &str) -> AttrKey {
    AttrKey::new(s).unwrap()
}

/// Seed a store with Alice, Bob, P.S. 11, P.S. 42, and Math 7–12 at `ts(9)`.
fn seed_doe_graph() -> Database {
    let mut db = Database::open_in_memory().unwrap();
    let jsonl = r#"
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "applicant", "external_id": "bob", "label": "Bob Chen"}
{"type": "node", "kind": "employer", "external_id": "ps-11", "label": "P.S. 11"}
{"type": "node", "kind": "employer", "external_id": "ps-42", "label": "P.S. 42"}
{"type": "node", "kind": "credential", "external_id": "cert-math", "label": "Math 7-12"}
{"type": "edge", "src": "alice", "rel": "holds", "dst": "cert-math", "source": "doe-hr"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "weight": 0.9, "value": {"rank": 1}, "source": "portal"}
{"type": "edge", "src": "bob", "rel": "prefers", "dst": "ps-11", "weight": 0.6, "value": {"rank": 1}, "source": "portal"}
{"type": "attr", "node": "alice", "key": "years_experience", "value": 4, "source": "doe-hr"}
{"type": "attr", "node": "ps-11", "key": "borough", "value": "Manhattan", "source": "doe-dir"}
"#;
    let opts = IngestOptions::new("seed", ts(9)).with_summary("initial DOE roster");
    let report = ingest_reader(&mut db, Cursor::new(jsonl), &opts).unwrap();
    assert_eq!(report.revision, Revision::from_test(1));
    assert!(report.changed);
    db
}

trait RevisionExt {
    fn from_test(n: i64) -> Revision;
}

impl RevisionExt for Revision {
    fn from_test(n: i64) -> Revision {
        serde_json::from_value(json!(n)).unwrap()
    }
}

#[test]
fn updating_a_trait_closes_the_open_row_and_opens_a_new_one_without_deleting() {
    let mut db = seed_doe_graph();
    let alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
    let ps_11 = Node::by_external_id(&ext("ps-11"), &db).unwrap().unwrap();

    // At 10:00, Alice lowers her preference weight for P.S. 11 and updates her years of experience.
    let mut batch = WriteBatch::begin(&mut db, ts(10))
        .unwrap()
        .with_source("portal");
    let (new_edge, edge_outcome) = batch
        .set_edge(
            alice.id,
            &rel("prefers"),
            ps_11.id,
            Some(json!({"rank": 2})),
            Some(0.4),
            "portal",
        )
        .unwrap();
    let (new_attr, attr_outcome) = batch
        .set_attr(alice.id, &key("years_experience"), json!(5), "doe-hr")
        .unwrap();
    let commit = batch.commit().unwrap();

    assert_eq!(edge_outcome, TraitWriteOutcome::Replaced);
    assert_eq!(attr_outcome, TraitWriteOutcome::Replaced);
    assert!(commit.changed);
    assert_eq!(commit.revision.as_i64(), 2);

    // Full history retains BOTH the closed original row and the new open row.
    let edge_history = Edge::history_neighbors(alice.id, Some(&rel("prefers")), &db).unwrap();
    assert_eq!(edge_history.len(), 2);

    let old_edge = &edge_history[0].edge;
    assert!(!old_edge.is_current());
    assert_eq!(old_edge.weight, Some(0.9));
    assert_eq!(old_edge.valid_from, ts(9));
    assert_eq!(old_edge.valid_to, Some(ts(10)));
    assert_eq!(old_edge.created_revision.as_i64(), 1);
    assert_eq!(old_edge.closed_revision.unwrap().as_i64(), 2);

    let current_edge = &edge_history[1].edge;
    assert!(current_edge.is_current());
    assert_eq!(current_edge.id, new_edge.id);
    assert_eq!(current_edge.weight, Some(0.4));
    assert_eq!(current_edge.valid_from, ts(10));
    assert_eq!(current_edge.valid_to, None);
    assert_eq!(current_edge.created_revision.as_i64(), 2);

    // Same append-only close-and-reopen behavior for scalar attributes.
    let attr_history = Attr::history_for_node(alice.id, &db).unwrap();
    assert_eq!(attr_history.len(), 2);
    assert_eq!(attr_history[0].value, json!(4));
    assert_eq!(attr_history[0].valid_from, ts(9));
    assert_eq!(attr_history[0].valid_to, Some(ts(10)));
    assert_eq!(attr_history[1].id, new_attr.id);
    assert_eq!(attr_history[1].value, json!(5));
    assert_eq!(attr_history[1].valid_from, ts(10));
    assert_eq!(attr_history[1].valid_to, None);

    // At 11:00, Alice withdraws her preference for P.S. 11: closed, never deleted.
    let mut batch = WriteBatch::begin(&mut db, ts(11)).unwrap();
    let closed = batch
        .unset_edge(alice.id, &rel("prefers"), ps_11.id)
        .unwrap();
    assert!(closed.is_some());
    let commit = batch.commit().unwrap();
    assert_eq!(commit.revision.as_i64(), 3);

    // Currently no open `prefers` edge, yet both historical rows remain intact.
    assert!(Edge::neighbors(
        alice.id,
        Some(&rel("prefers")),
        Direction::Outgoing,
        None,
        &db
    )
    .unwrap()
    .is_empty());
    let edge_history = Edge::history_neighbors(alice.id, Some(&rel("prefers")), &db).unwrap();
    assert_eq!(edge_history.len(), 2);
    assert_eq!(edge_history[1].edge.valid_to, Some(ts(11)));
    assert_eq!(edge_history[1].edge.closed_revision.unwrap().as_i64(), 3);

    // Unsetting again is a no-op and does not bump the revision.
    let mut batch = WriteBatch::begin(&mut db, ts(12)).unwrap();
    assert!(batch
        .unset_edge(alice.id, &rel("prefers"), ps_11.id)
        .unwrap()
        .is_none());
    let noop = batch.commit().unwrap();
    assert!(!noop.changed);
    assert_eq!(noop.revision.as_i64(), 3);
}

#[test]
fn as_of_queries_reconstruct_the_graph_at_every_point_in_time() {
    let mut db = seed_doe_graph();
    let alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
    let ps_11 = Node::by_external_id(&ext("ps-11"), &db).unwrap().unwrap();
    let ps_42 = Node::by_external_id(&ext("ps-42"), &db).unwrap().unwrap();

    // At 10:00, Alice switches preference to P.S. 42, updates weight on P.S. 11, and gains experience.
    let mut batch = WriteBatch::begin(&mut db, ts(10)).unwrap();
    batch
        .set_edge(
            alice.id,
            &rel("prefers"),
            ps_11.id,
            None,
            Some(0.3),
            "portal",
        )
        .unwrap();
    batch
        .set_edge(
            alice.id,
            &rel("prefers"),
            ps_42.id,
            None,
            Some(0.95),
            "portal",
        )
        .unwrap();
    batch
        .set_attr(alice.id, &key("years_experience"), json!(5), "doe-hr")
        .unwrap();
    batch
        .upsert_node(&kind("district"), &ext("d2"), "District 2")
        .unwrap();
    batch.commit().unwrap();

    // At 11:00, Alice unsets her preference for P.S. 11 and removes `years_experience`.
    let mut batch = WriteBatch::begin(&mut db, ts(11)).unwrap();
    batch
        .unset_edge(alice.id, &rel("prefers"), ps_11.id)
        .unwrap();
    batch
        .unset_attr(alice.id, &key("years_experience"))
        .unwrap();
    batch.commit().unwrap();

    // Before the first batch (08:00): the graph is empty at revision 0.
    let before = GraphSnapshot::at(Some(ts(8)), &db).unwrap();
    assert_eq!(before.revision, Revision::ZERO);
    assert!(before.nodes.is_empty());
    assert!(before.edges.is_empty());
    assert!(before.attrs.is_empty());
    assert!(
        NodeView::for_external_id(&ext("alice"), None, Some(ts(8)), &db)
            .unwrap()
            .is_none()
    );

    // As of 09:00 (revision 1): 5 nodes, Alice prefers only P.S. 11 at weight 0.9, 4 yrs exp.
    let at_9 = GraphSnapshot::at(Some(ts(9)), &db).unwrap();
    assert_eq!(at_9.revision.as_i64(), 1);
    assert_eq!(at_9.nodes.len(), 5);
    assert_eq!(at_9.edges.len(), 3);
    assert_eq!(at_9.attrs.len(), 2);

    let alice_at_9 =
        NodeView::for_external_id(&ext("alice"), Some(&rel("prefers")), Some(ts(9)), &db)
            .unwrap()
            .unwrap();
    assert_eq!(alice_at_9.revision.as_i64(), 1);
    assert_eq!(alice_at_9.outgoing.len(), 1);
    assert_eq!(alice_at_9.outgoing[0].node.external_id, ext("ps-11"));
    assert_eq!(alice_at_9.outgoing[0].edge.weight, Some(0.9));
    assert_eq!(alice_at_9.attrs[0].value, json!(4));

    // As of 10:00 (revision 2): District 2 exists, Alice prefers both schools, 5 yrs exp.
    let at_10 = GraphSnapshot::at(Some(ts(10)), &db).unwrap();
    assert_eq!(at_10.revision.as_i64(), 2);
    assert_eq!(at_10.nodes.len(), 6);

    let alice_at_10 =
        NodeView::for_external_id(&ext("alice"), Some(&rel("prefers")), Some(ts(10)), &db)
            .unwrap()
            .unwrap();
    assert_eq!(alice_at_10.outgoing.len(), 2);
    assert_eq!(alice_at_10.outgoing[0].node.external_id, ext("ps-11"));
    assert_eq!(alice_at_10.outgoing[0].edge.weight, Some(0.3));
    assert_eq!(alice_at_10.outgoing[1].node.external_id, ext("ps-42"));
    assert_eq!(alice_at_10.outgoing[1].edge.weight, Some(0.95));
    assert_eq!(alice_at_10.attrs[0].value, json!(5));

    // As of 11:00 / current (revision 3): Alice prefers only P.S. 42, no `years_experience`.
    let current = GraphSnapshot::at(None, &db).unwrap();
    assert_eq!(current.revision.as_i64(), 3);
    let alice_now = NodeView::for_external_id(&ext("alice"), Some(&rel("prefers")), None, &db)
        .unwrap()
        .unwrap();
    assert_eq!(alice_now.outgoing.len(), 1);
    assert_eq!(alice_now.outgoing[0].node.external_id, ext("ps-42"));
    assert!(alice_now.attrs.is_empty());
}

#[test]
fn neighbors_by_relation_support_outgoing_and_incoming_traversal() {
    let db = seed_doe_graph();
    let alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
    let ps_11 = Node::by_external_id(&ext("ps-11"), &db).unwrap().unwrap();

    // Outgoing `holds` from Alice -> Math 7-12 credential only.
    let holds = Edge::neighbors(
        alice.id,
        Some(&rel("holds")),
        Direction::Outgoing,
        None,
        &db,
    )
    .unwrap();
    assert_eq!(holds.len(), 1);
    assert_eq!(holds[0].node.external_id, ext("cert-math"));

    // Incoming `prefers` to P.S. 11 -> both Alice and Bob.
    let applicants = Edge::neighbors(
        ps_11.id,
        Some(&rel("prefers")),
        Direction::Incoming,
        None,
        &db,
    )
    .unwrap();
    let ext_ids: Vec<&str> = applicants
        .iter()
        .map(|n| n.node.external_id.as_str())
        .collect();
    assert_eq!(ext_ids, vec!["alice", "bob"]);
}

#[test]
fn changes_since_reports_new_nodes_opened_and_closed_traits_and_revisions() {
    let mut db = seed_doe_graph();
    let alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
    let ps_11 = Node::by_external_id(&ext("ps-11"), &db).unwrap().unwrap();

    // Right after seed at 09:00, nothing has changed strictly after 09:00.
    let empty = GraphChanges::since(ts(9), &db).unwrap();
    assert!(empty.is_empty());
    assert_eq!(empty.latest_revision.as_i64(), 1);

    // At 10:00, add a vacancy node and replace Alice's preference weight for P.S. 11.
    let mut batch = WriteBatch::begin(&mut db, ts(10))
        .unwrap()
        .with_source("hr-sync")
        .with_summary("morning update");
    batch
        .upsert_node(&kind("vacancy"), &ext("vac-math-1"), "Math Teacher")
        .unwrap();
    batch
        .set_edge(
            alice.id,
            &rel("prefers"),
            ps_11.id,
            None,
            Some(1.0),
            "portal",
        )
        .unwrap();
    batch
        .set_attr(alice.id, &key("years_experience"), json!(6), "doe-hr")
        .unwrap();
    batch.commit().unwrap();

    // Changes since 09:00 include revision 2, the new vacancy, and the closed+opened edge/attr pairs.
    let changes = GraphChanges::since(ts(9), &db).unwrap();
    assert!(!changes.is_empty());
    assert_eq!(changes.latest_revision.as_i64(), 2);
    assert_eq!(changes.revisions.len(), 1);
    assert_eq!(changes.revisions[0].revision.as_i64(), 2);
    assert_eq!(
        changes.revisions[0].summary.as_deref(),
        Some("morning update")
    );
    assert_eq!(changes.nodes.len(), 1);
    assert_eq!(changes.nodes[0].external_id, ext("vac-math-1"));
    assert_eq!(changes.edges_closed.len(), 1);
    assert_eq!(changes.edges_closed[0].weight, Some(0.9));
    assert_eq!(changes.edges_opened.len(), 1);
    assert_eq!(changes.edges_opened[0].weight, Some(1.0));
    assert_eq!(changes.attrs_closed.len(), 1);
    assert_eq!(changes.attrs_closed[0].value, json!(4));
    assert_eq!(changes.attrs_opened.len(), 1);
    assert_eq!(changes.attrs_opened[0].value, json!(6));

    // RevisionRecord::get retrieves the stored provenance.
    let rev2 = RevisionRecord::get(changes.latest_revision, &db)
        .unwrap()
        .unwrap();
    assert_eq!(rev2.source.as_deref(), Some("hr-sync"));
}

#[test]
fn ingest_is_idempotent_on_external_id_and_rolls_back_on_error() {
    let mut db = Database::open_in_memory().unwrap();

    let feed = r#"
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "employer", "external_id": "ps-11", "label": "P.S. 11"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "weight": 0.8, "value": {"b": 2, "a": 1}, "source": "portal"}
{"type": "attr", "node": "alice", "key": "bilingual", "value": true, "source": "doe-hr"}
"#;

    // First ingest creates everything under revision 1.
    let r1 = ingest_reader(
        &mut db,
        Cursor::new(feed),
        &IngestOptions::new("feed", ts(9)),
    )
    .unwrap();
    assert!(r1.changed);
    assert_eq!(r1.revision.as_i64(), 1);
    assert_eq!(r1.nodes_created, 2);
    assert_eq!(r1.edges_created, 1);
    assert_eq!(r1.attrs_created, 1);

    // Re-ingesting the exact same payload (even with reordered JSON object keys) is a pure no-op.
    let feed_reordered = r#"
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "employer", "external_id": "ps-11", "label": "P.S. 11"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "weight": 0.8, "value": {"a": 1, "b": 2}, "source": "portal"}
{"type": "attr", "node": "alice", "key": "bilingual", "value": true, "source": "doe-hr"}
"#;
    let r2 = ingest_reader(
        &mut db,
        Cursor::new(feed_reordered),
        &IngestOptions::new("feed", ts(10)),
    )
    .unwrap();
    assert!(!r2.changed);
    assert_eq!(r2.revision.as_i64(), 1);
    assert_eq!(r2.unchanged, 4);

    // A bad batch fails atomically: a new node on line 1 is rolled back when line 2 fails.
    let bad_feed = r#"
{"type": "node", "kind": "applicant", "external_id": "charlie", "label": "Charlie"}
{"type": "edge", "src": "charlie", "rel": "prefers", "dst": "does-not-exist"}
"#;
    let err = ingest_reader(
        &mut db,
        Cursor::new(bad_feed),
        &IngestOptions::new("feed", ts(11)),
    )
    .unwrap_err();
    assert!(matches!(err, StoreError::IngestLine { line: 3, .. }));
    assert!(Node::by_external_id(&ext("charlie"), &db)
        .unwrap()
        .is_none());
    assert_eq!(RevisionRecord::latest(&db).unwrap().as_i64(), 1);

    // Attempting to change an existing node's kind is rejected and rolled back.
    let mismatch =
        r#"{"type": "node", "kind": "employer", "external_id": "alice", "label": "Alice"}"#;
    let err = ingest_reader(
        &mut db,
        Cursor::new(mismatch),
        &IngestOptions::new("feed", ts(12)),
    )
    .unwrap_err();
    assert!(matches!(err, StoreError::IngestLine { line: 1, .. }));
    let alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
    assert_eq!(alice.kind, kind("applicant"));
    assert_eq!(Node::get(alice.id, &db).unwrap().unwrap(), alice);

    // A follow-up feed can update a node label and retract a trait with `unset: true`.
    let retract = r#"
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice M. Rivera"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "unset": true}
{"type": "attr", "node": "alice", "key": "bilingual", "unset": true}
"#;
    let r3 = ingest_reader(
        &mut db,
        Cursor::new(retract),
        &IngestOptions::new("feed", ts(13)),
    )
    .unwrap();
    assert!(r3.changed);
    assert_eq!(r3.revision.as_i64(), 2);
    assert_eq!(r3.nodes_updated, 1);
    assert_eq!(r3.edges_closed, 1);
    assert_eq!(r3.attrs_closed, 1);
    let updated_alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
    assert_eq!(updated_alice.label, "Alice M. Rivera");
    assert!(Attr::for_node(alice.id, None, &db).unwrap().is_empty());
}

#[test]
fn non_finite_edge_weights_are_rejected() {
    let mut db = seed_doe_graph();
    let alice = Node::by_external_id(&ext("alice"), &db).unwrap().unwrap();
    let ps_11 = Node::by_external_id(&ext("ps-11"), &db).unwrap().unwrap();

    let mut batch = WriteBatch::begin(&mut db, ts(10)).unwrap();
    assert!(matches!(
        batch.set_edge(
            alice.id,
            &rel("prefers"),
            ps_11.id,
            None,
            Some(f64::NAN),
            "portal"
        ),
        Err(StoreError::InvalidWeight(_))
    ));
    assert!(matches!(
        batch.set_edge(
            alice.id,
            &rel("prefers"),
            ps_11.id,
            None,
            Some(f64::INFINITY),
            "portal"
        ),
        Err(StoreError::InvalidWeight(_))
    ));
}

#[test]
fn ingest_validator_hook_enforces_domain_rules_and_rolls_back_atomically() {
    struct StrictValidator;

    impl gale_store::IngestValidator for StrictValidator {
        fn validate_node(&self, kind: &NodeKind, _external_id: &ExternalId) -> Result<(), String> {
            if matches!(kind.as_str(), "applicant" | "school") {
                Ok(())
            } else {
                Err(format!("disallowed kind `{kind}`"))
            }
        }

        fn validate_edge(
            &self,
            src_kind: &NodeKind,
            rel: &Relation,
            dst_kind: &NodeKind,
        ) -> Result<(), String> {
            if src_kind.as_str() == "applicant"
                && rel.as_str() == "prefers"
                && dst_kind.as_str() == "school"
            {
                Ok(())
            } else {
                Err(format!("disallowed edge {src_kind} -{rel}-> {dst_kind}"))
            }
        }

        fn validate_attr(
            &self,
            _node_kind: &NodeKind,
            key: &AttrKey,
            _value: Option<&serde_json::Value>,
        ) -> Result<(), String> {
            if key.as_str() == "clearance" {
                Ok(())
            } else {
                Err(format!("disallowed attr `{key}`"))
            }
        }
    }

    let mut db = Database::open_in_memory().unwrap();
    let opts = IngestOptions::new("validated-feed", ts(9));

    // A batch that violates the validator on line 3 rolls back lines 1 and 2.
    let bad = r#"{"type": "node", "kind": "applicant", "external_id": "alice"}
{"type": "node", "kind": "school", "external_id": "ps-11"}
{"type": "edge", "src": "ps-11", "rel": "prefers", "dst": "alice"}
"#;
    let err = gale_store::ingest_reader_with_validator(
        &mut db,
        Cursor::new(bad),
        &opts,
        &StrictValidator,
    )
    .unwrap_err();
    assert!(matches!(err, StoreError::IngestLine { line: 3, .. }));
    assert!(Node::by_external_id(&ext("alice"), &db).unwrap().is_none());

    // A compliant batch succeeds cleanly.
    let good = r#"{"type": "node", "kind": "applicant", "external_id": "alice"}
{"type": "node", "kind": "school", "external_id": "ps-11"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "weight": 0.9}
{"type": "attr", "node": "alice", "key": "clearance", "value": "cleared"}
"#;
    let report = gale_store::ingest_reader_with_validator(
        &mut db,
        Cursor::new(good),
        &opts,
        &StrictValidator,
    )
    .unwrap();
    assert_eq!(report.nodes_created, 2);
    assert_eq!(report.edges_created, 1);
    assert_eq!(report.attrs_created, 1);
}

#[test]
fn records_a_generator_serializes_are_the_lines_ingest_reads() {
    // A generator writes Alice, P.S. 11 and Alice's preference as records.
    let records = [
        IngestRecord::Node {
            kind: "applicant".into(),
            external_id: "alice".into(),
            label: Some("Alice Rivera".into()),
        },
        IngestRecord::Node {
            kind: "employer".into(),
            external_id: "ps-11".into(),
            label: None,
        },
        IngestRecord::Edge {
            src: "alice".into(),
            rel: "prefers".into(),
            dst: "ps-11".into(),
            value: None,
            weight: Some(0.9),
            source: Some("portal".into()),
            unset: false,
        },
    ];
    let jsonl: String = records
        .iter()
        .map(|r| serde_json::to_string(r).unwrap() + "\n")
        .collect();

    // Optional fields that are unset are left out, in the documented shape.
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(
        lines[1],
        r#"{"type":"node","kind":"employer","external_id":"ps-11"}"#
    );
    assert!(!lines[2].contains("unset") && !lines[2].contains("value"));

    // Ingest reads them back.
    let mut db = Database::open_in_memory().unwrap();
    let report = ingest_reader(
        &mut db,
        Cursor::new(jsonl),
        &IngestOptions::new("test", ts(9)),
    )
    .unwrap();
    assert_eq!(report.nodes_created, 2);
    assert_eq!(report.edges_created, 1);
}
