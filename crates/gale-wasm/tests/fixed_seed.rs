//! Native reference tests: the fixed-seed numbers the WebAssembly build must
//! reproduce, and the 4×3 example the site's walkthrough animates.

use gale_engine::{
    deferred_acceptance_with_trace, diff, is_stable, ApplicantId, EmployerId, Instance, Proposer,
};
use gale_wasm::{simulate, simulate_json, SimParams};
use serde_json::Value;

/// Params and expected summary shared with `site/scripts/check-wasm.mjs`, which
/// runs the same world through the WebAssembly build in Node.
const FIXTURE: &str = include_str!("fixed_seed.json");

#[test]
fn seed_7_with_1000_applicants_matches_the_fixture_the_wasm_check_uses() {
    // Given the 1,000-applicant world with seed 7, default shares and policies
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let params: SimParams = serde_json::from_value(fixture["params"].clone()).unwrap();

    // When it runs natively
    let result = simulate(&params).unwrap();

    // Then every pinned summary number matches, field by field
    let summary = serde_json::to_value(&result.summary).unwrap();
    for (field, expected) in fixture["summary"].as_object().unwrap() {
        assert_eq!(&summary[field], expected, "summary.{field}");
    }
    assert_eq!(result.assignments.len(), 1_000);
}

#[test]
fn the_json_boundary_returns_exactly_what_the_native_call_does() {
    // Given the fixture params as the JSON string the browser sends
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let params_json = fixture["params"].to_string();
    let params: SimParams = serde_json::from_str(&params_json).unwrap();

    // When it goes through `simulate_json`, as `simulate` in wasm does
    let via_json = simulate_json(&params_json).unwrap();

    // Then the bytes are the native result's, serialized
    let native = serde_json::to_string(&simulate(&params).unwrap()).unwrap();
    assert_eq!(via_json, native);
}

#[test]
fn an_empty_or_null_request_runs_the_defaults() {
    let defaults = serde_json::to_string(&simulate(&SimParams::default()).unwrap()).unwrap();
    assert_eq!(simulate_json("").unwrap(), defaults);
    assert_eq!(simulate_json("null").unwrap(), defaults);
    assert_eq!(simulate_json("{}").unwrap(), defaults);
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
