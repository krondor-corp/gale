//! Story-based integration tests for the simulation tables.
//!
//! Actors: the "hts-bonus" policy (a 1.5 bonus for hard-to-staff schools)
//! and the "status-quo" baseline, run against Alice, Bob and P.S. 11.

use std::io::Cursor;

use chrono::{DateTime, TimeZone, Utc};
use serde_json::json;

use gale_store::{
    ingest_reader, Database, IngestOptions, NewSimResult, NewSimRun, Revision, SimDraw,
    SimMatching, SimPolicy, SimPolicyId, SimResult, SimRun, SimRunId, SimRunKind, StoreError,
};

const HTS_BONUS: &str = "name = \"hts-bonus\"\n\n[delta]\nhts_bonus = 1.5\n";
const STATUS_QUO: &str = "name = \"status-quo\"\n";

fn ts(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 4, 1, hour, 0, 0).unwrap()
}

/// A store holding Alice, Bob and P.S. 11 at revision 1.
fn roster() -> Database {
    let mut db = Database::open_in_memory().unwrap();
    let jsonl = r#"
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "applicant", "external_id": "bob", "label": "Bob Chen"}
{"type": "node", "kind": "employer", "external_id": "ps-11", "label": "P.S. 11"}
"#;
    ingest_reader(
        &mut db,
        Cursor::new(jsonl),
        &IngestOptions::new("seed", ts(9)),
    )
    .unwrap();
    db
}

fn hts_bonus_run(policy: &SimPolicy, baseline: &SimPolicy) -> NewSimRun {
    NewSimRun {
        kind: SimRunKind::Run,
        policy_id: policy.id,
        baseline_policy_id: Some(baseline.id),
        as_of: ts(9),
        as_of_revision: Revision::new(1),
        seed: u64::MAX - 6,
        draws: 200,
        params: json!({"draws": 200, "keep_draws": true}),
        world_hash: "c0ffee".to_string(),
        engine_version: "0.1.0".to_string(),
        created_at: ts(10),
    }
}

fn is_check_failure(err: impl std::fmt::Display) -> bool {
    err.to_string().contains("CHECK constraint failed")
}

#[test]
fn storing_the_hts_bonus_policy_twice_returns_the_same_policy() {
    let db = roster();

    // The analyst stores the HTS bonus policy after the roster was ingested.
    let first = SimPolicy::insert("hts-bonus", HTS_BONUS, &db).unwrap();
    assert_eq!(first.name, "hts-bonus");
    assert_eq!(first.toml, HTS_BONUS);
    assert_eq!(first.sha256.len(), 64);
    assert_eq!(first.created_revision, Revision::new(1));

    // Storing the same TOML again, even under another name, is a no-op.
    let again = SimPolicy::insert("hts-bonus-copy", HTS_BONUS, &db).unwrap();
    assert_eq!(again, first);

    // A different policy gets its own row.
    let baseline = SimPolicy::insert("status-quo", STATUS_QUO, &db).unwrap();
    assert_ne!(baseline.id, first.id);
    assert_ne!(baseline.sha256, first.sha256);

    // Both read back by id and in a listing.
    assert_eq!(SimPolicy::get(first.id, &db).unwrap(), Some(first.clone()));
    assert_eq!(SimPolicy::list(&db).unwrap(), vec![first, baseline]);
}

#[test]
fn an_hts_bonus_run_and_its_results_and_draws_round_trip() {
    let mut db = roster();
    let policy = SimPolicy::insert("hts-bonus", HTS_BONUS, &db).unwrap();
    let baseline = SimPolicy::insert("status-quo", STATUS_QUO, &db).unwrap();

    // The run, as of the roster, is stored and read back unchanged.
    let run = SimRun::insert(hts_bonus_run(&policy, &baseline), &db).unwrap();
    assert_eq!(SimRun::get(run.id, &db).unwrap(), Some(run.clone()));
    assert_eq!(SimRun::list(&db).unwrap(), vec![run.clone()]);
    assert_eq!(run.seed, u64::MAX - 6);
    assert_eq!(run.as_of, ts(9));
    assert_eq!(run.as_of_revision, Revision::new(1));
    assert_eq!(run.created_at, ts(10));

    // Its fill rate under both stable matchings, overall and in the Bronx.
    let results = SimResult::insert(
        run.id,
        &[
            NewSimResult {
                matching: SimMatching::ApplicantOpt,
                metric: "fill_rate".to_string(),
                grp: None,
                mean: 0.91,
                lo: Some(0.88),
                hi: Some(0.94),
            },
            NewSimResult {
                matching: SimMatching::SchoolOpt,
                metric: "fill_rate".to_string(),
                grp: Some("borough=Bronx".to_string()),
                mean: 0.83,
                lo: None,
                hi: None,
            },
        ],
        &mut db,
    )
    .unwrap();
    assert_eq!(SimResult::list_for_run(run.id, &db).unwrap(), results);

    // With --keep-draws, draw 0's welfare-max assignments are kept as a BLOB.
    let draw = SimDraw::insert(run.id, 0, SimMatching::WelfareMax, &[1, 0, 255], &db).unwrap();
    assert_eq!(SimDraw::list_for_run(run.id, &db).unwrap(), vec![draw]);

    // The same draw and matching cannot be kept twice.
    assert!(SimDraw::insert(run.id, 0, SimMatching::WelfareMax, &[2], &db).is_err());
}

#[test]
fn a_run_without_a_baseline_and_a_missing_run_read_back_as_expected() {
    let db = roster();
    let policy = SimPolicy::insert("status-quo", STATUS_QUO, &db).unwrap();

    // A backtest with no baseline policy.
    let mut backtest = hts_bonus_run(&policy, &policy);
    backtest.kind = SimRunKind::Backtest;
    backtest.baseline_policy_id = None;
    let run = SimRun::insert(backtest, &db).unwrap();
    let stored = SimRun::get(run.id, &db).unwrap().unwrap();
    assert_eq!(stored.kind, SimRunKind::Backtest);
    assert_eq!(stored.baseline_policy_id, None);

    // A run id nobody stored reads back as nothing.
    assert_eq!(SimRun::get(SimRunId::new(99), &db).unwrap(), None);
}

#[test]
fn a_run_of_an_unknown_policy_is_rejected() {
    let db = roster();
    let policy = SimPolicy::insert("hts-bonus", HTS_BONUS, &db).unwrap();
    let mut run = hts_bonus_run(&policy, &policy);
    run.policy_id = SimPolicyId::new(42);
    assert!(matches!(
        SimRun::insert(run, &db),
        Err(StoreError::Sqlite(_))
    ));
}

#[test]
fn a_bad_kind_or_matching_is_rejected_by_check() {
    let db = roster();
    let policy = SimPolicy::insert("hts-bonus", HTS_BONUS, &db).unwrap();
    let run = SimRun::insert(hts_bonus_run(&policy, &policy), &db).unwrap();

    // A run of kind "lottery" is not a run, sweep or backtest.
    let bad_kind = db.conn().execute(
        "INSERT INTO sim_run (kind, policy_id, as_of, as_of_revision, seed, draws,
                              params_json, world_hash, engine_version, created_at)
         VALUES ('lottery', ?1, '2026-04-01T09:00:00.000000000Z', 1, 7, 1, '{}', 'h', 'v',
                 '2026-04-01T10:00:00.000000000Z')",
        [policy.id.as_i64()],
    );
    assert!(is_check_failure(bad_kind.unwrap_err()));

    // A result for a "random_serial" matching is not one of the three matchings.
    let bad_result = db.conn().execute(
        "INSERT INTO sim_result (run_id, matching, metric, mean)
         VALUES (?1, 'random_serial', 'fill_rate', 0.5)",
        [run.id.as_i64()],
    );
    assert!(is_check_failure(bad_result.unwrap_err()));

    // Nor may a kept draw use one.
    let bad_draw = db.conn().execute(
        "INSERT INTO sim_draw (run_id, draw, matching, assignments)
         VALUES (?1, 0, 'random_serial', x'00')",
        [run.id.as_i64()],
    );
    assert!(is_check_failure(bad_draw.unwrap_err()));
}
