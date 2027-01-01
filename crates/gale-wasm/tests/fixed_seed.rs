//! Native reference tests pinning fixed-seed simulation output so the browser
//! WASM build can be checked against the exact same numbers.

use gale_engine::{
    deferred_acceptance_with_trace, diff, is_stable, ApplicantId, EmployerId, Instance, Proposer,
};
use gale_wasm::{simulate, simulate_json, ProposerSide, SimParams, SimResult};

#[test]
fn fixed_seed_1000_applicants_round_trips_through_json_deterministically() {
    // Fixed seed 7, 1,000 applicants, default NYC shortage shares.
    let params = SimParams {
        applicants: 1_000,
        seed: 7,
        ..SimParams::default()
    };

    let native = simulate(&params).unwrap();
    let json_in = serde_json::to_string(&params).unwrap();
    let json_out = simulate_json(&json_in).unwrap();
    let via_json: SimResult = serde_json::from_str(&json_out).unwrap();

    assert_eq!(native, via_json);
    assert_eq!(native.summary.applicants, 1_000);
    assert_eq!(native.summary.blocking_pairs, 0);
    assert_eq!(native.summary.proposer, ProposerSide::Applicants);

    // Same seed on every platform (x86_64 and wasm32) produces identical counts.
    assert_eq!(native.summary.schools, 267);
    assert_eq!(native.summary.vacancies, 536);
    assert_eq!(native.summary.total_seats, 801);
    assert_eq!(native.summary.filled_seats, 667);
    assert_eq!(native.summary.matched_applicants, 667);
    assert_eq!(native.summary.unmatched_applicants, 333);
    assert_eq!(native.summary.eligible_for_nothing, 179);
    assert_eq!(native.summary.proposer_diff_count, 5);
}

#[test]
fn four_by_three_site_walkthrough_matches_gale_engine_for_both_proposers() {
    // The 4x3 example featured on the site's "How it works" page:
    // Alice, Bob, Carol, Dave applying to P.S. 11 (2 seats), P.S. 42 (1), P.S. 84 (1).
    let alice = ApplicantId::new(0);
    let bob = ApplicantId::new(1);
    let carol = ApplicantId::new(2);
    let dave = ApplicantId::new(3);
    let ps11 = EmployerId::new(0);
    let ps42 = EmployerId::new(1);
    let ps84 = EmployerId::new(2);

    let instance = Instance {
        applicants: 4,
        employers: 3,
        applicant_prefs: vec![
            vec![ps42, ps84, ps11], // Alice
            vec![ps42, ps11, ps84], // Bob
            vec![ps84, ps11, ps42], // Carol
            vec![ps11, ps84, ps42], // Dave
        ],
        employer_prefs: vec![
            vec![bob, carol, alice, dave], // P.S. 11 (cap 2)
            vec![carol, bob, alice, dave], // P.S. 42 (cap 1)
            vec![dave, alice, bob, carol], // P.S. 84 (cap 1)
        ],
        capacity: vec![2, 1, 1],
    };

    // Applicant-proposing resolves in 3 rounds with a displacement at P.S. 84.
    let app = deferred_acceptance_with_trace(&instance, Proposer::Applicants).unwrap();
    assert_eq!(is_stable(&instance, &app), Ok(()));
    assert_eq!(app.rounds().len(), 3);
    assert_eq!(app.employer_of(alice), Some(ps84));
    assert_eq!(app.employer_of(bob), Some(ps42));
    assert_eq!(app.employer_of(carol), Some(ps11));
    assert_eq!(app.employer_of(dave), Some(ps11));

    // School-proposing resolves in 3 rounds and swaps Alice and Dave.
    let emp = deferred_acceptance_with_trace(&instance, Proposer::Employers).unwrap();
    assert_eq!(is_stable(&instance, &emp), Ok(()));
    assert_eq!(emp.rounds().len(), 3);
    assert_eq!(emp.employer_of(alice), Some(ps11));
    assert_eq!(emp.employer_of(bob), Some(ps42));
    assert_eq!(emp.employer_of(carol), Some(ps11));
    assert_eq!(emp.employer_of(dave), Some(ps84));

    let delta = diff(&app, &emp).unwrap();
    assert_eq!(delta.moved.len(), 2);
    assert!(delta.gained.is_empty());
    assert!(delta.lost.is_empty());
}
