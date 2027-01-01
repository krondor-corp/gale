//! Property-based tests verifying core theorems of many-to-one deferred
//! acceptance over arbitrary incomplete preference instances.

use proptest::prelude::*;

use gale_engine::{
    deferred_acceptance, deferred_acceptance_with_trace, diff, is_stable, ApplicantId, EmployerId,
    Instance, Matching, Proposer, RejectionReason, TraceEvent,
};

/// Generates a random strict preference list as a shuffled subset of `0..domain`.
fn strict_pref_list<T: Copy + std::fmt::Debug + 'static>(
    domain: usize,
    wrap: fn(u32) -> T,
) -> BoxedStrategy<Vec<T>> {
    if domain == 0 {
        return Just(Vec::new()).boxed();
    }
    let all: Vec<T> = (0..domain).map(|i| wrap(i as u32)).collect();
    (0..=domain)
        .prop_flat_map(move |len| {
            Just(all.clone()).prop_shuffle().prop_map(move |mut v| {
                v.truncate(len);
                v
            })
        })
        .boxed()
}

/// Generates an arbitrary valid many-to-one [`Instance`] with incomplete strict
/// preferences and capacities `0..=5`.
fn arb_instance(max_applicants: usize, max_employers: usize) -> BoxedStrategy<Instance> {
    (0..=max_applicants, 0..=max_employers)
        .prop_flat_map(|(applicants, employers)| {
            let app_prefs =
                prop::collection::vec(strict_pref_list(employers, EmployerId::new), applicants);
            let emp_prefs =
                prop::collection::vec(strict_pref_list(applicants, ApplicantId::new), employers);
            let capacity = prop::collection::vec(0u32..=5, employers);
            (
                Just(applicants),
                Just(employers),
                app_prefs,
                emp_prefs,
                capacity,
            )
                .prop_map(
                    |(applicants, employers, applicant_prefs, employer_prefs, capacity)| Instance {
                        applicants,
                        employers,
                        applicant_prefs,
                        employer_prefs,
                        capacity,
                    },
                )
        })
        .boxed()
}

/// Independent brute-force `O(applicants * employers)` stability oracle used to
/// cross-check our `O(total_list_length)` [`is_stable`] implementation.
fn brute_force_is_stable(instance: &Instance, matching: &Matching) -> bool {
    // 1. Capacity check and mutual acceptability (individual rationality).
    for e_idx in 0..instance.employers {
        let e = EmployerId::new(e_idx as u32);
        let matched = matching.applicants_of(e);
        if matched.len() > instance.capacity[e_idx] as usize {
            return false;
        }
        for &a in matched {
            if !instance.employer_prefs[e_idx].contains(&a) {
                return false;
            }
            if !instance.applicant_prefs[a.index()].contains(&e) {
                return false;
            }
        }
    }

    // 2. Blocking pair check over every (a, e) pair.
    for a_idx in 0..instance.applicants {
        let a = ApplicantId::new(a_idx as u32);
        let a_prefs = &instance.applicant_prefs[a_idx];
        let a_curr_rank = matching
            .employer_of(a)
            .and_then(|e| a_prefs.iter().position(|&x| x == e));

        for e_idx in 0..instance.employers {
            let e = EmployerId::new(e_idx as u32);
            if instance.capacity[e_idx] == 0 {
                continue;
            }
            let Some(rank_of_e) = a_prefs.iter().position(|&x| x == e) else {
                continue;
            };
            let Some(rank_of_a) = instance.employer_prefs[e_idx].iter().position(|&x| x == a)
            else {
                continue;
            };

            let a_prefers_e = match a_curr_rank {
                None => true,
                Some(curr) => rank_of_e < curr,
            };
            if !a_prefers_e {
                continue;
            }

            let matched = matching.applicants_of(e);
            if matched.len() < instance.capacity[e_idx] as usize {
                return false;
            }
            let e_prefers_a = matched.iter().any(|&other| {
                let other_rank = instance.employer_prefs[e_idx]
                    .iter()
                    .position(|&x| x == other)
                    .unwrap();
                rank_of_a < other_rank
            });
            if e_prefers_a {
                return false;
            }
        }
    }
    true
}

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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn deferred_acceptance_output_is_always_stable_and_deterministic(
        instance in arb_instance(18, 10)
    ) {
        for proposer in [Proposer::Applicants, Proposer::Employers] {
            let m1 = deferred_acceptance(&instance, proposer).unwrap();
            let m2 = deferred_acceptance(&instance, proposer).unwrap();

            // Determinism.
            prop_assert_eq!(&m1, &m2);

            // Stability via both fast engine checker and brute-force oracle.
            prop_assert_eq!(is_stable(&instance, &m1), Ok(()));
            prop_assert!(brute_force_is_stable(&instance, &m1));
        }
    }

    #[test]
    fn applicant_proposing_weakly_dominates_employer_proposing_for_applicants(
        instance in arb_instance(18, 10)
    ) {
        let app_opt = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
        let emp_opt = deferred_acceptance(&instance, Proposer::Employers).unwrap();

        // Every applicant weakly prefers their applicant-proposing match.
        for (a_idx, prefs) in instance.applicant_prefs.iter().enumerate() {
            let a = ApplicantId::new(a_idx as u32);
            match (app_opt.employer_of(a), emp_opt.employer_of(a)) {
                (Some(e_app), Some(e_emp)) => {
                    let r_app = prefs.iter().position(|&e| e == e_app).unwrap();
                    let r_emp = prefs.iter().position(|&e| e == e_emp).unwrap();
                    prop_assert!(
                        r_app <= r_emp,
                        "applicant {a} got worse rank under applicant-proposing ({r_app} > {r_emp})"
                    );
                }
                (None, None) => {}
                (other_app, other_emp) => {
                    prop_assert!(
                        false,
                        "rural hospitals violated for applicant {a}: {other_app:?} vs {other_emp:?}"
                    );
                }
            }
        }

        // Symmetrically, for every employer e, every applicant in emp_opt \ app_opt
        // is strictly preferred by e to every applicant in app_opt \ emp_opt.
        for (e_idx, prefs) in instance.employer_prefs.iter().enumerate() {
            let e = EmployerId::new(e_idx as u32);
            let app_set = app_opt.applicants_of(e);
            let emp_set = emp_opt.applicants_of(e);

            for &a_emp in emp_set {
                if app_set.contains(&a_emp) {
                    continue;
                }
                let r_emp = prefs.iter().position(|&a| a == a_emp).unwrap();
                for &a_app in app_set {
                    if emp_set.contains(&a_app) {
                        continue;
                    }
                    let r_app = prefs.iter().position(|&a| a == a_app).unwrap();
                    prop_assert!(
                        r_emp < r_app,
                        "employer {e} prefers app_opt-only {a_app} over emp_opt-only {a_emp}"
                    );
                }
            }
        }
    }

    #[test]
    fn rural_hospitals_theorem_holds_between_both_proposing_sides(
        instance in arb_instance(18, 10)
    ) {
        let app_opt = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
        let emp_opt = deferred_acceptance(&instance, Proposer::Employers).unwrap();

        // 1. Exact same set of matched (and unmatched) applicants.
        prop_assert_eq!(app_opt.unmatched_applicants(), emp_opt.unmatched_applicants());
        let delta = diff(&app_opt, &emp_opt).unwrap();
        prop_assert!(delta.gained.is_empty());
        prop_assert!(delta.lost.is_empty());
        prop_assert_eq!(
            delta.moved.len() + delta.unchanged,
            instance.applicants
        );

        // 2. Exact same number of filled (and unfilled) seats at every employer.
        prop_assert_eq!(app_opt.unfilled_seats(), emp_opt.unfilled_seats());
        prop_assert_eq!(app_opt.matched_count(), emp_opt.matched_count());

        // 3. Any employer with at least one unfilled seat gets the exact same
        //    set of applicants in both stable matchings.
        for e_idx in 0..instance.employers {
            let e = EmployerId::new(e_idx as u32);
            prop_assert_eq!(app_opt.applicants_of(e).len(), emp_opt.applicants_of(e).len());
            if app_opt.unfilled_seats_of(e) > 0 {
                prop_assert_eq!(app_opt.applicants_of(e), emp_opt.applicants_of(e));
            }
        }
    }

    #[test]
    fn trace_replays_final_matching_and_matches_round_stats(
        instance in arb_instance(16, 10)
    ) {
        for proposer in [Proposer::Applicants, Proposer::Employers] {
            let untraced = deferred_acceptance(&instance, proposer).unwrap();
            let traced = deferred_acceptance_with_trace(&instance, proposer).unwrap();

            prop_assert_eq!(untraced.applicant_assignments(), traced.applicant_assignments());
            prop_assert_eq!(untraced.employer_assignments(), traced.employer_assignments());
            prop_assert_eq!(untraced.unmatched_applicants(), traced.unmatched_applicants());
            prop_assert_eq!(untraced.unfilled_seats(), traced.unfilled_seats());
            prop_assert_eq!(untraced.rounds(), traced.rounds());

            let events = traced.trace().unwrap();
            let replayed = replay_trace(instance.applicants, events);
            prop_assert_eq!(replayed, traced.applicant_assignments());

            let total_proposals: usize = traced.rounds().iter().map(|r| r.proposals).sum();
            let total_rejections: usize = traced.rounds().iter().map(|r| r.rejections).sum();
            let traced_proposals = events
                .iter()
                .filter(|e| matches!(e, TraceEvent::Proposed { .. }))
                .count();
            let traced_rejections = events
                .iter()
                .filter(|e| matches!(e, TraceEvent::Rejected { .. }))
                .count();

            prop_assert_eq!(total_proposals, traced_proposals);
            prop_assert_eq!(total_rejections, traced_rejections);
            // Every proposal ends up either as a final match or rejected.
            prop_assert_eq!(total_proposals - total_rejections, traced.matched_count());
        }
    }

    #[test]
    fn fast_is_stable_agrees_with_brute_force_on_arbitrary_assignments(
        (instance, raw_assignments) in arb_instance(12, 8).prop_flat_map(|inst| {
            let n = inst.applicants;
            let m = inst.employers;
            let assign_strat = if m == 0 {
                Just(vec![None; n]).boxed()
            } else {
                prop::collection::vec(
                    prop_oneof![
                        Just(None),
                        (0..m).prop_map(|e| Some(EmployerId::new(e as u32))),
                    ],
                    n,
                )
                .boxed()
            };
            (Just(inst), assign_strat)
        })
    ) {
        let candidate = Matching::from_assignments(&instance, raw_assignments).unwrap();
        let fast = is_stable(&instance, &candidate).is_ok();
        let brute = brute_force_is_stable(&instance, &candidate);
        prop_assert_eq!(fast, brute);
    }
}
