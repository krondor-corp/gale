//! What a simulation run reports, and how it is stored: one `sim_result`
//! row per matching and metric, and run parameters as JSON.
//!
//! The stored rows are the run's results: a report is rebuilt from them by
//! `gale sim show`, and a replay compares its own rows with them bit for
//! bit. Metric names are the [`MetricsSummary`] field names; a baseline's
//! rows are prefixed `baseline.`, the per-draw differences `delta.`.

use chrono::{DateTime, Utc};
use gale_engine::EmployerId;
use gale_sim::{
    ComparisonSummary, DrawMatchings, MeanInterval, MetricsSummary, RunKey, WelfareWeights,
};
use gale_store::{NewSimResult, Revision, SimMatching, SimPolicyId, SimResult, SimRunId};
use serde::{Deserialize, Serialize};

use crate::error::MatchError;

/// A simulation run: what was run, on what, and each matching's metrics.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SimReport {
    /// The stored run, if it was saved.
    pub run: Option<SimRunId>,
    pub policy: PolicyRef,
    /// Valid time the world was read at.
    pub as_of: DateTime<Utc>,
    /// Store revision the world was read at.
    pub as_of_revision: Revision,
    /// The world's size: applicants, vacancies, and seats over them.
    pub teachers: usize,
    pub vacancies: usize,
    pub seats: u64,
    /// Whether each draw's matchings were kept (`sim_draw`).
    pub keep_draws: bool,
    pub key: RunKey,
    pub summary: ComparisonSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<BaselineReport>,
}

/// A policy by name, with the store's id for it once saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyRef {
    pub name: String,
    /// The stored `sim_policy`, if the run was saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<SimPolicyId>,
}

/// The baseline, run on the same draws, and policy − baseline per draw.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BaselineReport {
    pub policy: PolicyRef,
    /// `gale_sim`'s id of the baseline's knobs (the run key's `policy_id`
    /// for a run of the baseline alone).
    pub policy_id: String,
    pub summary: ComparisonSummary,
    pub delta: ComparisonSummary,
}

/// What `sim_run.params_json` holds besides the columns `sim_run` has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Params {
    pub policy_id: String,
    pub baseline_policy_id: Option<String>,
    pub welfare_max: bool,
    pub welfare_weights: [f64; 2],
    pub keep_draws: bool,
    pub teachers: usize,
    pub vacancies: usize,
    pub seats: u64,
    /// The embedder whose vectors gave semantic similarity.
    pub embedder: String,
}

impl Params {
    pub fn weights(&self) -> WelfareWeights {
        WelfareWeights {
            applicant: self.welfare_weights[0],
            school: self.welfare_weights[1],
        }
    }
}

pub(crate) const MATCHINGS: [SimMatching; 3] = [
    SimMatching::ApplicantOpt,
    SimMatching::SchoolOpt,
    SimMatching::WelfareMax,
];

pub(crate) const METRICS: [&str; 7] = [
    "placed_pct",
    "hts_fill_pct",
    "other_fill_pct",
    "welfare",
    "welfare_normalized",
    "blocking_pairs",
    "differ_from_applicant_opt",
];

impl SimReport {
    /// The rows this report stores: the policy's, then the baseline's and
    /// the deltas, each by matching then metric.
    pub fn rows(&self) -> Vec<NewSimResult> {
        let mut rows = rows_of("", None, &self.summary);
        if let Some(b) = &self.baseline {
            rows.extend(rows_of("baseline.", None, &b.summary));
            rows.extend(rows_of("delta.", None, &b.delta));
        }
        rows
    }
}

/// Rebuilds the summary under `prefix` in group `grp` (a sweep's point,
/// `None` for a run) from stored `rows`; `None` if it has no rows at all
/// (no baseline), an error if it has some but not all.
pub(crate) fn summary_of(
    prefix: &str,
    grp: Option<&str>,
    rows: &[SimResult],
) -> Result<Option<ComparisonSummary>, MatchError> {
    let find = |matching: SimMatching, metric: &str| {
        rows.iter().find(|r| {
            r.matching == matching
                && r.grp.as_deref() == grp
                && r.metric.strip_prefix(prefix) == Some(metric)
        })
    };
    let metrics = |matching: SimMatching| -> Result<Option<MetricsSummary>, MatchError> {
        let found: Vec<Option<MeanInterval>> = METRICS
            .iter()
            .map(|m| {
                find(matching, m).map(|r| MeanInterval {
                    mean: r.mean,
                    lo: r.lo.unwrap_or(r.mean),
                    hi: r.hi.unwrap_or(r.mean),
                })
            })
            .collect();
        if found.iter().all(Option::is_none) {
            return Ok(None);
        }
        let Some(
            [placed_pct, hts_fill_pct, other_fill_pct, welfare, welfare_normalized, blocking_pairs, differ_from_applicant_opt],
        ) = found
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .and_then(|v| <[MeanInterval; 7]>::try_from(v).ok())
        else {
            return Err(MatchError::Corrupt(format!(
                "sim run is missing some `{prefix}` {matching} metrics"
            )));
        };
        Ok(Some(MetricsSummary {
            placed_pct,
            hts_fill_pct,
            other_fill_pct,
            welfare,
            welfare_normalized,
            blocking_pairs,
            differ_from_applicant_opt,
        }))
    };
    let [applicant_opt, school_opt, welfare_max] = MATCHINGS.map(metrics);
    match (applicant_opt?, school_opt?) {
        (Some(applicant_opt), Some(school_opt)) => Ok(Some(ComparisonSummary {
            applicant_opt,
            school_opt,
            welfare_max: welfare_max?,
        })),
        (None, None) => Ok(None),
        _ => Err(MatchError::Corrupt(format!(
            "sim run has only one deferred-acceptance matching under `{prefix}`"
        ))),
    }
}

/// `summary`'s rows, metric names under `prefix`, in group `grp`.
pub(crate) fn rows_of(
    prefix: &str,
    grp: Option<&str>,
    summary: &ComparisonSummary,
) -> Vec<NewSimResult> {
    let by_matching = [
        Some(&summary.applicant_opt),
        Some(&summary.school_opt),
        summary.welfare_max.as_ref(),
    ];
    MATCHINGS
        .into_iter()
        .zip(by_matching)
        .filter_map(|(matching, m)| m.map(|m| (matching, m)))
        .flat_map(|(matching, m)| {
            let values = [
                m.placed_pct,
                m.hts_fill_pct,
                m.other_fill_pct,
                m.welfare,
                m.welfare_normalized,
                m.blocking_pairs,
                m.differ_from_applicant_opt,
            ];
            METRICS
                .into_iter()
                .zip(values)
                .map(move |(metric, e)| NewSimResult {
                    matching,
                    metric: format!("{prefix}{metric}"),
                    grp: grp.map(str::to_string),
                    mean: e.mean,
                    lo: Some(e.lo),
                    hi: Some(e.hi),
                })
        })
        .collect()
}

/// One draw's kept matchings as `sim_draw` rows: per teacher, its
/// vacancy's index as a little-endian `u32`, `u32::MAX` if unplaced.
pub(crate) fn draw_rows(draw: &DrawMatchings) -> Vec<(SimMatching, Vec<u8>)> {
    let encode = |assignments: &[Option<EmployerId>]| -> Vec<u8> {
        assignments
            .iter()
            .flat_map(|a| a.map_or(u32::MAX, |j| j.index() as u32).to_le_bytes())
            .collect()
    };
    let mut rows = vec![
        (SimMatching::ApplicantOpt, encode(&draw.applicant_opt)),
        (SimMatching::SchoolOpt, encode(&draw.school_opt)),
    ];
    if let Some(w) = &draw.welfare_max {
        rows.push((SimMatching::WelfareMax, encode(w)));
    }
    rows
}
