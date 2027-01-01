//! The planted scenarios as data: each is a handful of rows that pass the DOE
//! schema, an `expect.json` and a `truth.json` that fit them, written the
//! same way every time. (That `gale match` gets each right answer is
//! `gale-match`'s `tests/scenarios.rs`.)

use std::io::Cursor;

use gale_doe::DoeSchema;
use gale_seed::scenarios::{scenario, ScenarioTruth, EXPECT_FILE, INGEST_FILE, SCENARIOS};
use gale_seed::{SeedError, TRUTH_FILE};
use gale_store::{ingest_reader_with_validator, Database, IngestOptions};

const NAMES: [&str; 7] = [
    "sole-eligible-ranks-last",
    "nobody-licensed",
    "expired-initial-excluded",
    "excessed-priority",
    "omt-window-closed",
    "capacity-two",
    "seniority-tiebreak",
];

#[test]
fn the_seven_planted_scenarios_are_listed_by_name() {
    let names: Vec<&str> = SCENARIOS.iter().map(|s| s.name).collect();
    assert_eq!(names, NAMES);
    assert!(matches!(
        scenario("no-such-thing"),
        Err(SeedError::UnknownScenario(_))
    ));
}

#[test]
fn every_scenario_is_a_handful_of_rows_the_doe_schema_accepts() {
    for s in SCENARIOS {
        let rows = s.rows();
        let count = rows.lines().count();
        // 5 to 20 rows, with two scenarios a row or two over (see their files).
        assert!((5..=22).contains(&count), "{}: {count} rows", s.name);
        assert_eq!(s.summary().rows, count);

        let mut db = Database::open_in_memory().unwrap();
        let at = s.expect().unwrap().as_of;
        let report = ingest_reader_with_validator(
            &mut db,
            Cursor::new(rows),
            &IngestOptions::new("scenario", at),
            &DoeSchema,
        )
        .unwrap_or_else(|e| panic!("{}: {e}", s.name));
        assert_eq!(report.lines, count, "{}", s.name);
    }
}

#[test]
fn every_scenario_writes_its_rows_expect_and_truth_the_same_way_every_time() {
    for s in SCENARIOS {
        let first = s.render().unwrap_or_else(|e| panic!("{e}"));
        let again = s.render().unwrap();
        assert_eq!(first, again, "{}", s.name);
        let names: Vec<&str> = first.files.keys().copied().collect();
        assert_eq!(names, [EXPECT_FILE, INGEST_FILE, TRUTH_FILE]);

        // On disk, byte for byte.
        let dir = tempfile::tempdir().unwrap();
        first.write_to(dir.path()).unwrap();
        for (name, body) in &first.files {
            let written = std::fs::read_to_string(dir.path().join(name)).unwrap();
            assert_eq!(&written, body, "{}/{name}", s.name);
        }
    }
}

#[test]
fn every_truth_json_names_its_scenario_and_ranks_everyone_it_declares() {
    for s in SCENARIOS {
        let files = s.render().unwrap();
        let truth: ScenarioTruth = serde_json::from_str(&files.files[TRUTH_FILE]).unwrap();
        assert_eq!(truth.version, 1);
        assert_eq!(truth.scenario, s.name);
        assert_eq!(truth.outside_option, 0.0);
        assert_eq!(truth, s.truth().unwrap(), "{}", s.name);

        // Every applicant and every vacancy in the rows has a list.
        let expect = s.expect().unwrap();
        let applicants = expect.matched.len() + expect.unmatched.len();
        assert_eq!(truth.teacher_prefs.len(), applicants, "{}", s.name);
        assert!(!truth.school_prefs.is_empty(), "{}", s.name);
    }
}
