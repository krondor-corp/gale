//! A toy world becomes an engine instance, and a policy delta changes it.

use gale_engine::Instance;
use gale_engine::{deferred_acceptance, ApplicantId, EmployerId, Proposer};
use gale_sim::{
    build_instance, Comparison, Eligibility, Features, Override, PairFeatures, Policy, PolicyDelta,
    SchoolFeatures, TeacherFeatures, Utilities, World,
};

const ALICE: ApplicantId = ApplicantId::new(0);
const BOB: ApplicantId = ApplicantId::new(1);

const PS_11: EmployerId = EmployerId::new(0);
const PS_42: EmployerId = EmployerId::new(1);

/// Alice and Bob; P.S. 11 (hard-to-staff) and P.S. 42, one seat each.
///
/// Both teachers value P.S. 42 at 2.0 and P.S. 11 at 1.5, and would rather
/// stay unplaced than take anything under 1.6. Both schools value Alice
/// above Bob.
fn alice_bob_ps_11_and_ps_42() -> World {
    let teacher = TeacherFeatures {
        excessed: false,
        outside_option: 1.6,
    };
    let school = |hard_to_staff| SchoolFeatures {
        hard_to_staff,
        outside_option: 0.0,
    };
    let pair = |school: EmployerId, teacher_value, school_value| PairFeatures {
        school: school.index(),
        eligibility: Eligibility::Eligible,
        teacher_value,
        school_value,
    };
    World {
        teachers: vec!["Alice".into(), "Bob".into()],
        schools: vec!["P.S. 11".into(), "P.S. 42".into()],
        seats: vec![1, 1],
        features: Features {
            teachers: vec![teacher, teacher],
            schools: vec![school(true), school(false)],
            pairs: vec![
                //       P.S. 11          P.S. 42
                vec![pair(PS_11, 1.5, 2.0), pair(PS_42, 2.0, 2.0)], // Alice
                vec![pair(PS_11, 1.5, 1.0), pair(PS_42, 2.0, 1.0)], // Bob
            ],
        },
        taste_noise: 0.0,
    }
}

fn instance(world: &World, policy: &Policy) -> Instance {
    build_instance(world, policy, &Utilities::of(world, policy).unwrap())
}

#[test]
fn an_hts_bonus_puts_ps_11_on_alice_and_bobs_lists_and_fills_it() {
    let world = alice_bob_ps_11_and_ps_42();
    let base = Policy::default();

    // --- Without a bonus, P.S. 11 is below both teachers' outside option ---
    let before = instance(&world, &base);
    assert_eq!(before.applicant_prefs[ALICE.index()], vec![PS_42]);
    assert_eq!(before.applicant_prefs[BOB.index()], vec![PS_42]);
    assert!(before.employer_prefs[PS_11.index()].is_empty());
    assert_eq!(before.employer_prefs[PS_42.index()], vec![ALICE, BOB]);

    // P.S. 42 takes Alice; Bob is unplaced and P.S. 11 sits empty.
    let matching = deferred_acceptance(&before, Proposer::Applicants).unwrap();
    assert_eq!(matching.employer_of(ALICE), Some(PS_42));
    assert_eq!(matching.employer_of(BOB), None);
    assert_eq!(matching.unfilled_seats_of(PS_11), 1);

    // --- `hts_bonus = 1.0` lifts P.S. 11 to 2.5, above P.S. 42 ---
    let delta = PolicyDelta(vec!["hts_bonus = 1.0".parse::<Override>().unwrap()]);
    let after = instance(&world, &base.with(&delta));
    assert_eq!(after.applicant_prefs[ALICE.index()], vec![PS_11, PS_42]);
    assert_eq!(after.applicant_prefs[BOB.index()], vec![PS_11, PS_42]);
    assert_eq!(after.employer_prefs[PS_11.index()], vec![ALICE, BOB]);
    assert_eq!(after.employer_prefs[PS_42.index()], vec![ALICE, BOB]);

    // Alice goes to P.S. 11 and Bob now has P.S. 42 to fall back on.
    let matching = deferred_acceptance(&after, Proposer::Applicants).unwrap();
    assert_eq!(matching.employer_of(ALICE), Some(PS_11));
    assert_eq!(matching.employer_of(BOB), Some(PS_42));

    // --- The metrics tell the same story ---
    let was = Comparison::run(&world, &base).unwrap().applicant_opt;
    let now = Comparison::run(&world, &base.with(&delta))
        .unwrap()
        .applicant_opt;
    assert_eq!((was.placed_pct, was.hts_fill_pct), (50.0, 0.0));
    assert_eq!((now.placed_pct, now.hts_fill_pct), (100.0, 100.0));
    assert_eq!(now.blocking_pairs, 0.0);
}

#[test]
fn changing_nothing_leaves_alice_and_bobs_lists_unchanged() {
    let world = alice_bob_ps_11_and_ps_42();
    let base = Policy::default();

    let untouched = instance(&world, &base);
    let empty_delta = instance(&world, &base.with(&PolicyDelta::default()));
    // A bonus of zero is a delta that changes nothing, too.
    let zero_bonus = PolicyDelta(vec![Override::HtsBonus(0.0)]);
    let zero = instance(&world, &base.with(&zero_bonus));

    assert_eq!(empty_delta, untouched);
    assert_eq!(zero, untouched);
}
