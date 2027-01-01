//! Result types for a simulation run, and how a run becomes one.

mod aggregate;
mod rows;

use gale_engine::{Instance, Matching, MatchingDiff};
use serde::{Deserialize, Serialize};

use super::world::World;
use super::ProposerSide;
use aggregate::{fill_by_area, fill_by_borough, fill_by_hts, mean_ranks, placed_by_status};
use rows::{assignments, diff_entries};

/// Headline numbers for one run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimSummary {
    pub applicants: usize,
    pub schools: usize,
    pub vacancies: usize,
    pub total_seats: u32,
    pub filled_seats: u32,
    pub unmatched_applicants: usize,
    /// Applicants whose list is empty: no vacancy they are eligible for.
    pub eligible_for_nothing: usize,
    pub fill_rate: f64,
    pub hts_fill_rate: f64,
    pub other_fill_rate: f64,
    /// Mean position (1 = first choice) of each placed applicant's seat on their list.
    pub mean_applicant_rank: f64,
    /// Mean position of each placed applicant on their vacancy's list.
    pub mean_school_rank: f64,
    pub rounds: usize,
    pub proposals: usize,
    /// Blocking pairs `is_stable` found in the shown matching: always 0.
    pub blocking_pairs: usize,
    /// Applicants placed differently by the applicant- and school-proposing matchings.
    pub proposer_diff_count: usize,
    pub proposer: ProposerSide,
}

/// Seats filled in one group of vacancies (a license area, a borough, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillRateRow {
    pub key: String,
    pub label: String,
    pub filled: u32,
    pub seats: u32,
    pub rate: f64,
    /// The same rate under the baseline settings, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compare_rate: Option<f64>,
}

/// Applicants placed, by hiring status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusRateRow {
    pub key: String,
    pub label: String,
    pub placed: usize,
    pub total: usize,
    pub ineligible: usize,
    pub rate: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compare_rate: Option<f64>,
}

/// Where an applicant is placed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub vacancy_id: String,
    pub school_dbn: String,
    pub school_name: String,
    pub borough: String,
    pub license_area: String,
    pub hard_to_staff: bool,
    /// Position of this seat on the applicant's list (1 = first choice).
    pub applicant_rank: usize,
    /// Position of the applicant on the vacancy's list.
    pub school_rank: usize,
}

/// One applicant whose placement differs between two matchings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffEntry {
    pub applicant_id: String,
    pub status: String,
    pub home_borough: String,
    /// `moved`, `gained` or `lost`.
    pub kind: String,
    pub from: Option<Placement>,
    pub to: Option<Placement>,
}

/// Who moved between the baseline settings and the current ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDiff {
    pub label: String,
    pub moved_count: usize,
    pub gained_count: usize,
    pub lost_count: usize,
    pub unchanged_count: usize,
    pub entries: Vec<DiffEntry>,
}

/// One row of the assignments table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignmentRow {
    pub applicant_id: String,
    pub status: String,
    pub home_borough: String,
    pub certs: Vec<String>,
    pub bilingual: bool,
    pub years: u32,
    pub cleared: bool,
    pub cert_valid: bool,
    pub list_len: usize,
    pub placement: Option<Placement>,
    /// Whether the other proposing side places this applicant elsewhere.
    pub other_side_differs: bool,
}

/// Everything [`super::simulate`] returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimResult {
    pub summary: SimSummary,
    pub fill_by_area: Vec<FillRateRow>,
    pub fill_by_borough: Vec<FillRateRow>,
    pub fill_by_hts: Vec<FillRateRow>,
    pub placed_by_status: Vec<StatusRateRow>,
    /// Applicants placed differently when the other side proposes.
    pub proposer_moved: Vec<DiffEntry>,
    pub policy_diff: Option<PolicyDiff>,
    pub assignments: Vec<AssignmentRow>,
}

/// One matched world: the instance, the shown matching, and the matching the
/// other proposing side produces on the same instance.
pub(crate) struct Run<'a> {
    pub(crate) world: &'a World,
    pub(crate) instance: &'a Instance,
    pub(crate) proposer: ProposerSide,
    pub(crate) primary: &'a Matching,
    pub(crate) other: &'a Matching,
    pub(crate) blocking_pairs: usize,
}

/// The baseline settings' matching, and its diff to the current one.
pub(crate) struct Baseline<'a> {
    pub(crate) label: String,
    pub(crate) instance: &'a Instance,
    pub(crate) matching: &'a Matching,
    pub(crate) diff: &'a MatchingDiff,
}

pub(crate) fn build_result(
    run: &Run<'_>,
    proposer_diff: &MatchingDiff,
    baseline: Option<Baseline<'_>>,
) -> SimResult {
    let world = run.world;
    let base = baseline.as_ref().map(|b| b.matching);

    let fill_by_hts = fill_by_hts(world, run.primary, base);
    let rate_of = |key: &str| {
        fill_by_hts
            .iter()
            .find(|r| r.key == key)
            .map_or(0.0, |r| r.rate)
    };
    let (mean_applicant_rank, mean_school_rank) = mean_ranks(run.instance, run.primary);
    let total_seats: u32 = world.vacancies.iter().map(|v| v.seats).sum();
    let filled_seats = run.primary.matched_count() as u32;

    let summary = SimSummary {
        applicants: world.applicants.len(),
        schools: world.schools.len(),
        vacancies: world.vacancies.len(),
        total_seats,
        filled_seats,
        unmatched_applicants: run.primary.unmatched_applicants().len(),
        eligible_for_nothing: run
            .instance
            .applicant_prefs
            .iter()
            .filter(|list| list.is_empty())
            .count(),
        fill_rate: aggregate::ratio(filled_seats as usize, total_seats as usize),
        hts_fill_rate: rate_of("hard_to_staff"),
        other_fill_rate: rate_of("other"),
        mean_applicant_rank,
        mean_school_rank,
        rounds: run.primary.rounds().len(),
        proposals: run.primary.rounds().iter().map(|r| r.proposals).sum(),
        blocking_pairs: run.blocking_pairs,
        proposer_diff_count: proposer_diff.moved.len()
            + proposer_diff.gained.len()
            + proposer_diff.lost.len(),
        proposer: run.proposer,
    };

    SimResult {
        summary,
        fill_by_area: fill_by_area(world, run.primary, base),
        fill_by_borough: fill_by_borough(world, run.primary, base),
        fill_by_hts,
        placed_by_status: placed_by_status(world, run.instance, run.primary, base),
        proposer_moved: diff_entries(world, run.instance, run.instance, proposer_diff),
        policy_diff: baseline.map(|b| PolicyDiff {
            moved_count: b.diff.moved.len(),
            gained_count: b.diff.gained.len(),
            lost_count: b.diff.lost.len(),
            unchanged_count: b.diff.unchanged,
            entries: diff_entries(world, b.instance, run.instance, b.diff),
            label: b.label,
        }),
        assignments: assignments(run),
    }
}
