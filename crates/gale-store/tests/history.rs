//! Story-based integration tests for hiring-history events.
//!
//! Actors: Alice (`t-00412`) and Bob (`t-00977`), teachers; P.S. 15
//! (`01M015`) and P.S. 11 (`02M011`), schools. P.S. 15 opens an SWD vacancy
//! `v-88` in March 2024, Alice applies, is offered it, accepts and is hired,
//! then leaves in June 2026.

use std::io::Cursor;

use chrono::{DateTime, TimeZone, Utc};
use serde_json::json;

use gale_store::{
    ingest_history_reader, ingest_reader, Database, ExternalId, HistCoverage, HistEvent, HistKind,
    HistoryIngestOptions, IngestOptions, Revision, RevisionRecord, StoreError,
};

const ALICE_AT_PS15: &str = r#"
{"external_id":"ev-1","kind":"vacancy_open","at":"2024-03-01T00:00:00Z","school":"01M015","vacancy":"v-88","payload":{"area":"swd-7-12","seats":1}}
{"external_id":"ev-2","kind":"application","at":"2024-03-09T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88"}
{"external_id":"ev-3","kind":"offer","at":"2024-04-01T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88"}
{"external_id":"ev-4","kind":"offer_response","at":"2024-04-05T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88","outcome":"accepted"}
{"external_id":"ev-5","kind":"exit","at":"2026-06-30T00:00:00Z","teacher":"t-00412","school":"01M015","outcome":"left","payload":{"by":"teacher"}}
"#;

fn ts(y: i32, m: u32, d: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
}

fn load_day(day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, day, 9, 0, 0).unwrap()
}

fn ext(raw: &str) -> ExternalId {
    ExternalId::new(raw).unwrap()
}

/// A store holding Alice, Bob, P.S. 15 and P.S. 11 at revision 1.
fn roster() -> Database {
    let mut db = Database::open_in_memory().unwrap();
    let jsonl = r#"
{"type": "node", "kind": "applicant", "external_id": "t-00412", "label": "Alice Rivera"}
{"type": "node", "kind": "applicant", "external_id": "t-00977", "label": "Bob Chen"}
{"type": "node", "kind": "school", "external_id": "01M015", "label": "P.S. 15"}
{"type": "node", "kind": "school", "external_id": "02M011", "label": "P.S. 11"}
"#;
    ingest_reader(
        &mut db,
        Cursor::new(jsonl),
        &IngestOptions::new("seed", load_day(1)),
    )
    .unwrap();
    db
}

fn load(
    db: &mut Database,
    jsonl: &str,
    day: u32,
) -> Result<gale_store::HistoryIngestReport, StoreError> {
    ingest_history_reader(
        db,
        Cursor::new(jsonl),
        &HistoryIngestOptions::new("doe:hires-2024.jsonl", load_day(day)),
    )
}

fn event_count(db: &Database) -> i64 {
    db.conn()
        .query_row("SELECT COUNT(*) FROM hist_event", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn loading_alices_history_twice_writes_it_once() {
    let mut db = roster();

    // First load: five events in one new revision.
    let first = load(&mut db, ALICE_AT_PS15, 2).unwrap();
    assert!(first.changed);
    assert_eq!(first.revision, Revision::new(2));
    assert_eq!(first.lines, 5);
    assert_eq!(first.events_created, 5);
    assert_eq!(first.unchanged, 0);
    assert_eq!(event_count(&db), 5);

    // The events read back with their nodes, payloads and provenance.
    let hire = HistEvent::by_external_id(&ext("ev-4"), &db)
        .unwrap()
        .unwrap();
    assert_eq!(hire.kind, HistKind::OfferResponse);
    assert_eq!(hire.occurred_at, ts(2024, 4, 5));
    assert_eq!(hire.teacher, Some(ext("t-00412")));
    assert_eq!(hire.school, Some(ext("01M015")));
    assert_eq!(hire.vacancy.as_deref(), Some("v-88"));
    assert_eq!(hire.outcome.as_deref(), Some("accepted"));
    assert_eq!(hire.source, "doe:hires-2024.jsonl");
    assert_eq!(hire.created_revision, Revision::new(2));
    let opening = HistEvent::by_external_id(&ext("ev-1"), &db)
        .unwrap()
        .unwrap();
    assert_eq!(opening.teacher, None);
    assert_eq!(
        opening.payload,
        Some(json!({"area": "swd-7-12", "seats": 1}))
    );

    // Second load of the same file: nothing new, and no revision allocated,
    // just like `gale ingest`.
    let second = load(&mut db, ALICE_AT_PS15, 3).unwrap();
    assert!(!second.changed);
    assert_eq!(second.revision, Revision::new(2));
    assert_eq!(second.events_created, 0);
    assert_eq!(second.unchanged, 5);
    assert_eq!(event_count(&db), 5);
    assert_eq!(RevisionRecord::latest(&db).unwrap(), Revision::new(2));

    // The same events under another source (a renamed file) are still a no-op.
    let renamed = ingest_history_reader(
        &mut db,
        Cursor::new(ALICE_AT_PS15),
        &HistoryIngestOptions::new("doe:hires-2024-copy.jsonl", load_day(4)),
    )
    .unwrap();
    assert!(!renamed.changed);
    assert_eq!(event_count(&db), 5);
}

#[test]
fn a_file_with_an_unknown_kind_is_rejected_and_nothing_is_written() {
    let mut db = roster();

    // A valid application followed by a `promotion`, which is not a kind.
    let jsonl = r#"
{"external_id":"ev-2","kind":"application","at":"2024-03-09T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88"}
{"external_id":"ev-9","kind":"promotion","at":"2024-09-01T00:00:00Z","teacher":"t-00412","school":"01M015"}
"#;
    let err = load(&mut db, jsonl, 2).unwrap_err();
    match err {
        StoreError::IngestLine { line, message } => {
            assert_eq!(line, 3);
            assert!(message.contains("promotion"), "{message}");
        }
        other => panic!("expected an ingest line error, got {other:?}"),
    }

    // The application on line 2 was rolled back with it, and no revision was made.
    assert_eq!(event_count(&db), 0);
    assert_eq!(RevisionRecord::latest(&db).unwrap(), Revision::new(1));
}

#[test]
fn events_naming_an_unknown_teacher_or_school_are_rejected() {
    let mut db = roster();

    // Carol is not in the graph.
    let unknown_teacher = r#"{"external_id":"ev-2","kind":"application","at":"2024-03-09T00:00:00Z","teacher":"t-carol","school":"01M015"}"#;
    let err = load(&mut db, unknown_teacher, 2).unwrap_err().to_string();
    assert!(err.contains("line 1"), "{err}");
    assert!(err.contains("unknown teacher node `t-carol`"), "{err}");

    // Neither is P.S. 999.
    let unknown_school = r#"{"external_id":"ev-1","kind":"vacancy_open","at":"2024-03-01T00:00:00Z","school":"99M999"}"#;
    let err = load(&mut db, unknown_school, 2).unwrap_err().to_string();
    assert!(err.contains("unknown school node `99M999`"), "{err}");

    // A hire without a teacher, or a vacancy opening with one, breaks the table's rules.
    let hire_without_teacher =
        r#"{"external_id":"ev-6","kind":"hire","at":"2024-04-05T00:00:00Z","school":"01M015"}"#;
    let err = load(&mut db, hire_without_teacher, 2)
        .unwrap_err()
        .to_string();
    assert!(err.contains("`hire` event requires `teacher`"), "{err}");
    let opening_with_teacher = r#"{"external_id":"ev-1","kind":"vacancy_open","at":"2024-03-01T00:00:00Z","teacher":"t-00412","school":"01M015"}"#;
    let err = load(&mut db, opening_with_teacher, 2)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("`vacancy_open` event takes no `teacher`"),
        "{err}"
    );

    assert_eq!(event_count(&db), 0);
}

#[test]
fn a_correction_to_alices_exit_is_a_new_event_and_the_original_is_untouched() {
    let mut db = roster();
    load(&mut db, ALICE_AT_PS15, 2).unwrap();
    let original = HistEvent::by_external_id(&ext("ev-5"), &db)
        .unwrap()
        .unwrap();

    // Editing ev-5 in place is refused: events are immutable.
    let edited = r#"{"external_id":"ev-5","kind":"exit","at":"2026-06-30T00:00:00Z","teacher":"t-00412","school":"01M015","outcome":"excessed","payload":{"by":"school"}}"#;
    let err = load(&mut db, edited, 3).unwrap_err().to_string();
    assert!(
        err.contains("already exists with different content"),
        "{err}"
    );
    assert!(err.contains("supersedes"), "{err}");

    // HR learns Alice was excessed, not leaving, and sends a correction.
    let correction = r#"{"external_id":"ev-5b","kind":"exit","at":"2026-06-30T00:00:00Z","teacher":"t-00412","school":"01M015","outcome":"excessed","payload":{"by":"school","supersedes":"ev-5"}}"#;
    let report = load(&mut db, correction, 3).unwrap();
    assert_eq!(report.events_created, 1);
    assert_eq!(report.corrections, 1);
    assert_eq!(report.revision, Revision::new(3));

    // Both rows exist; the original is exactly as it was.
    let corrected = HistEvent::by_external_id(&ext("ev-5b"), &db)
        .unwrap()
        .unwrap();
    assert_eq!(corrected.supersedes(), Some("ev-5"));
    assert_eq!(corrected.outcome.as_deref(), Some("excessed"));
    assert_eq!(
        HistEvent::by_external_id(&ext("ev-5"), &db)
            .unwrap()
            .unwrap(),
        original
    );
    assert_eq!(original.supersedes(), None);

    // A correction must point at an event the store knows.
    let dangling = r#"{"external_id":"ev-7","kind":"exit","at":"2026-06-30T00:00:00Z","teacher":"t-00977","school":"02M011","payload":{"supersedes":"ev-404"}}"#;
    let err = load(&mut db, dangling, 4).unwrap_err().to_string();
    assert!(err.contains("unknown event `ev-404`"), "{err}");
}

#[test]
fn a_fit_as_of_a_revision_sees_only_the_history_known_then() {
    let mut db = roster();
    load(&mut db, ALICE_AT_PS15, 2).unwrap();

    // Later, a back-dated 2023 transfer of Bob arrives in revision 3.
    let late = r#"{"external_id":"ev-0","kind":"transfer","at":"2023-09-01T00:00:00Z","teacher":"t-00977","school":"02M011"}"#;
    load(&mut db, late, 3).unwrap();

    // As of revision 2, Bob's transfer is unknown however early it happened.
    let at_r2 = HistEvent::list_known_at(ts(2027, 1, 1), Revision::new(2), &db).unwrap();
    let ids: Vec<&str> = at_r2.iter().map(|e| e.external_id.as_str()).collect();
    assert_eq!(ids, ["ev-1", "ev-2", "ev-3", "ev-4", "ev-5"]);

    // As of revision 3 it is known, and sorted first by when it happened.
    let at_r3 = HistEvent::list_known_at(ts(2027, 1, 1), Revision::new(3), &db).unwrap();
    assert_eq!(at_r3.len(), 6);
    assert_eq!(at_r3[0].external_id.as_str(), "ev-0");

    // Valid time cuts too: by April 2, 2024 only the opening, application and offer had happened.
    let spring = HistEvent::list_known_at(ts(2024, 4, 2), Revision::new(3), &db).unwrap();
    let ids: Vec<&str> = spring.iter().map(|e| e.external_id.as_str()).collect();
    assert_eq!(ids, ["ev-0", "ev-1", "ev-2", "ev-3"]);
}

#[test]
fn coverage_counts_each_kind_and_lists_the_missing_ones() {
    let mut db = roster();

    // An empty history covers nothing.
    let empty = HistCoverage::read(&db).unwrap();
    assert_eq!(empty.total, 0);
    assert_eq!(empty.first, None);
    assert_eq!(empty.missing().count(), HistKind::ALL.len());

    load(&mut db, ALICE_AT_PS15, 2).unwrap();
    let coverage = HistCoverage::read(&db).unwrap();
    assert_eq!(coverage.total, 5);
    assert_eq!(coverage.first, Some(ts(2024, 3, 1)));
    assert_eq!(coverage.last, Some(ts(2026, 6, 30)));

    let offers = coverage
        .kinds
        .iter()
        .find(|k| k.kind == HistKind::Offer)
        .unwrap();
    assert_eq!(offers.count, 1);
    assert_eq!(offers.first, Some(ts(2024, 4, 1)));

    // Alice's file has no vacancy close, hire or transfer.
    let missing: Vec<HistKind> = coverage.missing().collect();
    assert_eq!(
        missing,
        [HistKind::VacancyClose, HistKind::Hire, HistKind::Transfer]
    );
}
