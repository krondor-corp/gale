//! Story-based tests for bitemporal reads: what the store knew at a revision.
//!
//! Actors: Alice, Bob and Carol (applicants), P.S. 11 and P.S. 42 (employers).
//! The DOE HR feed is late: on the afternoon of April 1 it back-fills facts
//! that held from 10:00 that morning, after the portal had already written
//! at noon.

use std::io::Cursor;

use chrono::{DateTime, TimeZone, Utc};
use serde_json::json;

use gale_store::{
    ingest_reader, Attr, Database, Edge, GraphSnapshot, IngestOptions, Node, Revision,
    RevisionRecord,
};

fn ts(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 4, 1, hour, 0, 0).unwrap()
}

fn ingest(db: &mut Database, at: DateTime<Utc>, jsonl: &str) -> Revision {
    let opts = IngestOptions::new("test", at);
    let report = ingest_reader(db, Cursor::new(jsonl), &opts).unwrap();
    assert!(report.changed);
    report.revision
}

/// Revision 1 at 09:00: Alice and Bob both prefer P.S. 11; Alice has 4 years.
fn seed_roster() -> (Database, Revision) {
    let mut db = Database::open_in_memory().unwrap();
    let rev = ingest(
        &mut db,
        ts(9),
        r#"
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "applicant", "external_id": "bob", "label": "Bob Chen"}
{"type": "node", "kind": "employer", "external_id": "ps-11", "label": "P.S. 11"}
{"type": "node", "kind": "employer", "external_id": "ps-42", "label": "P.S. 42"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "source": "portal"}
{"type": "edge", "src": "bob", "rel": "prefers", "dst": "ps-11", "source": "portal"}
{"type": "attr", "node": "alice", "key": "years_experience", "value": 4, "source": "doe-hr"}
"#,
    );
    (db, rev)
}

/// `(src, dst)` external ids of every `prefers` edge in `edges`.
fn preferences(edges: &[Edge], db: &Database) -> Vec<(String, String)> {
    edges
        .iter()
        .map(|e| {
            let src = Node::get(e.src, db).unwrap().unwrap();
            let dst = Node::get(e.dst, db).unwrap().unwrap();
            (
                src.external_id.as_str().to_string(),
                dst.external_id.as_str().to_string(),
            )
        })
        .collect()
}

fn pair(src: &str, dst: &str) -> (String, String) {
    (src.to_string(), dst.to_string())
}

fn years_of_experience(attrs: &[Attr]) -> Vec<serde_json::Value> {
    attrs
        .iter()
        .filter(|a| a.key.as_str() == "years_experience")
        .map(|a| a.value.clone())
        .collect()
}

// --- A late, back-dated correction -----------------------------------------

#[test]
fn a_back_dated_preference_ingested_later_is_unknown_before_its_revision() {
    let (mut db, _seeded) = seed_roster();

    // Noon: the portal writes revision 2 (Bob also likes P.S. 42).
    let before_feed = ingest(
        &mut db,
        ts(12),
        r#"{"type": "edge", "src": "bob", "rel": "prefers", "dst": "ps-42", "source": "portal"}"#,
    );

    // Afternoon: the late HR feed back-dates Alice's interest in P.S. 42 to 10:00.
    let after_feed = ingest(
        &mut db,
        ts(10),
        r#"{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-42", "source": "doe-hr"}"#,
    );
    assert!(after_feed > before_feed);

    // A fit made at revision 2 about 11:00 must not see Alice's back-dated edge.
    let known_then = Edge::list_known_at(ts(11), before_feed, &db).unwrap();
    assert_eq!(
        preferences(&known_then, &db),
        vec![pair("alice", "ps-11"), pair("bob", "ps-11")]
    );

    // Once revision 3 is in, the same 11:00 read includes it.
    let known_now = Edge::list_known_at(ts(11), after_feed, &db).unwrap();
    assert_eq!(
        preferences(&known_now, &db),
        vec![
            pair("alice", "ps-11"),
            pair("bob", "ps-11"),
            pair("alice", "ps-42")
        ]
    );

    // The valid-time-only as-of read leaks it regardless of revision.
    let as_of = GraphSnapshot::at(Some(ts(11)), &db).unwrap();
    assert_eq!(as_of.edges, known_now);
}

#[test]
fn a_back_dated_attribute_correction_keeps_the_old_value_at_earlier_revisions() {
    let (mut db, seeded) = seed_roster();

    // The HR feed later corrects Alice to 6 years, effective 10:00.
    let corrected = ingest(
        &mut db,
        ts(10),
        r#"{"type": "attr", "node": "alice", "key": "years_experience", "value": 6, "source": "doe-hr"}"#,
    );

    // At revision 1 the store still believed 4 years, even for 11:00.
    let known_then = Attr::list_known_at(ts(11), seeded, &db).unwrap();
    assert_eq!(years_of_experience(&known_then), vec![json!(4)]);

    // At revision 2 it knows 6 from 10:00, and 4 before.
    let known_now = Attr::list_known_at(ts(11), corrected, &db).unwrap();
    assert_eq!(years_of_experience(&known_now), vec![json!(6)]);
    let before_correction = Attr::list_known_at(ts(9), corrected, &db).unwrap();
    assert_eq!(years_of_experience(&before_correction), vec![json!(4)]);
}

#[test]
fn a_node_added_by_a_later_revision_is_absent_before_it() {
    let (mut db, seeded) = seed_roster();

    // Carol is registered later, back-dated to 10:00.
    let registered = ingest(
        &mut db,
        ts(10),
        r#"{"type": "node", "kind": "applicant", "external_id": "carol", "label": "Carol Diaz"}"#,
    );

    let names = |nodes: Vec<Node>| -> Vec<String> {
        nodes
            .into_iter()
            .map(|n| n.external_id.as_str().to_string())
            .collect()
    };
    let known_then = Node::list_known_at(ts(11), seeded, &db).unwrap();
    assert!(!names(known_then).contains(&"carol".to_string()));
    let known_now = Node::list_known_at(ts(11), registered, &db).unwrap();
    assert!(names(known_now).contains(&"carol".to_string()));
}

// --- Closing a trait --------------------------------------------------------

#[test]
fn bobs_withdrawn_preference_is_visible_before_the_close_revision_and_not_after() {
    let (mut db, seeded) = seed_roster();

    // 10:00, revision 2: Bob withdraws his preference for P.S. 11.
    let withdrawn = ingest(
        &mut db,
        ts(10),
        r#"{"type": "edge", "src": "bob", "rel": "prefers", "dst": "ps-11", "unset": true}"#,
    );
    let bob_edge = Edge::list_as_of(Some(ts(9)), &db)
        .unwrap()
        .into_iter()
        .find(|e| e.closed_revision == Some(withdrawn))
        .expect("Bob's edge is closed at revision 2");

    // At revision 1 nobody knew about the close, so at 11:00 Bob still prefers P.S. 11.
    let known_then = Edge::list_known_at(ts(11), seeded, &db).unwrap();
    assert!(known_then.iter().any(|e| e.id == bob_edge.id));

    // At revision 2 the close is known: gone at 11:00 ...
    let known_now = Edge::list_known_at(ts(11), withdrawn, &db).unwrap();
    assert!(!known_now.iter().any(|e| e.id == bob_edge.id));

    // ... but still valid at 09:00, before it was closed in valid time.
    let known_earlier = Edge::list_known_at(ts(9), withdrawn, &db).unwrap();
    assert!(known_earlier.iter().any(|e| e.id == bob_edge.id));
}

// --- Agreement with the as-of read -------------------------------------------

#[test]
fn at_the_latest_revision_known_at_matches_the_as_of_snapshot() {
    let (mut db, _seeded) = seed_roster();
    ingest(
        &mut db,
        ts(10),
        r#"
{"type": "edge", "src": "bob", "rel": "prefers", "dst": "ps-11", "unset": true}
{"type": "attr", "node": "alice", "key": "years_experience", "value": 5, "source": "doe-hr"}
"#,
    );
    let latest = ingest(
        &mut db,
        ts(12),
        r#"{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-42", "source": "portal"}"#,
    );

    for hour in [8, 9, 10, 11, 12, 13] {
        let as_of = GraphSnapshot::at(Some(ts(hour)), &db).unwrap();
        let known = GraphSnapshot::known_at(ts(hour), latest, &db).unwrap();
        assert_eq!(known.as_of, Some(ts(hour)));
        assert_eq!(known.revision, latest);
        assert_eq!(known.nodes, as_of.nodes, "nodes at {hour}:00");
        assert_eq!(known.edges, as_of.edges, "edges at {hour}:00");
        assert_eq!(known.attrs, as_of.attrs, "attrs at {hour}:00");
    }
}

// --- The valid time a revision pins -----------------------------------------

#[test]
fn a_back_dated_revision_pins_the_latest_time_the_store_had_reached() {
    let (mut db, seeded) = seed_roster();

    // Noon: the portal writes revision 2; then HR back-fills 10:00 as revision 3.
    let noon = ingest(
        &mut db,
        ts(12),
        r#"{"type": "edge", "src": "bob", "rel": "prefers", "dst": "ps-42", "source": "portal"}"#,
    );
    let late = ingest(
        &mut db,
        ts(10),
        r#"{"type": "attr", "node": "bob", "key": "years_experience", "value": 2, "source": "doe-hr"}"#,
    );

    // Revision 1 pins 09:00; revision 2 pins noon; revision 3, though
    // back-dated to 10:00, still pins noon: the store had already seen noon.
    assert_eq!(
        RevisionRecord::valid_through(seeded, &db).unwrap(),
        Some(ts(9))
    );
    assert_eq!(
        RevisionRecord::valid_through(noon, &db).unwrap(),
        Some(ts(12))
    );
    assert_eq!(
        RevisionRecord::valid_through(late, &db).unwrap(),
        Some(ts(12))
    );
    assert_eq!(
        RevisionRecord::valid_through(Revision::ZERO, &db).unwrap(),
        None
    );
}
