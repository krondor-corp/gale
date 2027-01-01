//! Synthetic NYC DOE teacher-hiring simulator backed by `gale-engine`.
//!
//! Pure, deterministic, no IO, and no `unsafe`: runs identically natively
//! (for tests) and compiled to `wasm32-unknown-unknown` (for the browser).

#![forbid(unsafe_code)]

mod model;
mod params;
mod report;
mod rng;
mod schools;
mod world;

use gale_engine::{deferred_acceptance, diff, is_stable, EngineError, Proposer};
use thiserror::Error;

use params::describe_change;
pub use params::{CompareParams, ProposerSide, SimParams};
use report::{build_result, Baseline, Run};
pub use report::{
    AssignmentRow, DiffEntry, FillRateRow, Placement, PolicyDiff, SimResult, SimSummary,
    StatusRateRow,
};
use rng::Rng;
use world::{build_instance, generate_world};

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

/// JSON entrypoint matching the WebAssembly boundary: parses [`SimParams`]
/// (missing fields take defaults; empty or `null` means all defaults), runs
/// [`simulate`], and serializes the [`SimResult`].
pub fn simulate_json(params_json: &str) -> Result<String, SimError> {
    let trimmed = params_json.trim();
    let params: SimParams = if trimmed.is_empty() || trimmed == "null" {
        SimParams::default()
    } else {
        serde_json::from_str(trimmed)?
    };
    Ok(serde_json::to_string(&simulate(&params)?)?)
}

/// Runs a synthetic NYC DOE matching simulation with the real `gale-engine`.
///
/// Generates synthetic applicants and vacancies across real NYC schools from
/// `data/nyc/schools.csv`, runs `deferred_acceptance` with both sides
/// proposing, checks the shown matching with `is_stable`, and `diff`s the two
/// sides. When `params.compare` is set, it also matches the same world under
/// the baseline settings and `diff`s that against the shown matching.
pub fn simulate(params: &SimParams) -> Result<SimResult, SimError> {
    if let Some(field) = params.non_finite_field() {
        return Err(SimError::InvalidParams(format!("{field} must be finite")));
    }

    let mut rng = Rng::new(params.seed);
    let world = generate_world(params, &mut rng);

    // The RNG state after the world is built: a baseline re-scores the same
    // world with exactly the same preference noise.
    let mut prefs_rng = rng.clone();
    let instance = build_instance(
        &world,
        &mut rng,
        params.hts_incentive,
        params.excessed_priority,
    );

    let by_applicants = deferred_acceptance(&instance, Proposer::Applicants)?;
    let by_employers = deferred_acceptance(&instance, Proposer::Employers)?;
    let pick = |side| match side {
        ProposerSide::Applicants => &by_applicants,
        ProposerSide::Employers => &by_employers,
    };
    let primary = pick(params.proposer);
    let other = pick(match params.proposer {
        ProposerSide::Applicants => ProposerSide::Employers,
        ProposerSide::Employers => ProposerSide::Applicants,
    });

    let blocking_pairs = is_stable(&instance, primary).map_or_else(|pairs| pairs.len(), |()| 0);
    let proposer_diff = diff(&by_applicants, &by_employers)?;

    // The baseline: the same instance if only the proposer changed, else the
    // world re-scored under the baseline's policies.
    let cmp = params
        .compare
        .as_ref()
        .filter(|cmp| !(cmp.same_policy(params) && cmp.proposer == params.proposer));
    let baseline_instance = match cmp {
        Some(cmp) if !cmp.same_policy(params) => Some(build_instance(
            &world,
            &mut prefs_rng,
            cmp.hts_incentive,
            cmp.excessed_priority,
        )),
        _ => None,
    };
    let baseline_run = match cmp {
        Some(cmp) => {
            let inst = baseline_instance.as_ref().unwrap_or(&instance);
            let matching = deferred_acceptance(inst, cmp.proposer.into())?;
            let delta = diff(&matching, primary)?;
            Some((describe_change(cmp, params), inst, matching, delta))
        }
        None => None,
    };
    let baseline = baseline_run
        .as_ref()
        .map(|(label, instance, matching, diff)| Baseline {
            label: label.clone(),
            instance,
            matching,
            diff,
        });

    let run = Run {
        world: &world,
        instance: &instance,
        proposer: params.proposer,
        primary,
        other,
        blocking_pairs,
    };
    Ok(build_result(&run, &proposer_diff, baseline))
}
