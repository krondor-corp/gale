//! Policy what-ifs on synthetic NYC worlds, run through the real engine.

use gale_wasm::{simulate, CompareParams, ProposerSide, SimError, SimParams};

fn world(applicants: usize, seed: u64) -> SimParams {
    SimParams {
        applicants,
        seed,
        ..SimParams::default()
    }
}

// =============================================================================
// Determinism and stability
// =============================================================================

#[test]
fn the_same_seed_builds_the_same_world_and_the_same_matching() {
    let first = simulate(&world(500, 7)).unwrap();
    let second = simulate(&world(500, 7)).unwrap();

    assert_eq!(first, second);
    assert_eq!(first.summary.applicants, 500);
    assert_eq!(first.assignments.len(), 500);
    assert_eq!(first.fill_by_borough.len(), 5);
    assert_eq!(first.placed_by_status.len(), 3);
    assert!(first.summary.filled_seats <= first.summary.total_seats);
}

#[test]
fn every_seed_and_side_gives_a_matching_with_no_blocking_pairs() {
    for seed in 1..=20 {
        for proposer in [ProposerSide::Applicants, ProposerSide::Employers] {
            let params = SimParams {
                proposer,
                ..world(300, seed)
            };
            assert_eq!(simulate(&params).unwrap().summary.blocking_pairs, 0);
        }
    }
}

#[test]
fn more_seats_per_applicant_means_more_seats() {
    let scarce = simulate(&SimParams {
        seats_per_applicant: 0.5,
        ..world(1_000, 3)
    })
    .unwrap();
    let plenty = simulate(&SimParams {
        seats_per_applicant: 1.5,
        ..world(1_000, 3)
    })
    .unwrap();

    assert!(scarce.summary.total_seats >= 500 && scarce.summary.total_seats < 505);
    assert!(plenty.summary.total_seats >= 1_500 && plenty.summary.total_seats < 1_505);
}

// =============================================================================
// Switching the proposing side
// =============================================================================

#[test]
fn switching_the_proposer_moves_people_but_never_changes_who_is_placed() {
    // Given a 1,000-applicant world shown with schools proposing, diffed
    // against the applicants-proposing matching it replaced
    let params = SimParams {
        proposer: ProposerSide::Employers,
        compare: Some(CompareParams {
            proposer: ProposerSide::Applicants,
            hts_incentive: 0.0,
            excessed_priority: true,
        }),
        ..world(5_000, 7)
    };

    let result = simulate(&params).unwrap();
    let moved = result.policy_diff.expect("the proposer changed");

    // Then, by the rural hospitals theorem, nobody gains or loses a seat
    assert_eq!(moved.gained_count, 0);
    assert_eq!(moved.lost_count, 0);
    assert_eq!(moved.moved_count, result.summary.proposer_diff_count);
    assert!(moved.moved_count > 0, "seed 7 at 5,000 has a few movers");
    assert_eq!(moved.entries.len(), moved.moved_count);
}

#[test]
fn comparing_against_identical_settings_reports_no_diff() {
    let params = SimParams {
        compare: Some(CompareParams {
            proposer: ProposerSide::Applicants,
            hts_incentive: 0.0,
            excessed_priority: true,
        }),
        ..world(500, 7)
    };
    assert_eq!(simulate(&params).unwrap().policy_diff, None);
}

// =============================================================================
// Policies
// =============================================================================

#[test]
fn a_hard_to_staff_incentive_fills_more_hard_to_staff_seats() {
    // Given the default mild aversion to hard-to-staff schools
    let before = simulate(&world(1_000, 11)).unwrap();

    // When a +3 incentive is added, diffed against no incentive
    let after = simulate(&SimParams {
        hts_incentive: 3.0,
        compare: Some(CompareParams {
            proposer: ProposerSide::Applicants,
            hts_incentive: 0.0,
            excessed_priority: true,
        }),
        ..world(1_000, 11)
    })
    .unwrap();

    // Then hard-to-staff fill rises, and the diff names who moved
    assert!(
        after.summary.hts_fill_rate > before.summary.hts_fill_rate + 0.05,
        "{} -> {}",
        before.summary.hts_fill_rate,
        after.summary.hts_fill_rate
    );
    let moved = after.policy_diff.expect("the incentive changed");
    assert!(moved.moved_count + moved.gained_count + moved.lost_count > 0);
    assert!(moved.label.contains("HTS incentive 0.00 → 3.00"));

    // And the baseline rate in the diff is the one the plain run reports
    let hts = after.fill_by_hts.iter().find(|r| r.key == "hard_to_staff");
    assert_eq!(
        hts.and_then(|r| r.compare_rate),
        Some(before.summary.hts_fill_rate)
    );
}

#[test]
fn excessed_priority_places_more_excessed_teachers() {
    let rate = |excessed_priority| {
        let result = simulate(&SimParams {
            excessed_priority,
            ..world(1_000, 19)
        })
        .unwrap();
        result
            .placed_by_status
            .iter()
            .find(|r| r.key == "excessed")
            .unwrap()
            .rate
    };
    assert!(rate(true) > rate(false));
}

#[test]
fn no_swd_supply_leaves_swd_seats_empty() {
    let result = simulate(&SimParams {
        swd_share: 0.0,
        ..world(1_000, 5)
    })
    .unwrap();
    for row in result
        .fill_by_area
        .iter()
        .filter(|r| r.key.starts_with("swd"))
    {
        assert_eq!(row.filled, 0, "{}", row.label);
    }
}

#[test]
fn a_non_finite_parameter_is_rejected_by_name() {
    let params = SimParams {
        hts_incentive: f64::NAN,
        ..SimParams::default()
    };
    match simulate(&params) {
        Err(SimError::InvalidParams(msg)) => assert!(msg.contains("hts_incentive")),
        other => panic!("expected InvalidParams, got {other:?}"),
    }
}
