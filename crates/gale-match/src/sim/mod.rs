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
//! A replay re-reads the stored pin and policies, checks that the world
//! still hashes the same, reruns, and compares every stored number bit for
//! bit.
//!
//! The policy and the baseline must score pairs the same way (same match
//! weights and taste noise, so the same world); they may differ in the
//! simulation knobs (`[sim] hts_bonus`, `[school] excessed_priority`).

mod policy;
mod report;
mod world;

use chrono::{DateTime, Utc};
use gale_doe::{Market, MarketIssue};
use gale_semantic::{Embedder, SemanticStore};
use gale_sim::{ComparisonSummary, MonteCarlo, Run, RunKey, WelfareWeights, World};
use gale_store::{NewSimRun, SimDraw, SimPolicy, SimResult, SimRun, SimRunId, SimRunKind};
use serde::Serialize;

use crate::error::MatchError;
use crate::pin::{AsOf, Pin};
use crate::signals::Signals;

pub use policy::{SimKnobs, SimPolicyFile};
pub use report::{BaselineReport, PolicyRef, SimReport};
pub use world::world_of;

use report::{draw_rows, summary_of, Params};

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

/// What a replay checked: every stored result and kept draw, bit for bit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReplayCheck {
    pub results: usize,
    pub draws: usize,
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
    let (world, market) = load_world(store, embedder, &pin, request)?;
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

/// Rerun stored run `id` from its pin, policies, seed and draws on `jobs`
/// threads, and check that every result (and kept draw) is bit-for-bit the
/// stored one. Returns the stored report and what was compared.
pub fn replay_sim(
    store: &SemanticStore,
    embedder: &dyn Embedder,
    id: SimRunId,
    jobs: usize,
) -> Result<(SimReport, ReplayCheck), MatchError> {
    let stored = Stored::load(store, id)?;
    let request = SimRequest {
        as_of: AsOf::Revision(stored.run.as_of_revision),
        policy: stored.policy.clone(),
        baseline: stored.baseline.clone(),
        seed: stored.run.seed,
        draws: stored.run.draws,
        jobs,
        welfare_weights: stored.params.weights(),
        keep_draws: stored.params.keep_draws,
        save: false,
    };
    let pin = Pin {
        revision: stored.run.as_of_revision,
        valid_ts: stored.run.as_of,
    };
    let (world, _) = load_world(store, embedder, &pin, &request)?;
    let world_hash = gale_sim::world_hash(&world);
    if world_hash != stored.run.world_hash {
        return Err(MatchError::SimWorldChanged {
            run: id,
            stored: stored.run.world_hash.clone(),
            now: world_hash,
        });
    }
    let simulated = simulate(&world, &runner_of(&request), &request)?;
    let fresh = report_of(&world, &pin, &request, &simulated);

    let mut differences = Vec::new();
    if fresh.key.engine_version != stored.run.engine_version {
        differences.push(format!(
            "engine version: stored {}, now {}",
            stored.run.engine_version, fresh.key.engine_version
        ));
    }
    let rows = fresh.rows();
    let stored_rows = SimResult::list_for_run(id, store.db())?;
    if rows.len() != stored_rows.len() {
        differences.push(format!(
            "results: stored {}, now {}",
            stored_rows.len(),
            rows.len()
        ));
    }
    for (new, old) in rows.iter().zip(&stored_rows) {
        let bits = |x: Option<f64>| x.map(f64::to_bits);
        let same = new.matching == old.matching
            && new.metric == old.metric
            && new.mean.to_bits() == old.mean.to_bits()
            && bits(new.lo) == bits(old.lo)
            && bits(new.hi) == bits(old.hi);
        if !same {
            differences.push(format!(
                "{} {}: stored {}, now {}",
                old.matching, old.metric, old.mean, new.mean
            ));
        }
    }
    let draws: Vec<_> = simulated
        .policy
        .draws
        .iter()
        .flatten()
        .flat_map(|d| draw_rows(d).into_iter().map(move |(m, a)| (d.draw, m, a)))
        .collect();
    let stored_draws = SimDraw::list_for_run(id, store.db())?;
    if draws.len() != stored_draws.len() {
        differences.push(format!(
            "kept draws: stored {}, now {}",
            stored_draws.len(),
            draws.len()
        ));
    }
    for ((draw, matching, assignments), old) in draws.iter().zip(&stored_draws) {
        if (*draw, *matching, assignments) != (old.draw, old.matching, &old.assignments) {
            differences.push(format!(
                "draw {} {}: assignments differ",
                old.draw, old.matching
            ));
        }
    }
    if !differences.is_empty() {
        return Err(MatchError::ReplayMismatch {
            run: id,
            differences,
        });
    }
    Ok((
        stored.report,
        ReplayCheck {
            results: stored_rows.len(),
            draws: stored_draws.len(),
        },
    ))
}

/// The policy's run, and the baseline's on the same draws with the
/// per-draw difference, if there was a baseline.
struct Simulated {
    policy: Run,
    baseline: Option<(Run, ComparisonSummary)>,
}

/// The world at `pin` under the request's policy, checked against the
/// baseline's, and the market it came from.
fn load_world(
    store: &SemanticStore,
    embedder: &dyn Embedder,
    pin: &Pin,
    request: &SimRequest,
) -> Result<(World, Market), MatchError> {
    let snapshot = pin.snapshot(store.db())?;
    let market = Market::from_snapshot(&snapshot);
    let signals = Signals::load(&market, &snapshot.index(), store, embedder, pin.valid_ts)?;
    let on = pin.hiring_date();
    let world_under =
        |p: &SimPolicyFile| world_of(&market, &signals, &p.matching, p.knobs.taste_noise, on);
    let world = world_under(&request.policy);
    if let Some(baseline) = &request.baseline {
        if world_under(baseline) != world {
            return Err(MatchError::SimWorldsDiffer {
                policy: request.policy.name().to_string(),
                baseline: baseline.name().to_string(),
            });
        }
    }
    Ok((world, market))
}

fn runner_of(request: &SimRequest) -> MonteCarlo {
    MonteCarlo {
        jobs: request.jobs,
        welfare_weights: request.welfare_weights,
        keep_draws: request.keep_draws,
        ..MonteCarlo::new(request.seed, request.draws)
    }
}

fn simulate(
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

fn report_of(world: &World, pin: &Pin, request: &SimRequest, simulated: &Simulated) -> SimReport {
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

fn params_of(report: &SimReport, embedder: &dyn Embedder) -> Params {
    let weights = report.key.welfare_weights;
    Params {
        policy_id: report.key.policy_id.clone(),
        baseline_policy_id: report.baseline.as_ref().map(|b| b.policy_id.clone()),
        welfare_max: report.key.welfare_max,
        welfare_weights: [weights.applicant, weights.school],
        keep_draws: report.keep_draws,
        teachers: report.teachers,
        vacancies: report.vacancies,
        seats: report.seats,
        embedder: embedder.model_name().to_string(),
    }
}

fn save(
    store: &mut SemanticStore,
    request: &SimRequest,
    report: &SimReport,
    params: &Params,
    simulated: &Simulated,
    now: DateTime<Utc>,
) -> Result<SimRun, MatchError> {
    let db = store.db_mut();
    let policy = SimPolicy::insert(request.policy.name(), &request.policy.toml, db)?;
    let baseline = request
        .baseline
        .as_ref()
        .map(|b| SimPolicy::insert(b.name(), &b.toml, db))
        .transpose()?;
    let run = SimRun::insert(
        NewSimRun {
            kind: SimRunKind::Run,
            policy_id: policy.id,
            baseline_policy_id: baseline.map(|b| b.id),
            as_of: report.as_of,
            as_of_revision: report.as_of_revision,
            seed: report.key.seed,
            draws: report.key.draws,
            params: serde_json::to_value(params)?,
            world_hash: report.key.world_hash.clone(),
            engine_version: report.key.engine_version.clone(),
            created_at: now,
        },
        db,
    )?;
    SimResult::insert(run.id, &report.rows(), db)?;
    if let Some(draws) = &simulated.policy.draws {
        let tx = db.conn().unchecked_transaction()?;
        for draw in draws {
            for (matching, assignments) in draw_rows(draw) {
                SimDraw::insert(run.id, draw.draw, matching, &assignments, db)?;
            }
        }
        tx.commit()?;
    }
    Ok(run)
}

/// A stored run, its policies and parameters, and the report they make.
struct Stored {
    run: SimRun,
    policy: SimPolicyFile,
    baseline: Option<SimPolicyFile>,
    params: Params,
    report: SimReport,
}

impl Stored {
    fn load(store: &SemanticStore, id: SimRunId) -> Result<Self, MatchError> {
        let db = store.db();
        let run = SimRun::get(id, db)?.ok_or(MatchError::SimRunNotFound(id))?;
        let params: Params = serde_json::from_value(run.params.clone())?;
        let policy_row = |pid| {
            SimPolicy::get(pid, db)?
                .ok_or_else(|| MatchError::Corrupt(format!("sim run {id}: no policy {pid}")))
        };
        let policy_stored = policy_row(run.policy_id)?;
        let baseline_stored = run.baseline_policy_id.map(policy_row).transpose()?;
        let rows = SimResult::list_for_run(id, db)?;
        let summary = summary_of("", &rows)?
            .ok_or_else(|| MatchError::Corrupt(format!("sim run {id} has no results")))?;
        let baseline_report = match (&baseline_stored, &params.baseline_policy_id) {
            (Some(b), Some(policy_id)) => {
                let missing = || MatchError::Corrupt(format!("sim run {id}: no baseline results"));
                Some(BaselineReport {
                    policy: PolicyRef {
                        name: b.name.clone(),
                        id: Some(b.id),
                    },
                    policy_id: policy_id.clone(),
                    summary: summary_of("baseline.", &rows)?.ok_or_else(missing)?,
                    delta: summary_of("delta.", &rows)?.ok_or_else(missing)?,
                })
            }
            _ => None,
        };
        let report = SimReport {
            run: Some(run.id),
            policy: PolicyRef {
                name: policy_stored.name.clone(),
                id: Some(policy_stored.id),
            },
            as_of: run.as_of,
            as_of_revision: run.as_of_revision,
            teachers: params.teachers,
            vacancies: params.vacancies,
            seats: params.seats,
            keep_draws: params.keep_draws,
            key: RunKey {
                world_hash: run.world_hash.clone(),
                policy_id: params.policy_id.clone(),
                seed: run.seed,
                draws: run.draws,
                welfare_max: params.welfare_max,
                welfare_weights: params.weights(),
                engine_version: run.engine_version.clone(),
            },
            summary,
            baseline: baseline_report,
        };
        Ok(Self {
            policy: SimPolicyFile::from_toml(&policy_stored.toml)?,
            baseline: baseline_stored
                .map(|b| SimPolicyFile::from_toml(&b.toml))
                .transpose()?,
            run,
            params,
            report,
        })
    }
}

#[cfg(test)]
mod tests;
