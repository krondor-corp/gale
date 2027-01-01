//! Simulation runs on the Brooklyn fixture (see `crate::fixtures`).

use std::collections::HashMap;

use gale_semantic::HashEmbedder;
use gale_store::{GraphSnapshot, SimDraw, SimMatching, SimResult, SimRun};

use super::*;
use crate::fixtures;

fn policy(text: &str) -> SimPolicyFile {
    SimPolicyFile::from_toml(text).unwrap()
}

/// The HTS incentive against the default, 20 draws, seed 7, saved.
fn hts_incentive() -> SimRequest {
    SimRequest {
        as_of: AsOf::Latest,
        policy: policy("name = \"hts-incentive\"\n[sim]\nhts_bonus = 1.5\n"),
        baseline: Some(policy("name = \"default\"\n")),
        seed: 7,
        draws: 20,
        jobs: 1,
        welfare_weights: WelfareWeights::default(),
        keep_draws: false,
        save: true,
    }
}

fn run(store: &mut SemanticStore, request: &SimRequest) -> Result<SimOutcome, MatchError> {
    run_sim(store, &HashEmbedder::default(), request, fixtures::june(2))
}

// ---------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------

#[test]
fn the_brooklyn_world_has_a_row_per_applicant_and_a_column_per_vacancy() {
    let store = fixtures::store();
    let snapshot = GraphSnapshot::at(None, store.db()).unwrap();
    let market = Market::from_snapshot(&snapshot);
    let signals = Signals::new(&market, &snapshot.index(), HashMap::new());
    let request = hts_incentive();

    let world = world_of(
        &market,
        &signals,
        &request.policy.matching,
        1.0,
        fixtures::june(1).date_naive(),
    );
    assert_eq!(world.validate(), Ok(()));

    let teacher = |id: &str| world.teachers.iter().position(|t| t == id).unwrap();
    let vacancy = |id: &str| world.schools.iter().position(|v| v == id).unwrap();
    let schools_of = |id: &str| -> Vec<&str> {
        let mut listed: Vec<&str> = world.features.pairs[teacher(id)]
            .iter()
            .map(|p| world.schools[p.school].as_str())
            .collect();
        listed.sort();
        listed
    };

    // Alice and Bob may take either math seat, Dan the ESOL class; Carol,
    // whose fingerprints are pending, nothing.
    assert_eq!(
        schools_of("app:alice"),
        ["vac:15K011:001", "vac:24Q042:001"]
    );
    assert_eq!(schools_of("app:bob"), ["vac:15K011:001", "vac:24Q042:001"]);
    assert_eq!(schools_of("app:dan"), ["vac:15K011:002"]);
    assert!(schools_of("app:carol").is_empty());

    // The ESOL class has two seats; P.S. 11's vacancies are hard to staff.
    assert_eq!(world.seats[vacancy("vac:15K011:002")], 2);
    assert!(world.is_hard_to_staff(vacancy("vac:15K011:001")));
    assert!(!world.is_hard_to_staff(vacancy("vac:24Q042:001")));
    assert!(world.features.teachers[teacher("app:bob")].excessed);
    assert!(!world.features.teachers[teacher("app:alice")].excessed);
}

// ---------------------------------------------------------------------------
// Run, show, replay
// ---------------------------------------------------------------------------

#[test]
fn a_saved_run_shows_exactly_what_it_reported_and_replays_bit_for_bit() {
    let mut store = fixtures::store();

    let outcome = run(&mut store, &hts_incentive()).unwrap();
    let report = outcome.report;
    let id = report.run.expect("the run was saved");

    assert_eq!(report.policy.name, "hts-incentive");
    assert_eq!(report.baseline.as_ref().unwrap().policy.name, "default");
    assert_eq!((report.teachers, report.vacancies, report.seats), (4, 3, 4));
    assert_eq!(report.key.seed, 7);
    assert_eq!(report.key.draws, 20);
    // Carol is eligible for nothing, so at most three of four are placed.
    assert!(report.summary.applicant_opt.placed_pct.mean <= 75.0);
    // Deferred acceptance is stable in every draw; welfare-max is reported.
    assert_eq!(report.summary.applicant_opt.blocking_pairs.hi, 0.0);
    assert_eq!(report.summary.school_opt.blocking_pairs.hi, 0.0);
    assert!(report.summary.welfare_max.is_some());

    assert_eq!(show_sim(&store, id).unwrap(), report);

    let (replayed, check) = replay_sim(&store, &HashEmbedder::default(), id, 4).unwrap();
    assert_eq!(replayed, report);
    // Three matchings × seven metrics, for the policy, baseline and delta.
    assert_eq!(check.results, 63);
    assert_eq!(check.draws, 0);
}

#[test]
fn one_job_and_eight_jobs_store_the_same_results() {
    let mut store = fixtures::store();
    let one = run(&mut store, &hts_incentive()).unwrap().report;
    let eight = run(
        &mut store,
        &SimRequest {
            jobs: 8,
            ..hts_incentive()
        },
    )
    .unwrap()
    .report;

    let stored = |r: &SimReport| SimResult::list_for_run(r.run.unwrap(), store.db()).unwrap();
    let values = |r: &SimReport| -> Vec<(String, u64, Option<u64>, Option<u64>)> {
        stored(r)
            .into_iter()
            .map(|x| {
                (
                    format!("{} {}", x.matching, x.metric),
                    x.mean.to_bits(),
                    x.lo.map(f64::to_bits),
                    x.hi.map(f64::to_bits),
                )
            })
            .collect()
    };
    assert_eq!(values(&one), values(&eight));
    // The same policy file is stored once.
    assert_eq!(one.policy.id, eight.policy.id);
}

#[test]
fn kept_draws_store_every_matching_of_every_draw_and_replay_checks_them() {
    let mut store = fixtures::store();
    let request = SimRequest {
        keep_draws: true,
        draws: 5,
        ..hts_incentive()
    };

    let id = run(&mut store, &request).unwrap().report.run.unwrap();

    let draws = SimDraw::list_for_run(id, store.db()).unwrap();
    assert_eq!(draws.len(), 5 * 3);
    assert_eq!(draws[2].matching, SimMatching::WelfareMax);
    // Four teachers, four bytes each.
    assert!(draws.iter().all(|d| d.assignments.len() == 16));
    let (_, check) = replay_sim(&store, &HashEmbedder::default(), id, 2).unwrap();
    assert_eq!(check.draws, 15);
}

#[test]
fn an_unsaved_run_stores_nothing() {
    let mut store = fixtures::store();
    let report = run(
        &mut store,
        &SimRequest {
            save: false,
            ..hts_incentive()
        },
    )
    .unwrap()
    .report;

    assert_eq!(report.run, None);
    assert_eq!(report.policy.id, None);
    assert!(SimRun::list(store.db()).unwrap().is_empty());
}

#[test]
fn heavier_school_weight_changes_welfare_but_not_who_deferred_acceptance_places() {
    let mut store = fixtures::store();
    let even = run(&mut store, &hts_incentive()).unwrap().report;
    let schools = run(
        &mut store,
        &SimRequest {
            welfare_weights: WelfareWeights {
                applicant: 1.0,
                school: 3.0,
            },
            ..hts_incentive()
        },
    )
    .unwrap()
    .report;

    assert_eq!(
        even.summary.applicant_opt.placed_pct,
        schools.summary.applicant_opt.placed_pct
    );
    assert_ne!(
        even.summary.applicant_opt.welfare_normalized,
        schools.summary.applicant_opt.welfare_normalized
    );
    let shown = show_sim(&store, schools.run.unwrap()).unwrap();
    assert_eq!(shown.key.welfare_weights.school, 3.0);
}

// ---------------------------------------------------------------------------
// What a run refuses
// ---------------------------------------------------------------------------

#[test]
fn a_baseline_that_scores_pairs_differently_is_refused() {
    let mut store = fixtures::store();
    let request = SimRequest {
        baseline: Some(policy("name = \"far\"\n[applicant]\ndistance_km = -1.0\n")),
        ..hts_incentive()
    };

    let err = run(&mut store, &request).unwrap_err();
    assert!(matches!(err, MatchError::SimWorldsDiffer { ref baseline, .. } if baseline == "far"));
}

#[test]
fn a_tampered_result_fails_the_replay_and_says_which() {
    let mut store = fixtures::store();
    let id = run(&mut store, &hts_incentive())
        .unwrap()
        .report
        .run
        .unwrap();
    store
        .db()
        .conn()
        .execute(
            "UPDATE sim_result SET mean = mean + 1 WHERE run_id = ?1 AND metric = 'placed_pct' \
             AND matching = 'school_opt'",
            [id.as_i64()],
        )
        .unwrap();

    let err = replay_sim(&store, &HashEmbedder::default(), id, 1).unwrap_err();
    let MatchError::ReplayMismatch { differences, .. } = err else {
        panic!("expected a mismatch, got {err}");
    };
    assert_eq!(differences.len(), 1);
    assert!(differences[0].starts_with("school_opt placed_pct"));
}

#[test]
fn a_run_whose_world_the_graph_no_longer_gives_cannot_be_replayed() {
    let mut store = fixtures::store();
    let id = run(&mut store, &hts_incentive())
        .unwrap()
        .report
        .run
        .unwrap();
    // The graph is append-only, so stand in for a changed world by changing
    // the hash the run stored.
    store
        .db()
        .conn()
        .execute(
            "UPDATE sim_run SET world_hash = 'deadbeefdeadbeef' WHERE id = ?1",
            [id.as_i64()],
        )
        .unwrap();

    assert!(matches!(
        replay_sim(&store, &HashEmbedder::default(), id, 1),
        Err(MatchError::SimWorldChanged { .. })
    ));
}

#[test]
fn a_run_that_does_not_exist_is_not_found() {
    let store = fixtures::store();
    assert!(matches!(
        show_sim(&store, SimRunId::new(41)),
        Err(MatchError::SimRunNotFound(_))
    ));
}
