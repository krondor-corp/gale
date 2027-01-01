//! The Monte Carlo runner: reproducible across thread counts, with noise
//! that belongs to the pair, not to the order lists are built in.

mod common;

use common::synthetic_world;
use gale_engine::EmployerId;
use gale_sim::{
    draw_seed, Eligibility, Features, Grid, MonteCarlo, Override, PairFeatures, Policy,
    PolicyDelta, SchoolFeatures, TeacherFeatures, Utilities, World,
};

const ALICE: usize = 0;
const BOB: usize = 1;

const PS_7: EmployerId = EmployerId::new(0);
const PS_11: EmployerId = EmployerId::new(1);
const PS_42: EmployerId = EmployerId::new(2);

fn hts_bonus(bonus: f64) -> Policy {
    Policy::default().with(&PolicyDelta(vec![Override::HtsBonus(bonus)]))
}

// --- Reproducibility --------------------------------------------------------

#[test]
fn one_thread_and_eight_threads_give_byte_identical_results() {
    // 300 teachers, 25 schools, 8 candidate schools each; baseline vs. an
    // HTS bonus, 24 draws, every draw's matchings kept.
    let world = synthetic_world(300, 25, 8, 2027);
    let (baseline, policy) = (Policy::default(), hts_bonus(1.5));
    let run = |jobs| {
        let runner = MonteCarlo {
            jobs,
            keep_draws: true,
            ..MonteCarlo::new(7, 24)
        };
        serde_json::to_vec(&runner.compare(&world, &baseline, &policy).unwrap()).unwrap()
    };

    let one = run(1);
    let eight = run(8);

    assert_eq!(one, eight, "results must not depend on --jobs");
    assert_eq!(one, run(3));
}

#[test]
fn the_same_seed_reproduces_a_run_and_another_seed_does_not() {
    let world = synthetic_world(200, 15, 6, 11);
    let policy = Policy::default();
    let run = |seed| MonteCarlo::new(seed, 20).run(&world, &policy).unwrap();

    assert_eq!(run(7), run(7));
    assert_ne!(run(7).summary, run(8).summary);
    assert_eq!(run(7).key.seed, 7);
    assert_eq!(run(7).key.draws, 20);
}

#[test]
fn taste_noise_makes_draws_differ_and_no_noise_makes_them_all_alike() {
    let mut world = synthetic_world(200, 15, 6, 11);
    let policy = Policy::default();

    let noisy = MonteCarlo::new(7, 20).run(&world, &policy).unwrap();
    let welfare = noisy.summary.applicant_opt.welfare;
    assert!(welfare.hi > welfare.lo);

    world.taste_noise = 0.0;
    let quiet = MonteCarlo::new(7, 20).run(&world, &policy).unwrap();
    let welfare = quiet.summary.applicant_opt.welfare;
    // Identical draws; only float rounding in the mean is left.
    assert!(welfare.hi - welfare.lo < 1e-9, "{welfare:?}");
}

// --- Skipping welfare-max ------------------------------------------------------

#[test]
fn skipping_welfare_max_drops_it_and_leaves_both_deferred_acceptance_summaries_byte_identical() {
    // 300 teachers, 25 schools, 8 candidate schools each; baseline vs. an
    // HTS bonus, 24 draws, every draw's matchings kept.
    let world = synthetic_world(300, 25, 8, 2027);
    let (baseline, policy) = (Policy::default(), hts_bonus(1.5));
    let run = |welfare_max, jobs| {
        let runner = MonteCarlo {
            jobs,
            welfare_max,
            keep_draws: true,
            ..MonteCarlo::new(7, 24)
        };
        runner.compare(&world, &baseline, &policy).unwrap()
    };

    let with = run(true, 1);
    let without = run(false, 1);

    // --- No welfare-max anywhere in the run without it ---
    for r in [&without.baseline, &without.policy] {
        assert!(r.summary.welfare_max.is_none());
        assert!(!r.key.welfare_max);
        let draws = r.draws.as_ref().unwrap();
        assert!(draws.iter().all(|d| d.welfare_max.is_none()));
    }
    assert!(without.delta.welfare_max.is_none());
    assert!(with.policy.summary.welfare_max.is_some());

    // --- Both DA summaries and matchings are the same bits either way ---
    for (w, wo) in [
        (&with.baseline, &without.baseline),
        (&with.policy, &without.policy),
    ] {
        assert_eq!(
            bytes(&w.summary.applicant_opt),
            bytes(&wo.summary.applicant_opt)
        );
        assert_eq!(bytes(&w.summary.school_opt), bytes(&wo.summary.school_opt));
        for (dw, dwo) in w
            .draws
            .as_ref()
            .unwrap()
            .iter()
            .zip(wo.draws.as_ref().unwrap())
        {
            assert_eq!(dw.applicant_opt, dwo.applicant_opt);
            assert_eq!(dw.school_opt, dwo.school_opt);
        }
    }
    assert_eq!(
        bytes(&with.delta.applicant_opt),
        bytes(&without.delta.applicant_opt)
    );
    assert_eq!(
        bytes(&with.delta.school_opt),
        bytes(&without.delta.school_opt)
    );

    // --- Same world and policy, but a different run ---
    assert_eq!(with.policy.key.world_hash, without.policy.key.world_hash);
    assert_eq!(with.policy.key.policy_id, without.policy.key.policy_id);
    assert_ne!(with.policy.key, without.policy.key);

    // --- And still byte-identical for 1 and 8 jobs ---
    assert_eq!(bytes(&without), bytes(&run(false, 8)));
}

/// Anything `Serialize`, as JSON bytes.
fn bytes<T: serde::Serialize>(x: &T) -> Vec<u8> {
    serde_json::to_vec(x).unwrap()
}

// --- Stability ----------------------------------------------------------------

#[test]
fn both_deferred_acceptance_matchings_are_stable_in_every_draw() {
    // The runner fails on any blocking pair, so a clean run of many draws
    // is the check; the summary agrees.
    let world = synthetic_world(500, 40, 10, 5);
    let run = MonteCarlo::new(3, 50).run(&world, &hts_bonus(1.0)).unwrap();

    for m in [&run.summary.applicant_opt, &run.summary.school_opt] {
        assert_eq!((m.blocking_pairs.mean, m.blocking_pairs.hi), (0.0, 0.0));
    }
}

// --- Common random numbers ----------------------------------------------------

#[test]
fn comparing_a_policy_with_itself_gives_exactly_zero_delta_in_every_draw() {
    let world = synthetic_world(300, 20, 8, 9);
    let policy = hts_bonus(1.0);

    let c = MonteCarlo::new(7, 30)
        .compare(&world, &policy, &policy)
        .unwrap();

    for m in [&c.delta.applicant_opt, &c.delta.school_opt] {
        for e in [m.placed_pct, m.hts_fill_pct, m.welfare] {
            assert_eq!((e.mean, e.lo, e.hi), (0.0, 0.0, 0.0));
        }
    }
    assert_eq!(c.baseline.key.policy_id, c.policy.key.policy_id);
}

#[test]
fn an_hts_bonus_fills_more_hard_to_staff_seats_than_the_baseline() {
    let world = synthetic_world(400, 30, 10, 21);

    let c = MonteCarlo::new(7, 20)
        .compare(&world, &Policy::default(), &hts_bonus(2.0))
        .unwrap();

    let hts = c.delta.applicant_opt.hts_fill_pct;
    assert!(hts.lo > 0.0, "HTS fill delta {hts:?}");
    assert_ne!(c.baseline.key.policy_id, c.policy.key.policy_id);
    assert_eq!(c.baseline.key.world_hash, c.policy.key.world_hash);
}

#[test]
fn every_point_of_a_sweep_is_the_run_of_its_policy_on_the_same_draws() {
    // Three bonuses over the same 10 draws: each point is exactly the run
    // of that bonus alone, so the points differ only by the policy.
    let world = synthetic_world(200, 20, 8, 33);
    let runner = MonteCarlo {
        welfare_max: false,
        ..MonteCarlo::new(7, 10)
    };
    let grid = Grid::new(vec!["hts_bonus=0:2:1".parse().unwrap()]).unwrap();

    let points = runner.sweep(&world, &Policy::default(), &grid).unwrap();

    assert_eq!(points.len(), 3);
    for (run, bonus) in points.iter().zip([0.0, 1.0, 2.0]) {
        let alone = runner.run(&world, &hts_bonus(bonus)).unwrap();
        assert_eq!(bytes(run), bytes(&alone));
    }
    assert!(
        points[2].summary.applicant_opt.hts_fill_pct.mean
            > points[0].summary.applicant_opt.hts_fill_pct.mean
    );
}

// --- Noise belongs to the pair --------------------------------------------------

fn pair(school: EmployerId) -> PairFeatures {
    PairFeatures {
        school: school.index(),
        eligibility: Eligibility::Eligible,
        teacher_value: 1.0,
        school_value: 1.0,
    }
}

/// P.S. 7, P.S. 11 and P.S. 42, and one teacher per list in `lists`.
fn world_with_lists(lists: Vec<Vec<PairFeatures>>) -> World {
    let n = lists.len();
    World {
        teachers: (0..n).map(|i| format!("Teacher {i}")).collect(),
        schools: vec!["P.S. 7".into(), "P.S. 11".into(), "P.S. 42".into()],
        seats: vec![1, 1, 1],
        features: Features {
            teachers: vec![
                TeacherFeatures {
                    excessed: false,
                    outside_option: 0.0,
                };
                n
            ],
            schools: vec![
                SchoolFeatures {
                    hard_to_staff: false,
                    outside_option: 0.0,
                };
                3
            ],
            pairs: lists,
        },
        taste_noise: 1.0,
    }
}

/// Noise on Alice's pair with P.S. 11 in draw 4, on each side: drawn
/// utility minus noiseless utility.
fn alice_ps_11_noise(world: &World) -> (u64, u64) {
    let policy = Policy::default();
    let base = Utilities::of(world, &policy).unwrap();
    let drawn = Utilities::drawn(world, &policy, draw_seed(7, 4)).unwrap();
    let (b, d) = (
        base.get(ALICE, PS_11.index()).unwrap(),
        drawn.get(ALICE, PS_11.index()).unwrap(),
    );
    ((d.u - b.u).to_bits(), (d.v - b.v).to_bits())
}

#[test]
fn alices_noise_at_ps_11_is_the_same_however_her_list_is_ordered_or_composed() {
    // Alice alone, listing P.S. 11 then P.S. 42.
    let short = world_with_lists(vec![vec![pair(PS_11), pair(PS_42)]]);

    // Alice lists P.S. 42, P.S. 7, then P.S. 11, and Bob joins the market
    // listing P.S. 11 too.
    let long = world_with_lists(vec![
        vec![pair(PS_42), pair(PS_7), pair(PS_11)],
        vec![pair(PS_11)],
    ]);

    let noise = alice_ps_11_noise(&short);
    assert_eq!(noise, alice_ps_11_noise(&long));
    assert_ne!(noise.0, 0, "the pair does get noise");

    // Bob's pair with P.S. 11 gets noise of its own.
    let policy = Policy::default();
    let drawn = Utilities::drawn(&long, &policy, draw_seed(7, 4)).unwrap();
    let bob = drawn.get(BOB, PS_11.index()).unwrap().u - 1.0;
    assert_ne!(bob.to_bits(), noise.0);
}

#[test]
fn alices_noise_at_ps_11_is_the_same_under_any_policy() {
    // An HTS bonus shifts utilities but not the noise on them.
    let mut world = world_with_lists(vec![vec![pair(PS_11), pair(PS_42)]]);
    world.features.schools[PS_11.index()].hard_to_staff = true;
    let seed = draw_seed(7, 4);

    let plain = Utilities::drawn(&world, &Policy::default(), seed).unwrap();
    let bonus = Utilities::drawn(&world, &hts_bonus(1.5), seed).unwrap();

    let (p, b) = (
        plain.get(ALICE, PS_11.index()).unwrap(),
        bonus.get(ALICE, PS_11.index()).unwrap(),
    );
    assert_eq!(b.u - p.u, 1.5);
    assert_eq!(b.v.to_bits(), p.v.to_bits());
}
