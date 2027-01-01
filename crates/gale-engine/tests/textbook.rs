//! Textbook scenarios for many-to-one deferred acceptance, stability checks,
//! round stats, trace replay, and matching diffs.

use gale_engine::{
    deferred_acceptance, deferred_acceptance_with_trace, diff, is_stable, ApplicantId,
    ChangedMatch, EmployerId, Instance, Matching, MovedMatch, Proposer, RejectionReason,
    RoundStats, TraceEvent,
};

const ALICE: ApplicantId = ApplicantId::new(0);
const BOB: ApplicantId = ApplicantId::new(1);
const CAROL: ApplicantId = ApplicantId::new(2);
const DAVE: ApplicantId = ApplicantId::new(3);
const EVE: ApplicantId = ApplicantId::new(4);

const PS_11: EmployerId = EmployerId::new(0);
const PS_42: EmployerId = EmployerId::new(1);
const PS_99: EmployerId = EmployerId::new(2);

/// Replays a recorded trace into the final applicant assignments to verify
/// that `explain` has enough information to reconstruct the run.
fn replay_trace(applicants: usize, events: &[TraceEvent]) -> Vec<Option<EmployerId>> {
    let mut assignments = vec![None; applicants];
    for event in events {
        match *event {
            TraceEvent::Proposed { .. } => {}
            TraceEvent::TentativelyAccepted {
                applicant,
                employer,
                ..
            } => {
                assignments[applicant.index()] = Some(employer);
            }
            TraceEvent::Rejected {
                applicant,
                employer,
                reason: RejectionReason::Displaced,
                ..
            } => {
                assert_eq!(assignments[applicant.index()], Some(employer));
                assignments[applicant.index()] = None;
            }
            TraceEvent::Rejected { .. } => {}
        }
    }
    assignments
}

#[test]
fn alice_and_bob_flip_schools_when_the_proposing_side_flips() {
    // Classic 2x2 Gale-Shapley conflict:
    // Applicants prefer opposite schools from what the schools prefer.
    //   Alice: P.S. 11 > P.S. 42    P.S. 11: Bob > Alice
    //   Bob:   P.S. 42 > P.S. 11    P.S. 42: Alice > Bob
    let instance = Instance {
        applicants: 2,
        employers: 2,
        applicant_prefs: vec![vec![PS_11, PS_42], vec![PS_42, PS_11]],
        employer_prefs: vec![vec![BOB, ALICE], vec![ALICE, BOB]],
        capacity: vec![1, 1],
    };

    // Applicant-proposing: both get their first choice in 1 round with 0 rejections.
    let app_opt = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
    assert_eq!(app_opt.proposer(), Some(Proposer::Applicants));
    assert_eq!(app_opt.employer_of(ALICE), Some(PS_11));
    assert_eq!(app_opt.employer_of(BOB), Some(PS_42));
    assert!(app_opt.unmatched_applicants().is_empty());
    assert_eq!(app_opt.unfilled_seats(), &[0, 0]);
    assert_eq!(
        app_opt.rounds(),
        &[RoundStats {
            round: 1,
            proposals: 2,
            rejections: 0,
        }]
    );
    assert_eq!(is_stable(&instance, &app_opt), Ok(()));

    // Employer-proposing: both schools get their first choice in 1 round.
    let emp_opt = deferred_acceptance(&instance, Proposer::Employers).unwrap();
    assert_eq!(emp_opt.proposer(), Some(Proposer::Employers));
    assert_eq!(emp_opt.employer_of(ALICE), Some(PS_42));
    assert_eq!(emp_opt.employer_of(BOB), Some(PS_11));
    assert_eq!(is_stable(&instance, &emp_opt), Ok(()));

    // Diff shows both teachers moved and nobody gained or lost a seat.
    let delta = diff(&app_opt, &emp_opt).unwrap();
    assert!(delta.gained.is_empty());
    assert!(delta.lost.is_empty());
    assert_eq!(delta.unchanged, 0);
    assert_eq!(
        delta.moved,
        vec![
            MovedMatch {
                applicant: ALICE,
                from: PS_11,
                to: PS_42,
            },
            MovedMatch {
                applicant: BOB,
                from: PS_42,
                to: PS_11,
            },
        ]
    );
}

#[test]
fn three_by_three_displacement_chain_resolves_across_multiple_rounds() {
    // Classic 3x3 instance with multi-round bumps:
    //   Alice: P.S. 11 > P.S. 42 > P.S. 99    P.S. 11: Bob   > Alice > Carol
    //   Bob:   P.S. 42 > P.S. 11 > P.S. 99    P.S. 42: Carol > Bob   > Alice
    //   Carol: P.S. 11 > P.S. 42 > P.S. 99    P.S. 99: Alice > Bob   > Carol
    //
    // Applicant-proposing:
    //   R1: Alice->11 (held), Bob->42 (held), Carol->11 (rejected by 11, Alice > Carol)
    //   R2: Carol->42 (displaces Bob, Carol > Bob)
    //   R3: Bob->11 (displaces Alice, Bob > Alice)
    //   R4: Alice->42 (rejected by 42, Carol > Alice)
    //   R5: Alice->99 (held)
    //   Final: Alice=99, Bob=11, Carol=42 (unique stable matching!).
    let instance = Instance {
        applicants: 3,
        employers: 3,
        applicant_prefs: vec![
            vec![PS_11, PS_42, PS_99],
            vec![PS_42, PS_11, PS_99],
            vec![PS_11, PS_42, PS_99],
        ],
        employer_prefs: vec![
            vec![BOB, ALICE, CAROL],
            vec![CAROL, BOB, ALICE],
            vec![ALICE, BOB, CAROL],
        ],
        capacity: vec![1, 1, 1],
    };

    let app_opt = deferred_acceptance_with_trace(&instance, Proposer::Applicants).unwrap();
    assert_eq!(app_opt.employer_of(ALICE), Some(PS_99));
    assert_eq!(app_opt.employer_of(BOB), Some(PS_11));
    assert_eq!(app_opt.employer_of(CAROL), Some(PS_42));
    assert_eq!(app_opt.rounds().len(), 5);
    assert_eq!(
        app_opt.rounds(),
        &[
            RoundStats {
                round: 1,
                proposals: 3,
                rejections: 1,
            },
            RoundStats {
                round: 2,
                proposals: 1,
                rejections: 1,
            },
            RoundStats {
                round: 3,
                proposals: 1,
                rejections: 1,
            },
            RoundStats {
                round: 4,
                proposals: 1,
                rejections: 1,
            },
            RoundStats {
                round: 5,
                proposals: 1,
                rejections: 0,
            },
        ]
    );
    assert_eq!(is_stable(&instance, &app_opt), Ok(()));

    // Replaying the trace yields the exact same matching.
    let replayed = replay_trace(instance.applicants, app_opt.trace().unwrap());
    assert_eq!(replayed, app_opt.applicant_assignments());

    // Employer-proposing reaches the same unique stable matching in 1 round!
    let emp_opt = deferred_acceptance_with_trace(&instance, Proposer::Employers).unwrap();
    assert_eq!(
        emp_opt.applicant_assignments(),
        app_opt.applicant_assignments()
    );
    assert_eq!(emp_opt.rounds().len(), 1);
    assert_eq!(is_stable(&instance, &emp_opt), Ok(()));
    assert_eq!(
        replay_trace(instance.applicants, emp_opt.trace().unwrap()),
        emp_opt.applicant_assignments()
    );
}

#[test]
fn many_to_one_hospitals_residents_with_capacities_and_rural_hospitals() {
    // Five teachers (Alice, Bob, Carol, Dave, Eve) and three schools:
    //   P.S. 11 (cap 2): ranks Dave > Carol > Bob > Alice
    //   P.S. 42 (cap 2): ranks Alice > Bob > Carol > Dave
    //   P.S. 99 (cap 2): ranks Eve > Alice (rural school — will stay under-subscribed)
    //
    // Teacher preferences:
    //   Alice: P.S. 11 > P.S. 42
    //   Bob:   P.S. 11 > P.S. 42
    //   Carol: P.S. 42 > P.S. 11
    //   Dave:  P.S. 42 > P.S. 11
    //   Eve:   P.S. 99
    let instance = Instance {
        applicants: 5,
        employers: 3,
        applicant_prefs: vec![
            vec![PS_11, PS_42],
            vec![PS_11, PS_42],
            vec![PS_42, PS_11],
            vec![PS_42, PS_11],
            vec![PS_99],
        ],
        employer_prefs: vec![
            vec![DAVE, CAROL, BOB, ALICE],
            vec![ALICE, BOB, CAROL, DAVE],
            vec![EVE, ALICE],
        ],
        capacity: vec![2, 2, 2],
    };

    let app_opt = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
    let emp_opt = deferred_acceptance(&instance, Proposer::Employers).unwrap();

    assert_eq!(is_stable(&instance, &app_opt), Ok(()));
    assert_eq!(is_stable(&instance, &emp_opt), Ok(()));

    // Applicant-proposing: Alice & Bob get P.S. 11, Carol & Dave get P.S. 42, Eve gets P.S. 99.
    assert_eq!(app_opt.applicants_of(PS_11), &[ALICE, BOB]);
    assert_eq!(app_opt.applicants_of(PS_42), &[CAROL, DAVE]);
    assert_eq!(app_opt.applicants_of(PS_99), &[EVE]);

    // Employer-proposing: P.S. 11 gets Carol & Dave, P.S. 42 gets Alice & Bob.
    assert_eq!(emp_opt.applicants_of(PS_11), &[CAROL, DAVE]);
    assert_eq!(emp_opt.applicants_of(PS_42), &[ALICE, BOB]);

    // Rural Hospitals Theorem: under-subscribed P.S. 99 fills 1 of 2 seats with
    // the exact same teacher (Eve) in both matchings!
    assert_eq!(app_opt.unfilled_seats(), &[0, 0, 1]);
    assert_eq!(emp_opt.unfilled_seats(), &[0, 0, 1]);
    assert_eq!(app_opt.total_unfilled_seats(), 1);
    assert_eq!(app_opt.applicants_of(PS_99), emp_opt.applicants_of(PS_99));
    assert_eq!(app_opt.matched_count(), 5);
    assert_eq!(emp_opt.matched_count(), 5);
}

#[test]
fn asymmetric_acceptability_and_zero_capacity_leave_teachers_unmatched() {
    // Alice wants P.S. 11 (cap 0) then P.S. 42, but P.S. 42 does not list Alice.
    // Bob wants P.S. 42, and P.S. 42 lists Bob (cap 2).
    // Carol lists no schools at all, even though P.S. 42 lists Carol first.
    let instance = Instance {
        applicants: 3,
        employers: 2,
        applicant_prefs: vec![vec![PS_11, PS_42], vec![PS_42], vec![]],
        employer_prefs: vec![vec![ALICE], vec![CAROL, BOB]],
        capacity: vec![0, 2],
    };

    for proposer in [Proposer::Applicants, Proposer::Employers] {
        let m = deferred_acceptance_with_trace(&instance, proposer).unwrap();
        assert_eq!(m.employer_of(ALICE), None);
        assert_eq!(m.employer_of(BOB), Some(PS_42));
        assert_eq!(m.employer_of(CAROL), None);
        assert_eq!(m.unmatched_applicants(), &[ALICE, CAROL]);
        assert_eq!(m.unfilled_seats(), &[0, 1]);
        assert_eq!(m.unfilled_seats_of(PS_11), 0);
        assert_eq!(m.unfilled_seats_of(PS_42), 1);
        assert_eq!(is_stable(&instance, &m), Ok(()));
        assert_eq!(
            replay_trace(instance.applicants, m.trace().unwrap()),
            m.applicant_assignments()
        );
    }
}

#[test]
fn empty_and_single_sided_instances_produce_valid_empty_matchings() {
    let empty = Instance {
        applicants: 0,
        employers: 0,
        applicant_prefs: vec![],
        employer_prefs: vec![],
        capacity: vec![],
    };
    for proposer in [Proposer::Applicants, Proposer::Employers] {
        let m = deferred_acceptance(&empty, proposer).unwrap();
        assert_eq!(m.matched_count(), 0);
        assert!(m.rounds().is_empty());
        assert_eq!(is_stable(&empty, &m), Ok(()));
    }

    let schools_only = Instance {
        applicants: 0,
        employers: 2,
        applicant_prefs: vec![],
        employer_prefs: vec![vec![], vec![]],
        capacity: vec![3, 1],
    };
    for proposer in [Proposer::Applicants, Proposer::Employers] {
        let m = deferred_acceptance(&schools_only, proposer).unwrap();
        assert_eq!(m.unfilled_seats(), &[3, 1]);
        assert_eq!(m.total_unfilled_seats(), 4);
        assert!(m.rounds().is_empty());
        assert_eq!(is_stable(&schools_only, &m), Ok(()));
    }
}

#[test]
fn diff_tracks_gained_lost_and_moved_when_a_school_opens_a_seat() {
    // Initially P.S. 11 has 1 seat (filled by Alice), P.S. 42 has 1 seat (filled by Bob),
    // and Carol is unmatched.
    let before_instance = Instance {
        applicants: 3,
        employers: 2,
        applicant_prefs: vec![vec![PS_11, PS_42], vec![PS_11, PS_42], vec![PS_42]],
        employer_prefs: vec![vec![ALICE, BOB], vec![BOB, CAROL]],
        capacity: vec![1, 1],
    };
    let before = deferred_acceptance(&before_instance, Proposer::Applicants).unwrap();

    // P.S. 11 expands to 2 seats and P.S. 42 drops Alice/Carol? No — P.S. 11 expands to 2 seats:
    // Bob moves from P.S. 42 to P.S. 11, and Carol gains the freed seat at P.S. 42!
    let mut after_instance = before_instance.clone();
    after_instance.capacity = vec![2, 1];
    let after = deferred_acceptance(&after_instance, Proposer::Applicants).unwrap();

    let delta = diff(&before, &after).unwrap();
    assert_eq!(delta.unchanged, 1); // Alice stays at P.S. 11
    assert_eq!(
        delta.moved,
        vec![MovedMatch {
            applicant: BOB,
            from: PS_42,
            to: PS_11,
        }]
    );
    assert_eq!(
        delta.gained,
        vec![ChangedMatch {
            applicant: CAROL,
            employer: PS_42,
        }]
    );
    assert!(delta.lost.is_empty());

    // Reversing the diff turns Carol's gain into a loss.
    let reverse = diff(&after, &before).unwrap();
    assert_eq!(
        reverse.lost,
        vec![ChangedMatch {
            applicant: CAROL,
            employer: PS_42,
        }]
    );
}

#[test]
fn matching_serializes_cleanly_to_json_without_trace_when_disabled() {
    let instance = Instance {
        applicants: 2,
        employers: 1,
        applicant_prefs: vec![vec![PS_11], vec![PS_11]],
        employer_prefs: vec![vec![ALICE, BOB]],
        capacity: vec![1],
    };

    let untraced = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
    assert!(untraced.trace().is_none());

    let json = serde_json::to_string(&untraced).unwrap();
    assert!(!json.contains("\"trace\""));
    let round_trip: Matching = serde_json::from_str(&json).unwrap();
    assert_eq!(round_trip, untraced);

    let traced = deferred_acceptance_with_trace(&instance, Proposer::Applicants).unwrap();
    assert!(traced.trace().is_some());
    let traced_json = serde_json::to_string(&traced).unwrap();
    assert!(traced_json.contains("\"trace\""));
}
