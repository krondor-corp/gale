//! Parameter sweeps on the graph: `gale sim sweep`.
//!
//! A sweep reads the market at a [`Pin`] once, turns it into a [`World`]
//! under the base policy's match weights, and runs `gale_sim`'s Monte Carlo
//! at every point of a [`Grid`] of [`gale_sim::PolicyDelta`]s over the base
//! policy's knobs. Every point uses the same seed, so the same draws: the
//! differences between points come from the policy alone.
//!
//! A saved sweep is one `sim_run` of kind `sweep`: the base policy file,
//! the pin, seed, draws, world hash and engine version, and in
//! `params_json` the swept parameters and each point's levels and
//! `gale_sim` policy id. Each point's metrics are `sim_result` rows in
//! group (`grp`) `name=level[,name=level…]`.

mod csv;
mod store;

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use gale_doe::MarketIssue;
use gale_semantic::{Embedder, SemanticStore};
use gale_sim::{ComparisonSummary, Grid, Level, MonteCarlo, WelfareWeights};
use gale_store::{Revision, SimRunId};
use serde::{Deserialize, Serialize};

use super::{load_world, PolicyRef, SimPolicyFile};
use crate::error::MatchError;
use crate::pin::{AsOf, Pin};

pub(super) use store::load as load_sweep;

/// What to sweep.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepRequest {
    pub as_of: AsOf,
    /// The base policy: its match weights make the world, its knobs are
    /// what each point's overrides apply to.
    pub policy: SimPolicyFile,
    pub grid: Grid,
    pub seed: u64,
    pub draws: u32,
    /// Worker threads (0: one per CPU). Does not change results.
    pub jobs: usize,
    /// Solve for the welfare-max matching in every draw of every point.
    pub welfare_max: bool,
    pub welfare_weights: WelfareWeights,
    /// Store the sweep at all.
    pub save: bool,
}

/// A sweep: what was run, on what, and each point's metrics.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SweepReport {
    /// The stored run, if it was saved.
    pub run: Option<SimRunId>,
    pub policy: PolicyRef,
    /// Valid time the world was read at.
    pub as_of: DateTime<Utc>,
    /// Store revision the world was read at.
    pub as_of_revision: Revision,
    pub teachers: usize,
    pub vacancies: usize,
    pub seats: u64,
    pub world_hash: String,
    pub seed: u64,
    pub draws: u32,
    pub welfare_max: bool,
    pub welfare_weights: WelfareWeights,
    pub engine_version: String,
    /// The swept parameters, in grid order (the first varies slowest).
    pub params: Vec<SweepParam>,
    /// One point per grid point, in grid order.
    pub points: Vec<SweepPoint>,
}

/// One swept parameter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepParam {
    /// The policy key, such as `hts_bonus`.
    pub name: String,
    /// What `--param` said, such as `hts_bonus=0:4:0.5`.
    pub spec: String,
}

/// One grid point: each parameter's level, and the run there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SweepPoint {
    pub params: BTreeMap<String, Level>,
    /// `gale_sim`'s id of the point's knobs.
    pub policy_id: String,
    pub summary: ComparisonSummary,
}

/// A sweep's report and what reading the market reported.
#[derive(Debug, Clone, Serialize)]
pub struct SweepOutcome {
    #[serde(flatten)]
    pub report: SweepReport,
    pub issues: Vec<MarketIssue>,
}

/// Sweep `request` on `store`'s graph, and store it if asked; `now` stamps
/// it.
pub fn run_sweep(
    store: &mut SemanticStore,
    embedder: &dyn Embedder,
    request: &SweepRequest,
    now: DateTime<Utc>,
) -> Result<SweepOutcome, MatchError> {
    let pin = Pin::resolve(request.as_of, store.db())?;
    let (world, market) = load_world(store, embedder, &pin, &request.policy, None)?;
    let runner = MonteCarlo {
        jobs: request.jobs,
        welfare_max: request.welfare_max,
        welfare_weights: request.welfare_weights,
        ..MonteCarlo::new(request.seed, request.draws)
    };
    let runs = runner.sweep(&world, &request.policy.sim_policy(), &request.grid)?;
    let params: Vec<SweepParam> = request
        .grid
        .axes()
        .iter()
        .map(|a| SweepParam {
            name: a.name.clone(),
            spec: a.spec.clone(),
        })
        .collect();
    let points = request
        .grid
        .points()
        .into_iter()
        .zip(&runs)
        .map(|(point, run)| SweepPoint {
            params: params
                .iter()
                .map(|p| p.name.clone())
                .zip(point.levels)
                .collect(),
            policy_id: run.key.policy_id.clone(),
            summary: run.summary.clone(),
        })
        .collect();
    let key = gale_sim::RunKey::new(&world, &request.policy.sim_policy(), &runner);
    let mut report = SweepReport {
        run: None,
        policy: PolicyRef {
            name: request.policy.name().to_string(),
            id: None,
        },
        as_of: pin.valid_ts,
        as_of_revision: pin.revision,
        teachers: world.teachers.len(),
        vacancies: world.schools.len(),
        seats: world.seats.iter().map(|&s| u64::from(s)).sum(),
        world_hash: key.world_hash,
        seed: key.seed,
        draws: key.draws,
        welfare_max: key.welfare_max,
        welfare_weights: key.welfare_weights,
        engine_version: key.engine_version,
        params,
        points,
    };
    if request.save {
        let run = store::save(store, &request.policy, &report, embedder, now)?;
        report.run = Some(run.id);
        report.policy.id = Some(run.policy_id);
    }
    Ok(SweepOutcome {
        report,
        issues: market.issues,
    })
}

/// A point's `sim_result` group: `name=level` per parameter, in `params`
/// order, joined by commas.
fn group_of(params: &[SweepParam], levels: &BTreeMap<String, Level>) -> String {
    params
        .iter()
        .map(|p| match levels.get(&p.name) {
            Some(level) => format!("{}={level}", p.name),
            None => format!("{}=", p.name),
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests;
