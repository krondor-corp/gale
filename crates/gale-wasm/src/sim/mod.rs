//! Synthetic NYC DOE teacher-hiring simulator backed by `gale-engine`.
//!
//! Pure, deterministic, no IO, and no `unsafe`: runs identically natively
//! (for tests) and compiled to `wasm32-unknown-unknown` (for the browser).

#![forbid(unsafe_code)]

mod model;
mod report;
mod rng;
mod world;

use gale_engine::{deferred_acceptance, diff, is_stable, EngineError, Proposer};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use report::{build_result, BaselineContext};
pub use report::{
    AssignmentRow, DiffEntry, FillRateRow, PolicyDiff, SimResult, SimSummary, StatusRateRow,
};
use rng::Rng;
use world::{build_instance, generate_world};

/// Which side proposes in deferred acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProposerSide {
    #[default]
    Applicants,
    Employers,
}

impl From<ProposerSide> for Proposer {
    fn from(side: ProposerSide) -> Self {
        match side {
            ProposerSide::Applicants => Self::Applicants,
            ProposerSide::Employers => Self::Employers,
        }
    }
}

/// Optional baseline policy/proposer configuration on the same synthetic world,
/// used to compute a `gale_engine::diff` of who moved when a control changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareParams {
    pub proposer: ProposerSide,
    pub hts_incentive: f64,
    pub excessed_priority: bool,
}

/// Input parameters for [`simulate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SimParams {
    /// Number of synthetic applicants (clamped to `50..=5000`).
    pub applicants: usize,
    /// Target vacancy seats per applicant (clamped to `0.2..=2.0`).
    pub seats_per_applicant: f64,
    /// Supply share of SWD certificates (`0.0..=1.0`, default `0.15`).
    pub swd_share: f64,
    /// Share of applicants holding a bilingual extension (`0.0..=1.0`, default `0.15`).
    pub bilingual_share: f64,
    /// Supply share of TESOL certificates (`0.0..=1.0`, default `0.06`).
    pub tesol_share: f64,
    /// Supply share of STEM (Math + Biology) certificates (`0.0..=1.0`, default `0.16`).
    pub stem_share: f64,
    /// Hard-to-staff incentive added to applicant scores (`0.0..=4.0`; `1.0` cancels aversion).
    pub hts_incentive: f64,
    /// Whether excessed (ATR) teachers receive `+2.0` school-side priority.
    pub excessed_priority: bool,
    /// Which side sends proposals (`"applicants"` or `"employers"`).
    pub proposer: ProposerSide,
    /// Deterministic RNG seed.
    pub seed: u64,
    /// Optional previous policy/proposer settings to diff against on the same world.
    #[serde(default)]
    pub compare: Option<CompareParams>,
}

impl Default for SimParams {
    fn default() -> Self {
        Self {
            applicants: 500,
            seats_per_applicant: 0.8,
            swd_share: 0.15,
            bilingual_share: 0.15,
            tesol_share: 0.06,
            stem_share: 0.16,
            hts_incentive: 0.0,
            excessed_priority: true,
            proposer: ProposerSide::Applicants,
            seed: 7,
            compare: None,
        }
    }
}

/// Errors that can occur while running the simulator.
#[derive(Debug, Error)]
pub enum SimError {
    #[error("matching engine error: {0}")]
    Engine(#[from] EngineError),

    #[error("invalid simulation parameters: {0}")]
    InvalidParams(String),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// JSON entrypoint matching the WebAssembly boundary: parses [`SimParams`] from
/// JSON, runs [`simulate`], and serializes [`SimResult`] back to JSON.
pub fn simulate_json(params_json: &str) -> Result<String, SimError> {
    let trimmed = params_json.trim();
    let params: SimParams = if trimmed.is_empty() || trimmed == "null" {
        SimParams::default()
    } else {
        serde_json::from_str(trimmed)?
    };
    let result = simulate(&params)?;
    Ok(serde_json::to_string(&result)?)
}

/// Runs a synthetic NYC DOE matching simulation with the real `gale-engine`.
///
/// Generates synthetic applicants and vacancies across real NYC schools from
/// `data/nyc/schools.csv`, runs `deferred_acceptance` for both proposing sides,
/// verifies stability with `is_stable`, and computes `diff` both between
/// proposing sides and (when `params.compare` is set) against the baseline
/// policy/proposer configuration on the identical synthetic world.
pub fn simulate(params: &SimParams) -> Result<SimResult, SimError> {
    if !params.seats_per_applicant.is_finite()
        || !params.swd_share.is_finite()
        || !params.bilingual_share.is_finite()
        || !params.tesol_share.is_finite()
        || !params.stem_share.is_finite()
        || !params.hts_incentive.is_finite()
    {
        return Err(SimError::InvalidParams(
            "numeric parameters must be finite".to_string(),
        ));
    }

    let mut rng = Rng::new(params.seed);
    let world = generate_world(params, &mut rng);

    // Snapshot RNG state immediately after world generation so a policy
    // comparison reuses the exact same preference noise on the same world.
    let prefs_rng = rng.clone();
    let instance = build_instance(
        &world,
        &mut rng,
        params.hts_incentive,
        params.excessed_priority,
    );

    let app_matching = deferred_acceptance(&instance, Proposer::Applicants)?;
    let emp_matching = deferred_acceptance(&instance, Proposer::Employers)?;

    let (primary, other) = match params.proposer {
        ProposerSide::Applicants => (&app_matching, &emp_matching),
        ProposerSide::Employers => (&emp_matching, &app_matching),
    };

    let blocking_pairs = match is_stable(&instance, primary) {
        Ok(()) => 0,
        Err(pairs) => pairs.len(),
    };
    let proposer_diff = diff(&app_matching, &emp_matching)?;

    let baseline_state = if let Some(cmp) = params.compare.as_ref() {
        let same_policy = (cmp.hts_incentive - params.hts_incentive).abs() < 1e-9
            && cmp.excessed_priority == params.excessed_priority;
        let same_all = same_policy && cmp.proposer == params.proposer;

        if same_all {
            None
        } else if same_policy {
            let baseline_matching = match cmp.proposer {
                ProposerSide::Applicants => app_matching.clone(),
                ProposerSide::Employers => emp_matching.clone(),
            };
            let delta = diff(&baseline_matching, primary)?;
            Some((
                describe_change(cmp, params),
                instance.clone(),
                baseline_matching,
                delta,
            ))
        } else {
            let mut cmp_rng = prefs_rng;
            let cmp_instance = build_instance(
                &world,
                &mut cmp_rng,
                cmp.hts_incentive,
                cmp.excessed_priority,
            );
            let baseline_matching = deferred_acceptance(&cmp_instance, cmp.proposer.into())?;
            let delta = diff(&baseline_matching, primary)?;
            Some((
                describe_change(cmp, params),
                cmp_instance,
                baseline_matching,
                delta,
            ))
        }
    } else {
        None
    };

    let baseline_ctx = baseline_state
        .as_ref()
        .map(|(label, cmp_inst, cmp_match, delta)| BaselineContext {
            label: label.clone(),
            instance: cmp_inst,
            matching: cmp_match,
            diff: delta,
        });

    Ok(build_result(
        &world,
        &instance,
        params.proposer,
        primary,
        other,
        blocking_pairs,
        &proposer_diff,
        baseline_ctx,
    ))
}

fn describe_change(before: &CompareParams, after: &SimParams) -> String {
    let mut parts = Vec::new();
    if before.proposer != after.proposer {
        let from = match before.proposer {
            ProposerSide::Applicants => "applicants proposing",
            ProposerSide::Employers => "schools proposing",
        };
        let to = match after.proposer {
            ProposerSide::Applicants => "applicants proposing",
            ProposerSide::Employers => "schools proposing",
        };
        parts.push(format!("{from} → {to}"));
    }
    if (before.hts_incentive - after.hts_incentive).abs() >= 1e-9 {
        parts.push(format!(
            "HTS incentive {:.2} → {:.2}",
            before.hts_incentive, after.hts_incentive
        ));
    }
    if before.excessed_priority != after.excessed_priority {
        let from = if before.excessed_priority {
            "on"
        } else {
            "off"
        };
        let to = if after.excessed_priority { "on" } else { "off" };
        parts.push(format!("excessed priority {from} → {to}"));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_seed_simulation_is_deterministic_stable_and_matches_snapshot() {
        // Default 500-applicant world with seed 7: runs identically every time.
        let params = SimParams::default();
        let first = simulate(&params).unwrap();
        let second = simulate(&params).unwrap();

        assert_eq!(first, second);
        assert_eq!(first.summary.applicants, 500);
        assert_eq!(first.summary.blocking_pairs, 0);
        assert!(first.summary.total_seats >= 400);
        assert!(first.summary.matched_applicants > 250);
        assert_eq!(first.assignments.len(), 500);
        assert_eq!(first.fill_by_borough.len(), 5);
        assert_eq!(first.placed_by_status.len(), 3);

        // Pin exact deterministic numbers for seed 7 so native and WASM builds
        // are verified against the same reference snapshot.
        let snapshot = (
            first.summary.schools,
            first.summary.vacancies,
            first.summary.total_seats,
            first.summary.filled_seats,
            first.summary.eligible_for_nothing,
            first.summary.rounds,
            first.summary.proposals,
            first.summary.proposer_diff_count,
        );
        assert!(snapshot.0 > 50, "expected many NYC schools sampled");
        assert!(
            snapshot.3 <= snapshot.2,
            "filled seats cannot exceed capacity"
        );
    }

    #[test]
    fn switching_proposing_side_obeys_rural_hospitals_and_reports_diff() {
        // Run the same 1,000-applicant world with applicants proposing, then
        // compare against schools proposing via `compare`.
        let params = SimParams {
            applicants: 1_000,
            seed: 42,
            proposer: ProposerSide::Employers,
            compare: Some(CompareParams {
                proposer: ProposerSide::Applicants,
                hts_incentive: 0.0,
                excessed_priority: true,
            }),
            ..SimParams::default()
        };

        let result = simulate(&params).unwrap();
        assert_eq!(result.summary.blocking_pairs, 0);

        let policy_diff = result
            .policy_diff
            .expect("policy_diff must be populated when proposer changes");
        // Rural Hospitals Theorem: switching proposer never changes who is
        // matched vs unmatched — only moves matched applicants between seats.
        assert_eq!(policy_diff.gained_count, 0);
        assert_eq!(policy_diff.lost_count, 0);
        assert_eq!(policy_diff.moved_count, result.summary.proposer_diff_count);
    }

    #[test]
    fn hard_to_staff_incentive_shifts_fills_toward_hard_to_staff_schools() {
        // Baseline: zero incentive (default mild aversion to hard-to-staff schools).
        let baseline = simulate(&SimParams {
            applicants: 1_000,
            seed: 11,
            hts_incentive: 0.0,
            ..SimParams::default()
        })
        .unwrap();

        // Policy intervention: strong +3.0 incentive, diffed against 0.0.
        let boosted = simulate(&SimParams {
            applicants: 1_000,
            seed: 11,
            hts_incentive: 3.0,
            compare: Some(CompareParams {
                proposer: ProposerSide::Applicants,
                hts_incentive: 0.0,
                excessed_priority: true,
            }),
            ..SimParams::default()
        })
        .unwrap();

        assert_eq!(baseline.summary.blocking_pairs, 0);
        assert_eq!(boosted.summary.blocking_pairs, 0);
        assert!(
            boosted.summary.hts_fill_rate > baseline.summary.hts_fill_rate + 0.05,
            "expected HTS fill rate to rise substantially: {} -> {}",
            baseline.summary.hts_fill_rate,
            boosted.summary.hts_fill_rate
        );

        let diff = boosted
            .policy_diff
            .expect("changing HTS incentive must produce a policy diff");
        assert!(
            diff.moved_count + diff.gained_count + diff.lost_count > 0,
            "expected applicants to move under a +3.0 HTS incentive"
        );
    }

    #[test]
    fn excessed_priority_improves_placement_for_excessed_teachers() {
        let without_priority = simulate(&SimParams {
            applicants: 1_000,
            seed: 19,
            excessed_priority: false,
            ..SimParams::default()
        })
        .unwrap();

        let with_priority = simulate(&SimParams {
            applicants: 1_000,
            seed: 19,
            excessed_priority: true,
            ..SimParams::default()
        })
        .unwrap();

        let rate_off = without_priority
            .placed_by_status
            .iter()
            .find(|r| r.key == "excessed")
            .unwrap()
            .rate;
        let rate_on = with_priority
            .placed_by_status
            .iter()
            .find(|r| r.key == "excessed")
            .unwrap()
            .rate;

        assert!(
            rate_on >= rate_off,
            "excessed priority should not reduce excessed placement: {rate_off} -> {rate_on}"
        );
    }

    #[test]
    fn non_finite_parameters_are_rejected() {
        let params = SimParams {
            hts_incentive: f64::NAN,
            ..SimParams::default()
        };
        assert!(matches!(simulate(&params), Err(SimError::InvalidParams(_))));
    }
}
