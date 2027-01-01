//! Saving a run to the `sim_*` tables, and loading one back.

use chrono::{DateTime, Utc};
use gale_semantic::{Embedder, SemanticStore};
use gale_sim::RunKey;
use gale_store::{NewSimRun, SimDraw, SimPolicy, SimResult, SimRun, SimRunId, SimRunKind};

use super::report::{draw_rows, summary_of, Params};
use super::{BaselineReport, PolicyRef, SimPolicyFile, SimReport, SimRequest, Simulated};
use crate::error::MatchError;

pub(super) fn params_of(report: &SimReport, embedder: &dyn Embedder) -> Params {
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

pub(super) fn save(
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
pub(super) struct Stored {
    pub run: SimRun,
    pub policy: SimPolicyFile,
    pub baseline: Option<SimPolicyFile>,
    pub params: Params,
    pub report: SimReport,
}

impl Stored {
    pub fn load(store: &SemanticStore, id: SimRunId) -> Result<Self, MatchError> {
        let db = store.db();
        let run = SimRun::get(id, db)?.ok_or(MatchError::SimRunNotFound(id))?;
        if run.kind != SimRunKind::Run {
            return Err(MatchError::SimRunKind {
                run: id,
                kind: run.kind,
                expected: SimRunKind::Run,
            });
        }
        let params: Params = serde_json::from_value(run.params.clone())?;
        let policy_row = |pid| {
            SimPolicy::get(pid, db)?
                .ok_or_else(|| MatchError::Corrupt(format!("sim run {id}: no policy {pid}")))
        };
        let policy_stored = policy_row(run.policy_id)?;
        let baseline_stored = run.baseline_policy_id.map(policy_row).transpose()?;
        let rows = SimResult::list_for_run(id, db)?;
        let summary = summary_of("", None, &rows)?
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
                    summary: summary_of("baseline.", None, &rows)?.ok_or_else(missing)?,
                    delta: summary_of("delta.", None, &rows)?.ok_or_else(missing)?,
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
