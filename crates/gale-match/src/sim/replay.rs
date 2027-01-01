//! Replaying a stored run: rerun it from what was stored and compare every
//! number bit for bit.

use gale_semantic::{Embedder, SemanticStore};
use gale_store::{SimDraw, SimResult, SimRunId};
use serde::Serialize;

use super::report::draw_rows;
use super::store::Stored;
use super::{load_world, report_of, runner_of, simulate, SimRequest};
use crate::error::MatchError;
use crate::pin::{AsOf, Pin};
use crate::sim::SimReport;

/// What a replay checked: every stored result and kept draw, bit for bit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReplayCheck {
    pub results: usize,
    pub draws: usize,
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
    let (world, _) = load_world(
        store,
        embedder,
        &pin,
        &request.policy,
        request.baseline.as_ref(),
    )?;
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
