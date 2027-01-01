//! Welfare-max puts the seat where weighted welfare is highest, even when
//! that leaves a blocking pair; the blocking pair is data, not an error.

use gale_engine::{
    deferred_acceptance, is_stable, ApplicantId, BlockingPair, BlockingReason, EmployerId,
    Instance, Proposer,
};
use gale_sim::{
    build_instance, Comparison, Eligibility, Features, PairFeatures, PairUtility, Policy,
    SchoolFeatures, SimError, TeacherFeatures, Utilities, WelfareError, WelfareObjective,
    WelfareWeights, World,
};

const ALICE: ApplicantId = ApplicantId::new(0);
const BOB: ApplicantId = ApplicantId::new(1);
const CAROL: ApplicantId = ApplicantId::new(2);

const PS_11: EmployerId = EmployerId::new(0);
const PS_42: EmployerId = EmployerId::new(1);

/// Alice, Bob and Carol; P.S. 11 and P.S. 42, one seat each.
///
/// Alice and Bob list only P.S. 11, Carol only P.S. 42. P.S. 11
/// slightly prefers Alice (2.0) to Bob (1.8), but Bob wants it far more
/// (3.0 to Alice's 1.0).
fn bob_wants_ps_11_more_than_ps_11_wants_alice() -> World {
    let teacher = TeacherFeatures {
        excessed: false,
        outside_option: 0.0,
    };
    let school = SchoolFeatures {
        hard_to_staff: false,
        outside_option: 0.0,
    };
    let pair = |school: EmployerId, teacher_value, school_value| PairFeatures {
        school: school.index(),
        eligibility: Eligibility::Eligible,
        teacher_value,
        school_value,
    };
    World {
        teachers: vec!["Alice".into(), "Bob".into(), "Carol".into()],
        schools: vec!["P.S. 11".into(), "P.S. 42".into()],
        seats: vec![1, 1],
        features: Features {
            teachers: vec![teacher; 3],
            schools: vec![school; 2],
            pairs: vec![
                vec![pair(PS_11, 1.0, 2.0)], // Alice
                vec![pair(PS_11, 3.0, 1.8)], // Bob
                vec![pair(PS_42, 1.0, 1.0)], // Carol
            ],
        },
        taste_noise: 0.0,
    }
}

fn objective(world: &World, weights: WelfareWeights) -> (Instance, WelfareObjective) {
    let policy = Policy::default();
    let utilities = Utilities::of(world, &policy).unwrap();
    let instance = build_instance(world, &policy, &utilities);
    let objective = WelfareObjective::new(&instance, &utilities, weights).unwrap();
    (instance, objective)
}

#[test]
fn welfare_max_gives_bob_the_seat_that_stability_gives_alice() {
    let world = bob_wants_ps_11_more_than_ps_11_wants_alice();
    let (instance, objective) = objective(&world, WelfareWeights::default());

    // --- Deferred acceptance, either way round, seats Alice ---
    for proposer in [Proposer::Applicants, Proposer::Employers] {
        let stable = deferred_acceptance(&instance, proposer).unwrap();
        assert_eq!(stable.employer_of(ALICE), Some(PS_11));
        assert_eq!(stable.employer_of(BOB), None);
        assert_eq!(is_stable(&instance, &stable), Ok(()));
    }

    // --- Welfare-max seats Bob: his gain outweighs P.S. 11's small loss ---
    let best = objective.solve().unwrap();
    assert_eq!(best.matching.employer_of(ALICE), None);
    assert_eq!(best.matching.employer_of(BOB), Some(PS_11));
    assert_eq!(best.matching.employer_of(CAROL), Some(PS_42));

    let stable = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
    assert!(best.welfare > objective.welfare(&stable));
    assert_eq!(best.welfare, objective.welfare(&best.matching));

    // Alice and P.S. 11 would both rather have each other: a blocking pair,
    // reported as data.
    assert_eq!(
        is_stable(&instance, &best.matching),
        Err(vec![BlockingPair {
            applicant: ALICE,
            employer: PS_11,
            reason: BlockingReason::PrefersOver(BOB),
        }])
    );

    // The side-by-side comparison counts it.
    let comparison = Comparison::run(&world, &Policy::default()).unwrap();
    assert_eq!(comparison.welfare_max.unwrap().blocking_pairs, 1.0);
    assert_eq!(comparison.applicant_opt.blocking_pairs, 0.0);
}

#[test]
fn counting_only_the_schools_side_gives_the_seat_back_to_alice() {
    let world = bob_wants_ps_11_more_than_ps_11_wants_alice();
    let schools_only = WelfareWeights {
        applicant: 0.0,
        school: 1.0,
    };
    let (instance, objective) = objective(&world, schools_only);

    let best = objective.solve().unwrap();
    assert_eq!(best.matching.employer_of(ALICE), Some(PS_11));
    assert_eq!(best.matching.employer_of(CAROL), Some(PS_42));
    assert_eq!(is_stable(&instance, &best.matching), Ok(()));
}

/// Dave and P.S. 11 (two seats) list each other, but both find the other
/// worth less than nothing; Erin and P.S. 11 are a good fit.
fn dave_and_erin_at_ps_11() -> (Instance, Utilities) {
    let (dave, erin) = (ApplicantId::new(0), ApplicantId::new(1));
    let instance = Instance {
        applicants: 2,
        employers: 1,
        applicant_prefs: vec![vec![PS_11], vec![PS_11]],
        employer_prefs: vec![vec![erin, dave]],
        capacity: vec![2],
    };
    let at_ps_11 = |u, v| {
        vec![PairUtility {
            school: PS_11.index(),
            u,
            v,
        }]
    };
    let utilities = Utilities {
        pairs: vec![at_ps_11(-1.0, -1.0), at_ps_11(2.0, 2.0)],
    };
    (instance, utilities)
}

#[test]
fn dave_stays_unplaced_rather_than_fill_a_seat_at_negative_welfare() {
    let (instance, utilities) = dave_and_erin_at_ps_11();
    let objective =
        WelfareObjective::new(&instance, &utilities, WelfareWeights::default()).unwrap();

    let best = objective.solve().unwrap();
    assert_eq!(best.matching.employer_of(ApplicantId::new(0)), None);
    assert_eq!(best.matching.employer_of(ApplicantId::new(1)), Some(PS_11));
    assert_eq!(best.matching.unfilled_seats_of(PS_11), 1);
    assert!(best.welfare > 0.0);
}

#[test]
fn bad_weights_and_missing_or_broken_utilities_are_errors() {
    let (instance, utilities) = dave_and_erin_at_ps_11();

    for weights in [
        WelfareWeights {
            applicant: -1.0,
            school: 1.0,
        },
        WelfareWeights {
            applicant: 1.0,
            school: f64::INFINITY,
        },
    ] {
        assert_eq!(
            WelfareObjective::new(&instance, &utilities, weights),
            Err(SimError::Welfare(WelfareError::Weights))
        );
    }

    let mut short = utilities.clone();
    short.pairs.pop();
    assert_eq!(
        WelfareObjective::new(&instance, &short, WelfareWeights::default()),
        Err(SimError::Welfare(WelfareError::Teachers {
            utilities: 1,
            instance: 2,
        }))
    );

    // Erin is on P.S. 11's list, but nothing scores the pair.
    let mut unscored = utilities.clone();
    unscored.pairs[1].clear();
    assert_eq!(
        WelfareObjective::new(&instance, &unscored, WelfareWeights::default()),
        Err(SimError::Welfare(WelfareError::MissingUtility {
            teacher: 1,
            school: 0,
        }))
    );

    let mut not_a_number = utilities;
    not_a_number.pairs[1][0].v = f64::NAN;
    assert_eq!(
        WelfareObjective::new(&instance, &not_a_number, WelfareWeights::default()),
        Err(SimError::Welfare(WelfareError::Cost {
            teacher: 1,
            school: 0,
        }))
    );
}
