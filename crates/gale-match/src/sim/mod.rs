//! Simulation runs on the graph: `gale sim run` and `gale sim show`.
//!
//! A run reads the market at a [`Pin`], turns it into a [`World`] under the
//! policy's match weights ([`world_of`]), and runs `gale_sim`'s Monte Carlo
//! over it: the applicant-optimal, school-optimal and welfare-max matchings
//! in every draw, under the policy and, on the same draws, a baseline. A
//! saved run stores both policy files verbatim, the pin, the seed, the
//! draws, the world hash and the engine version (`sim_run`), each metric
//! (`sim_result`), and with `keep_draws` the policy's matchings in every
//! draw (`sim_draw`).
//!
//! A sweep ([`run_sweep`]) runs a grid of knob overrides over one world,
//! every point on the same draws, and is stored as one run of kind `sweep`.
//! [`compare_sims`] compares two saved runs' kept draws applicant by
//! applicant and vacancy by vacancy, with the engine's `diff`.
//!
//! A replay re-reads the stored pin and policies, checks that the world
//! still hashes the same, reruns, and compares every stored number bit for
//! bit.
//!
//! The policy and the baseline must score pairs the same way (same match
//! weights and taste noise, so the same world); they may differ in the
//! simulation knobs (`[sim] hts_bonus`, `[school] excessed_priority`).

mod compare;
mod policy;
mod replay;
mod report;
mod store;
mod sweep;
mod world;

use chrono::{DateTime, Utc};
use gale_doe::{Market, MarketIssue};
use gale_semantic::{Embedder, SemanticStore};
use gale_sim::{ComparisonSummary, MonteCarlo, Run, WelfareWeights, World};
use gale_store::{SimRun, SimRunId, SimRunKind};
use serde::Serialize;

use crate::error::MatchError;
use crate::pin::{AsOf, Pin};
use crate::signals::Signals;

pub use compare::{
    compare_sims, ApplicantDiff, ComparedRun, DiffTotals, SimComparison, VacancyDiff,
};
pub use policy::{SimKnobs, SimPolicyFile};
pub use replay::{replay_sim, ReplayCheck};
pub use report::{BaselineReport, PolicyRef, SimReport};
pub use sweep::{run_sweep, SweepOutcome, SweepParam, SweepPoint, SweepReport, SweepRequest};
pub use world::world_of;

use store::{params_of, save, Stored};

/// What to simulate.
#[derive(Debug, Clone, PartialEq)]
pub struct SimRequest {
    pub as_of: AsOf,
    pub policy: SimPolicyFile,
    pub baseline: Option<SimPolicyFile>,
    pub seed: u64,
    pub draws: u32,
    /// Worker threads (0: one per CPU). Does not change results.
    pub jobs: usize,
    pub welfare_weights: WelfareWeights,
    /// Store each draw's matchings of the policy in `sim_draw`.
    pub keep_draws: bool,
    /// Store the run at all.
    pub save: bool,
}

/// A run's report and what reading the market reported.
#[derive(Debug, Clone, Serialize)]
pub struct SimOutcome {
    #[serde(flatten)]
    pub report: SimReport,
    pub issues: Vec<MarketIssue>,
}

/// Simulate `request` on `store`'s graph, and store the run if asked; `now`
/// stamps it.
pub fn run_sim(
    store: &mut SemanticStore,
    embedder: &dyn Embedder,
    request: &SimRequest,
    now: DateTime<Utc>,
) -> Result<SimOutcome, MatchError> {
    let pin = Pin::resolve(request.as_of, store.db())?;
    let (world, market) = load_world(
        store,
        embedder,
        &pin,
        &request.policy,
        request.baseline.as_ref(),
    )?;
    let runner = runner_of(request);
    let simulated = simulate(&world, &runner, request)?;
    let mut report = report_of(&world, &pin, request, &simulated);

    if request.save {
        let params = params_of(&report, embedder);
        let run = save(store, request, &report, &params, &simulated, now)?;
        report.run = Some(run.id);
        report.policy.id = Some(run.policy_id);
        if let Some(b) = &mut report.baseline {
            b.policy.id = run.baseline_policy_id;
        }
    }
    Ok(SimOutcome {
        report,
        issues: market.issues,
    })
}

/// A stored run's report, from its stored rows.
pub fn show_sim(store: &SemanticStore, id: SimRunId) -> Result<SimReport, MatchError> {
    Ok(Stored::load(store, id)?.report)
}

/// A saved run or sweep, as its report.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SavedSim {
    Run(Box<SimReport>),
    Sweep(Box<SweepReport>),
}

/// A stored run or sweep's report, from its stored rows.
pub fn show_saved(store: &SemanticStore, id: SimRunId) -> Result<SavedSim, MatchError> {
    let run = SimRun::get(id, store.db())?.ok_or(MatchError::SimRunNotFound(id))?;
    match run.kind {
        SimRunKind::Sweep => Ok(SavedSim::Sweep(Box::new(sweep::load_sweep(store, run)?))),
        _ => Ok(SavedSim::Run(Box::new(show_sim(store, id)?))),
    }
}

/// The policy's run, and the baseline's on the same draws with the
/// per-draw difference, if there was a baseline.
pub(super) struct Simulated {
    pub policy: Run,
    pub baseline: Option<(Run, ComparisonSummary)>,
}

/// The world at `pin` under `policy`, checked against `baseline`'s, and
/// the market it came from.
pub(super) fn load_world(
    store: &SemanticStore,
    embedder: &dyn Embedder,
    pin: &Pin,
    policy: &SimPolicyFile,
    baseline: Option<&SimPolicyFile>,
) -> Result<(World, Market), MatchError> {
    let snapshot = pin.snapshot(store.db())?;
    let market = Market::from_snapshot(&snapshot);
    let signals = Signals::load(&market, &snapshot.index(), store, embedder, pin.valid_ts)?;
    let on = pin.hiring_date();
    let world_under =
        |p: &SimPolicyFile| world_of(&market, &signals, &p.matching, p.knobs.taste_noise, on);
    let world = world_under(policy);
    if let Some(baseline) = baseline {
        if world_under(baseline) != world {
            return Err(MatchError::SimWorldsDiffer {
                policy: policy.name().to_string(),
                baseline: baseline.name().to_string(),
            });
        }
    }
    Ok((world, market))
}

pub(super) fn runner_of(request: &SimRequest) -> MonteCarlo {
    MonteCarlo {
        jobs: request.jobs,
        welfare_weights: request.welfare_weights,
        keep_draws: request.keep_draws,
        ..MonteCarlo::new(request.seed, request.draws)
    }
}

pub(super) fn simulate(
    world: &World,
    runner: &MonteCarlo,
    request: &SimRequest,
) -> Result<Simulated, MatchError> {
    let policy = request.policy.sim_policy();
    Ok(match &request.baseline {
        Some(baseline) => {
            let c = runner.compare(world, &baseline.sim_policy(), &policy)?;
            Simulated {
                policy: c.policy,
                baseline: Some((c.baseline, c.delta)),
            }
        }
        None => Simulated {
            policy: runner.run(world, &policy)?,
            baseline: None,
        },
    })
}

pub(super) fn report_of(
    world: &World,
    pin: &Pin,
    request: &SimRequest,
    simulated: &Simulated,
) -> SimReport {
    let run = &simulated.policy;
    let unsaved = |p: &SimPolicyFile| PolicyRef {
        name: p.name().to_string(),
        id: None,
    };
    let baseline = match (&simulated.baseline, &request.baseline) {
        (Some((run, delta)), Some(b)) => Some(BaselineReport {
            policy: unsaved(b),
            policy_id: run.key.policy_id.clone(),
            summary: run.summary.clone(),
            delta: delta.clone(),
        }),
        _ => None,
    };
    SimReport {
        run: None,
        policy: unsaved(&request.policy),
        as_of: pin.valid_ts,
        as_of_revision: pin.revision,
        teachers: world.teachers.len(),
        vacancies: world.schools.len(),
        seats: world.seats.iter().map(|&s| u64::from(s)).sum(),
        keep_draws: request.keep_draws,
        key: run.key.clone(),
        summary: run.summary.clone(),
        baseline,
    }
}

#[cfg(test)]
mod tests;
