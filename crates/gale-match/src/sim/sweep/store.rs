//! Saving a sweep as a `sim_run` of kind `sweep`, and loading one back.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use gale_semantic::{Embedder, SemanticStore};
use gale_sim::{Level, WelfareWeights};
use gale_store::{NewSimRun, SimPolicy, SimResult, SimRun, SimRunId, SimRunKind};
use serde::{Deserialize, Serialize};

use super::{group_of, SweepParam, SweepPoint, SweepReport};
use crate::error::MatchError;
use crate::sim::report::{rows_of, summary_of};
use crate::sim::{PolicyRef, SimPolicyFile};

/// What a sweep's `sim_run.params_json` holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Params {
    params: Vec<SweepParam>,
    points: Vec<StoredPoint>,
    welfare_max: bool,
    welfare_weights: [f64; 2],
    teachers: usize,
    vacancies: usize,
    seats: u64,
    /// The embedder whose vectors gave semantic similarity.
    embedder: String,
}

/// A point's levels and `gale_sim` policy id; its metrics are rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct StoredPoint {
    params: BTreeMap<String, Level>,
    policy_id: String,
}

pub(super) fn save(
    store: &mut SemanticStore,
    policy: &SimPolicyFile,
    report: &SweepReport,
    embedder: &dyn Embedder,
    now: DateTime<Utc>,
) -> Result<SimRun, MatchError> {
    let weights = report.welfare_weights;
    let params = Params {
        params: report.params.clone(),
        points: report
            .points
            .iter()
            .map(|p| StoredPoint {
                params: p.params.clone(),
                policy_id: p.policy_id.clone(),
            })
            .collect(),
        welfare_max: report.welfare_max,
        welfare_weights: [weights.applicant, weights.school],
        teachers: report.teachers,
        vacancies: report.vacancies,
        seats: report.seats,
        embedder: embedder.model_name().to_string(),
    };
    let db = store.db_mut();
    let stored_policy = SimPolicy::insert(policy.name(), &policy.toml, db)?;
    let run = SimRun::insert(
        NewSimRun {
            kind: SimRunKind::Sweep,
            policy_id: stored_policy.id,
            baseline_policy_id: None,
            as_of: report.as_of,
            as_of_revision: report.as_of_revision,
            seed: report.seed,
            draws: report.draws,
            params: serde_json::to_value(&params)?,
            world_hash: report.world_hash.clone(),
            engine_version: report.engine_version.clone(),
            created_at: now,
        },
        db,
    )?;
    let rows: Vec<_> = report
        .points
        .iter()
        .flat_map(|p| rows_of("", Some(&group_of(&report.params, &p.params)), &p.summary))
        .collect();
    SimResult::insert(run.id, &rows, db)?;
    Ok(run)
}

/// The report of stored sweep `run`, from its rows.
pub(crate) fn load(store: &SemanticStore, run: SimRun) -> Result<SweepReport, MatchError> {
    let db = store.db();
    let id: SimRunId = run.id;
    if run.kind != SimRunKind::Sweep {
        return Err(MatchError::SimRunKind {
            run: id,
            kind: run.kind,
            expected: SimRunKind::Sweep,
        });
    }
    let params: Params = serde_json::from_value(run.params.clone())?;
    let policy = SimPolicy::get(run.policy_id, db)?
        .ok_or_else(|| MatchError::Corrupt(format!("sim run {id}: no policy {}", run.policy_id)))?;
    let rows = SimResult::list_for_run(id, db)?;
    let points = params
        .points
        .into_iter()
        .map(|p| {
            let group = group_of(&params.params, &p.params);
            let summary = summary_of("", Some(&group), &rows)?.ok_or_else(|| {
                MatchError::Corrupt(format!("sim sweep {id} has no results for {group}"))
            })?;
            Ok(SweepPoint {
                params: p.params,
                policy_id: p.policy_id,
                summary,
            })
        })
        .collect::<Result<_, MatchError>>()?;
    Ok(SweepReport {
        run: Some(id),
        policy: PolicyRef {
            name: policy.name,
            id: Some(policy.id),
        },
        as_of: run.as_of,
        as_of_revision: run.as_of_revision,
        teachers: params.teachers,
        vacancies: params.vacancies,
        seats: params.seats,
        world_hash: run.world_hash,
        seed: run.seed,
        draws: run.draws,
        welfare_max: params.welfare_max,
        welfare_weights: WelfareWeights {
            applicant: params.welfare_weights[0],
            school: params.welfare_weights[1],
        },
        engine_version: run.engine_version,
        params: params.params,
        points,
    })
}
