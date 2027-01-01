//! Welfare-max against oracles on random small worlds: brute force, the
//! Hungarian algorithm, and both deferred-acceptance matchings.

use gale_engine::{
    deferred_acceptance, is_stable, BlockingReason, EmployerId, Instance, Matching, Proposer,
};
use gale_sim::welfare::COST_SCALE;
use gale_sim::{
    build_instance, Comparison, Eligibility, Features, MonteCarlo, PairFeatures, Policy,
    SchoolFeatures, TeacherFeatures, Utilities, WelfareObjective, WelfareWeights, World,
};
use pathfinding::kuhn_munkres::kuhn_munkres;
use pathfinding::matrix::Matrix;
use proptest::prelude::*;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

// --- Random worlds ---

/// A random world of `teachers` teachers and `schools` schools with 0-2
/// seats each and some taste noise. Each teacher lists about six schools in
/// seven, in shuffled order; about one listed pair in six is ineligible, and
/// outside options push some eligible pairs off the lists too.
fn random_world(seed: u64, teachers: usize, schools: usize) -> World {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let features = Features {
        teachers: (0..teachers)
            .map(|_| TeacherFeatures {
                excessed: rng.random_bool(0.2),
                outside_option: rng.random_range(-0.5..0.5),
            })
            .collect(),
        schools: (0..schools)
            .map(|_| SchoolFeatures {
                hard_to_staff: rng.random_bool(0.3),
                outside_option: rng.random_range(-0.5..0.5),
            })
            .collect(),
        pairs: (0..teachers)
            .map(|_| {
                let listed: Vec<usize> = (0..schools).filter(|_| rng.random_bool(0.85)).collect();
                let mut row: Vec<PairFeatures> = listed
                    .into_iter()
                    .map(|school| PairFeatures {
                        school,
                        eligibility: if rng.random_bool(0.85) {
                            Eligibility::Eligible
                        } else {
                            Eligibility::Ineligible
                        },
                        teacher_value: rng.random_range(-1.0..3.0),
                        school_value: rng.random_range(-1.0..3.0),
                    })
                    .collect();
                row.shuffle(&mut rng);
                row
            })
            .collect(),
    };
    World {
        teachers: (0..teachers).map(|i| format!("Teacher {i}")).collect(),
        schools: (0..schools).map(|j| format!("P.S. {}", 11 + j)).collect(),
        seats: (0..schools).map(|_| rng.random_range(0..=2)).collect(),
        features,
        taste_noise: rng.random_range(0.0..1.0),
    }
}

/// Random weights, some of them one-sided.
fn random_weights(seed: u64) -> WelfareWeights {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x5eed);
    match rng.random_range(0..4) {
        0 => WelfareWeights::default(),
        1 => WelfareWeights {
            applicant: 1.0,
            school: 0.0,
        },
        _ => WelfareWeights {
            applicant: rng.random_range(0.0..3.0),
            school: rng.random_range(0.0..3.0),
        },
    }
}

struct Case {
    instance: Instance,
    objective: WelfareObjective,
}

fn case(world: &World, weights: WelfareWeights) -> Case {
    let policy = Policy::default();
    let utilities = Utilities::drawn(world, &policy, 7).unwrap();
    let instance = build_instance(world, &policy, &utilities);
    let objective = WelfareObjective::new(&instance, &utilities, weights).unwrap();
    Case {
        instance,
        objective,
    }
}

/// How far below the real optimum the solver may land: half a cost unit of
/// rounding per pair on each side of the comparison.
fn tolerance(instance: &Instance) -> f64 {
    instance.applicants as f64 / COST_SCALE + 1e-9
}

// --- Oracles ---

/// The best welfare over every feasible assignment, by enumeration.
fn brute_force(case: &Case) -> f64 {
    fn go(case: &Case, i: usize, seats: &mut [u32], so_far: f64, best: &mut f64) {
        let instance = &case.instance;
        if i == instance.applicants {
            *best = best.max(so_far);
            return;
        }
        go(case, i + 1, seats, so_far, best);
        for &school in &instance.applicant_prefs[i] {
            let j = school.index();
            let listed = instance.employer_prefs[j].iter().any(|a| a.index() == i);
            if listed && seats[j] > 0 {
                seats[j] -= 1;
                let w = case.objective.weight(i, j).unwrap();
                go(case, i + 1, seats, so_far + w, best);
                seats[j] += 1;
            }
        }
    }
    let mut seats = case.instance.capacity.clone();
    let mut best = 0.0;
    go(case, 0, &mut seats, 0.0, &mut best);
    best
}

/// The best welfare by the Hungarian algorithm: one column per seat plus
/// one "unplaced" column per teacher, integer weights at a finer scale than
/// the solver's.
fn hungarian(case: &Case) -> f64 {
    const SCALE: f64 = 1e9;
    const FORBIDDEN: i64 = -1_000_000_000_000_000;
    let instance = &case.instance;
    let seat_school: Vec<usize> = instance
        .capacity
        .iter()
        .enumerate()
        .flat_map(|(j, &seats)| std::iter::repeat_n(j, seats as usize))
        .collect();
    let columns = seat_school.len() + instance.applicants;
    let weights = Matrix::from_fn(instance.applicants, columns, |(i, c)| {
        let Some(&j) = seat_school.get(c) else {
            return 0;
        };
        let school = EmployerId::new(j as u32);
        let acceptable = instance.applicant_prefs[i].contains(&school)
            && instance.employer_prefs[j].iter().any(|a| a.index() == i);
        if acceptable {
            (case.objective.weight(i, j).unwrap() * SCALE).round() as i64
        } else {
            FORBIDDEN
        }
    });
    let (_, columns) = kuhn_munkres(&weights);
    let assignments = columns
        .iter()
        .map(|&c| seat_school.get(c).map(|&j| EmployerId::new(j as u32)))
        .collect();
    let matching = Matching::from_assignments(instance, assignments).unwrap();
    assert!(is_feasible(instance, &matching));
    case.objective.welfare(&matching)
}

/// Every matched pair is on both lists and no school is over its seats.
fn is_feasible(instance: &Instance, matching: &Matching) -> bool {
    match is_stable(instance, matching) {
        Ok(()) => true,
        Err(pairs) => pairs.iter().all(|p| {
            !matches!(
                p.reason,
                BlockingReason::OverCapacity
                    | BlockingReason::UnacceptableToApplicant
                    | BlockingReason::UnacceptableToEmployer
            )
        }),
    }
}

// --- Stories ---

#[test]
fn welfare_max_matches_brute_force_on_a_thousand_random_small_worlds() {
    for seed in 0..1_000 {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (teachers, schools) = (rng.random_range(0..=6), rng.random_range(1..=3));
        let case = case(&random_world(seed, teachers, schools), random_weights(seed));

        let best = case.objective.solve().unwrap();
        let optimum = brute_force(&case);

        assert!(is_feasible(&case.instance, &best.matching), "seed {seed}");
        assert!(
            best.welfare >= optimum - tolerance(&case.instance),
            "seed {seed}: solver {} < brute force {optimum}",
            best.welfare
        );
        assert!(
            best.welfare <= optimum + 1e-9,
            "seed {seed}: solver {} beats brute force {optimum}",
            best.welfare
        );
    }
}

#[test]
fn welfare_max_matches_the_hungarian_algorithm_on_larger_random_worlds() {
    for seed in 0..200 {
        let mut rng = ChaCha8Rng::seed_from_u64(10_000 + seed);
        let (teachers, schools) = (rng.random_range(1..=40), rng.random_range(1..=10));
        let case = case(
            &random_world(10_000 + seed, teachers, schools),
            random_weights(seed),
        );

        let best = case.objective.solve().unwrap();
        let optimum = hungarian(&case);

        assert!(
            (best.welfare - optimum).abs() <= tolerance(&case.instance),
            "seed {seed}: solver {} vs Hungarian {optimum}",
            best.welfare
        );
    }
}

proptest! {
    #[test]
    fn welfare_max_is_feasible_deterministic_and_never_below_either_stable_matching(
        seed in any::<u64>(),
        teachers in 0usize..=30,
        schools in 1usize..=8,
    ) {
        let world = random_world(seed, teachers, schools);
        let case = case(&world, random_weights(seed));
        let best = case.objective.solve().unwrap();

        // Capacity and eligibility hold: no over-full school, no
        // unacceptable pair. Blocking pairs may remain; they are data.
        prop_assert!(is_feasible(&case.instance, &best.matching));

        // Both deferred-acceptance matchings are stable and score no higher.
        for proposer in [Proposer::Applicants, Proposer::Employers] {
            let stable = deferred_acceptance(&case.instance, proposer).unwrap();
            prop_assert_eq!(is_stable(&case.instance, &stable), Ok(()));
            prop_assert!(
                best.welfare >= case.objective.welfare(&stable) - tolerance(&case.instance)
            );
        }

        // The same input gives the same output, from a freshly built objective too.
        prop_assert_eq!(&case.objective.solve().unwrap(), &best);
        let again = self::case(&world, random_weights(seed));
        prop_assert_eq!(again.objective.solve().unwrap(), best);
    }
}

proptest! {
    #[test]
    fn welfare_max_never_scores_below_either_stable_matching_on_welfare_normalized(
        seed in any::<u64>(),
        teachers in 0usize..=20,
        schools in 1usize..=6,
    ) {
        let world = random_world(seed, teachers, schools);
        let slack = teachers as f64 / COST_SCALE + 1e-9;

        // --- One noiseless comparison ---
        let c = Comparison::run(&world, &Policy::default()).unwrap();
        let best = c.welfare_max.as_ref().unwrap().welfare_normalized;
        prop_assert!(best >= c.applicant_opt.welfare_normalized - slack);
        prop_assert!(best >= c.school_opt.welfare_normalized - slack);
        prop_assert_eq!(c.applicant_opt.blocking_pairs, 0.0);

        // --- A few noisy Monte Carlo draws: welfare-max's blocking pairs
        // are counted, never a failed run, and it wins in every draw, so
        // on average too ---
        let runner = MonteCarlo { jobs: 1, ..MonteCarlo::new(seed, 3) };
        let s = runner.run(&world, &Policy::default()).unwrap().summary;
        let w = s.welfare_max.as_ref().unwrap();
        let best = w.welfare_normalized.mean;
        prop_assert!(best >= s.applicant_opt.welfare_normalized.mean - slack);
        prop_assert!(best >= s.school_opt.welfare_normalized.mean - slack);
        prop_assert!(w.blocking_pairs.mean >= 0.0);
    }
}
