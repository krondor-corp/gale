//! Result types and aggregation for a synthetic matching simulation run.

use std::collections::HashMap;

use gale_doe::data::Borough;
use gale_engine::{ApplicantId, EmployerId, Instance, Matching, MatchingDiff};
use serde::{Deserialize, Serialize};

use super::model::{borough_key, borough_label, Seat, Status};
use super::world::World;
use super::ProposerSide;

/// Summary metrics for one simulation run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimSummary {
    pub applicants: usize,
    pub schools: usize,
    pub vacancies: usize,
    pub total_seats: u32,
    pub filled_seats: u32,
    pub matched_applicants: usize,
    pub unmatched_applicants: usize,
    pub eligible_for_nothing: usize,
    pub fill_rate: f64,
    pub hts_fill_rate: f64,
    pub other_fill_rate: f64,
    pub mean_applicant_rank: f64,
    pub mean_school_rank: f64,
    pub rounds: usize,
    pub proposals: usize,
    pub blocking_pairs: usize,
    pub proposer_diff_count: usize,
    pub proposer: ProposerSide,
}

/// Fill rate breakdown row (by license area, borough, or school type).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillRateRow {
    pub key: String,
    pub label: String,
    pub filled: u32,
    pub seats: u32,
    pub rate: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compare_rate: Option<f64>,
}

/// Placement rate breakdown by applicant hiring status.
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

/// One applicant whose assignment changed between two matchings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffEntry {
    pub applicant_id: String,
    pub status: String,
    pub home_borough: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_school: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_borough: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_hts: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_rank: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_school: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_borough: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_hts: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_rank: Option<usize>,
}

/// Diff between a baseline policy/proposer run and the current run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDiff {
    pub label: String,
    pub moved_count: usize,
    pub gained_count: usize,
    pub lost_count: usize,
    pub unchanged_count: usize,
    pub entries: Vec<DiffEntry>,
}

/// Row for the interactive sortable/filterable assignments table.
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
    pub matched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacancy_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub school_dbn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub school_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub school_borough: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_area: Option<String>,
    pub hard_to_staff: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applicant_rank: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub school_rank: Option<usize>,
    pub other_side_differs: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff_kind: Option<String>,
}

/// Full structured output returned by [`super::simulate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimResult {
    pub summary: SimSummary,
    pub fill_by_area: Vec<FillRateRow>,
    pub fill_by_borough: Vec<FillRateRow>,
    pub placed_by_status: Vec<StatusRateRow>,
    pub fill_by_hts: Vec<FillRateRow>,
    pub proposer_moved: Vec<DiffEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_diff: Option<PolicyDiff>,
    pub assignments: Vec<AssignmentRow>,
}

pub(crate) struct BaselineContext<'a> {
    pub(crate) label: String,
    pub(crate) instance: &'a Instance,
    pub(crate) matching: &'a Matching,
    pub(crate) diff: &'a MatchingDiff,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_result(
    world: &World,
    instance: &Instance,
    proposer: ProposerSide,
    primary: &Matching,
    other: &Matching,
    blocking_pairs: usize,
    proposer_diff: &MatchingDiff,
    baseline: Option<BaselineContext<'_>>,
) -> SimResult {
    let total_seats: u32 = world.vacancies.iter().map(|v| v.seats).sum();
    let filled_seats = primary.matched_count() as u32;
    let eligible_for_nothing = instance
        .applicant_prefs
        .iter()
        .filter(|list| list.is_empty())
        .count();

    let (mean_applicant_rank, mean_school_rank) = mean_ranks(instance, primary);
    let proposals: usize = primary.rounds().iter().map(|r| r.proposals).sum();
    let rounds = primary.rounds().len();

    let baseline_matching = baseline.as_ref().map(|b| b.matching);
    let fill_by_area = aggregate_by_area(world, primary, baseline_matching);
    let fill_by_borough = aggregate_by_borough(world, primary, baseline_matching);
    let placed_by_status = aggregate_by_status(world, instance, primary, baseline_matching);
    let fill_by_hts = aggregate_by_hts(world, primary, baseline_matching);

    let hts_fill_rate = fill_by_hts
        .iter()
        .find(|r| r.key == "hard_to_staff")
        .map_or(0.0, |r| r.rate);
    let other_fill_rate = fill_by_hts
        .iter()
        .find(|r| r.key == "other")
        .map_or(0.0, |r| r.rate);

    let proposer_moved = build_diff_entries(world, instance, instance, proposer_diff);

    let mut diff_kind_by_app: HashMap<u32, &'static str> = HashMap::new();
    let policy_diff = baseline.map(|ctx| {
        for m in &ctx.diff.moved {
            diff_kind_by_app.insert(m.applicant.0, "moved");
        }
        for g in &ctx.diff.gained {
            diff_kind_by_app.insert(g.applicant.0, "gained");
        }
        for l in &ctx.diff.lost {
            diff_kind_by_app.insert(l.applicant.0, "lost");
        }
        PolicyDiff {
            label: ctx.label,
            moved_count: ctx.diff.moved.len(),
            gained_count: ctx.diff.gained.len(),
            lost_count: ctx.diff.lost.len(),
            unchanged_count: ctx.diff.unchanged,
            entries: build_diff_entries(world, ctx.instance, instance, ctx.diff),
        }
    });

    let assignments = build_assignments(world, instance, primary, other, &diff_kind_by_app);

    let summary = SimSummary {
        applicants: world.applicants.len(),
        schools: world.schools.len(),
        vacancies: world.vacancies.len(),
        total_seats,
        filled_seats,
        matched_applicants: primary.matched_count(),
        unmatched_applicants: primary.unmatched_applicants().len(),
        eligible_for_nothing,
        fill_rate: ratio(u64::from(filled_seats), u64::from(total_seats)),
        hts_fill_rate,
        other_fill_rate,
        mean_applicant_rank,
        mean_school_rank,
        rounds,
        proposals,
        blocking_pairs,
        proposer_diff_count: proposer_diff.moved.len()
            + proposer_diff.gained.len()
            + proposer_diff.lost.len(),
        proposer,
    };

    SimResult {
        summary,
        fill_by_area,
        fill_by_borough,
        placed_by_status,
        fill_by_hts,
        proposer_moved,
        policy_diff,
        assignments,
    }
}

fn ratio(num: u64, den: u64) -> f64 {
    if den == 0 {
        0.0
    } else {
        num as f64 / den as f64
    }
}

fn applicant_rank(instance: &Instance, applicant: ApplicantId, emp: EmployerId) -> Option<usize> {
    instance.applicant_prefs[applicant.index()]
        .iter()
        .position(|&e| e == emp)
        .map(|pos| pos + 1)
}

fn school_rank(instance: &Instance, applicant: ApplicantId, emp: EmployerId) -> Option<usize> {
    instance.employer_prefs[emp.index()]
        .iter()
        .position(|&a| a == applicant)
        .map(|pos| pos + 1)
}

fn mean_ranks(instance: &Instance, matching: &Matching) -> (f64, f64) {
    let mut app_sum = 0usize;
    let mut sch_sum = 0usize;
    let mut count = 0usize;
    for (ai, &assigned) in matching.applicant_assignments().iter().enumerate() {
        if let Some(emp) = assigned {
            let applicant = ApplicantId::new(ai as u32);
            if let Some(r) = applicant_rank(instance, applicant, emp) {
                app_sum += r;
            }
            if let Some(r) = school_rank(instance, applicant, emp) {
                sch_sum += r;
            }
            count += 1;
        }
    }
    if count == 0 {
        (0.0, 0.0)
    } else {
        (app_sum as f64 / count as f64, sch_sum as f64 / count as f64)
    }
}

fn aggregate_by_area(
    world: &World,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<FillRateRow> {
    let mut counts: HashMap<Seat, (u32, u32, u32)> = HashMap::new();
    for (vi, vac) in world.vacancies.iter().enumerate() {
        let emp = EmployerId::new(vi as u32);
        let filled = primary.applicants_of(emp).len() as u32;
        let cmp_filled = baseline.map_or(0, |m| m.applicants_of(emp).len() as u32);
        let entry = counts.entry(vac.seat).or_insert((0, 0, 0));
        entry.0 += filled;
        entry.1 += vac.seats;
        entry.2 += cmp_filled;
    }

    let mut rows: Vec<FillRateRow> = counts
        .into_iter()
        .map(|(seat, (filled, seats, cmp_filled))| FillRateRow {
            key: seat.key().to_string(),
            label: seat.label().to_string(),
            filled,
            seats,
            rate: ratio(u64::from(filled), u64::from(seats)),
            compare_rate: baseline.map(|_| ratio(u64::from(cmp_filled), u64::from(seats))),
        })
        .collect();
    rows.sort_by(|a, b| {
        a.rate
            .total_cmp(&b.rate)
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

fn aggregate_by_borough(
    world: &World,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<FillRateRow> {
    let mut counts: HashMap<Borough, (u32, u32, u32)> = HashMap::new();
    for (vi, vac) in world.vacancies.iter().enumerate() {
        let boro = world.schools[vac.school].borough;
        let emp = EmployerId::new(vi as u32);
        let filled = primary.applicants_of(emp).len() as u32;
        let cmp_filled = baseline.map_or(0, |m| m.applicants_of(emp).len() as u32);
        let entry = counts.entry(boro).or_insert((0, 0, 0));
        entry.0 += filled;
        entry.1 += vac.seats;
        entry.2 += cmp_filled;
    }

    let mut rows: Vec<FillRateRow> = Borough::ALL
        .into_iter()
        .filter_map(|boro| {
            let (filled, seats, cmp_filled) = counts.get(&boro).copied()?;
            Some(FillRateRow {
                key: borough_key(boro).to_string(),
                label: borough_label(boro).to_string(),
                filled,
                seats,
                rate: ratio(u64::from(filled), u64::from(seats)),
                compare_rate: baseline.map(|_| ratio(u64::from(cmp_filled), u64::from(seats))),
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        a.rate
            .total_cmp(&b.rate)
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

fn aggregate_by_status(
    world: &World,
    instance: &Instance,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<StatusRateRow> {
    let mut counts: HashMap<Status, (usize, usize, usize, usize)> = HashMap::new();
    for (ai, app) in world.applicants.iter().enumerate() {
        let id = ApplicantId::new(ai as u32);
        let placed = usize::from(primary.employer_of(id).is_some());
        let ineligible = usize::from(instance.applicant_prefs[ai].is_empty());
        let cmp_placed = baseline.map_or(0, |m| usize::from(m.employer_of(id).is_some()));
        let entry = counts.entry(app.status).or_insert((0, 0, 0, 0));
        entry.0 += placed;
        entry.1 += 1;
        entry.2 += ineligible;
        entry.3 += cmp_placed;
    }

    let mut rows: Vec<StatusRateRow> = Status::ALL
        .into_iter()
        .filter_map(|status| {
            let (placed, total, ineligible, cmp_placed) = counts.get(&status).copied()?;
            Some(StatusRateRow {
                key: status.key().to_string(),
                label: status.label().to_string(),
                placed,
                total,
                ineligible,
                rate: ratio(placed as u64, total as u64),
                compare_rate: baseline.map(|_| ratio(cmp_placed as u64, total as u64)),
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        a.rate
            .total_cmp(&b.rate)
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

fn aggregate_by_hts(
    world: &World,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<FillRateRow> {
    let mut hts = (0u32, 0u32, 0u32);
    let mut other = (0u32, 0u32, 0u32);
    for (vi, vac) in world.vacancies.iter().enumerate() {
        let emp = EmployerId::new(vi as u32);
        let filled = primary.applicants_of(emp).len() as u32;
        let cmp_filled = baseline.map_or(0, |m| m.applicants_of(emp).len() as u32);
        let slot = if world.schools[vac.school].hard_to_staff {
            &mut hts
        } else {
            &mut other
        };
        slot.0 += filled;
        slot.1 += vac.seats;
        slot.2 += cmp_filled;
    }

    vec![
        FillRateRow {
            key: "hard_to_staff".to_string(),
            label: "Hard-to-staff schools".to_string(),
            filled: hts.0,
            seats: hts.1,
            rate: ratio(u64::from(hts.0), u64::from(hts.1)),
            compare_rate: baseline.map(|_| ratio(u64::from(hts.2), u64::from(hts.1))),
        },
        FillRateRow {
            key: "other".to_string(),
            label: "Other schools".to_string(),
            filled: other.0,
            seats: other.1,
            rate: ratio(u64::from(other.0), u64::from(other.1)),
            compare_rate: baseline.map(|_| ratio(u64::from(other.2), u64::from(other.1))),
        },
    ]
}

fn format_school(world: &World, emp: EmployerId) -> (String, String, String, bool) {
    let vac = &world.vacancies[emp.index()];
    let school = &world.schools[vac.school];
    (
        format!("{} · {}", school.dbn, school.name),
        borough_label(school.borough).to_string(),
        vac.seat.label().to_string(),
        school.hard_to_staff,
    )
}

fn build_diff_entries(
    world: &World,
    before_instance: &Instance,
    after_instance: &Instance,
    delta: &MatchingDiff,
) -> Vec<DiffEntry> {
    let mut entries = Vec::with_capacity(delta.moved.len() + delta.gained.len() + delta.lost.len());

    for m in &delta.moved {
        let app = &world.applicants[m.applicant.index()];
        let (from_school, from_borough, from_license, from_hts) = format_school(world, m.from);
        let (to_school, to_borough, to_license, to_hts) = format_school(world, m.to);
        entries.push(DiffEntry {
            applicant_id: app.id.clone(),
            status: app.status.label().to_string(),
            home_borough: borough_label(app.home).to_string(),
            kind: "moved".to_string(),
            from_school: Some(from_school),
            from_borough: Some(from_borough),
            from_license: Some(from_license),
            from_hts: Some(from_hts),
            from_rank: applicant_rank(before_instance, m.applicant, m.from),
            to_school: Some(to_school),
            to_borough: Some(to_borough),
            to_license: Some(to_license),
            to_hts: Some(to_hts),
            to_rank: applicant_rank(after_instance, m.applicant, m.to),
        });
    }

    for g in &delta.gained {
        let app = &world.applicants[g.applicant.index()];
        let (to_school, to_borough, to_license, to_hts) = format_school(world, g.employer);
        entries.push(DiffEntry {
            applicant_id: app.id.clone(),
            status: app.status.label().to_string(),
            home_borough: borough_label(app.home).to_string(),
            kind: "gained".to_string(),
            from_school: None,
            from_borough: None,
            from_license: None,
            from_hts: None,
            from_rank: None,
            to_school: Some(to_school),
            to_borough: Some(to_borough),
            to_license: Some(to_license),
            to_hts: Some(to_hts),
            to_rank: applicant_rank(after_instance, g.applicant, g.employer),
        });
    }

    for l in &delta.lost {
        let app = &world.applicants[l.applicant.index()];
        let (from_school, from_borough, from_license, from_hts) = format_school(world, l.employer);
        entries.push(DiffEntry {
            applicant_id: app.id.clone(),
            status: app.status.label().to_string(),
            home_borough: borough_label(app.home).to_string(),
            kind: "lost".to_string(),
            from_school: Some(from_school),
            from_borough: Some(from_borough),
            from_license: Some(from_license),
            from_hts: Some(from_hts),
            from_rank: applicant_rank(before_instance, l.applicant, l.employer),
            to_school: None,
            to_borough: None,
            to_license: None,
            to_hts: None,
            to_rank: None,
        });
    }

    entries
}

fn build_assignments(
    world: &World,
    instance: &Instance,
    primary: &Matching,
    other: &Matching,
    diff_kind_by_app: &HashMap<u32, &'static str>,
) -> Vec<AssignmentRow> {
    world
        .applicants
        .iter()
        .enumerate()
        .map(|(ai, app)| {
            let id = ApplicantId::new(ai as u32);
            let assigned = primary.employer_of(id);
            let other_assigned = other.employer_of(id);
            let certs = app.certs.iter().map(|c| c.label().to_string()).collect();

            match assigned {
                Some(emp) => {
                    let vac = &world.vacancies[emp.index()];
                    let school = &world.schools[vac.school];
                    AssignmentRow {
                        applicant_id: app.id.clone(),
                        status: app.status.label().to_string(),
                        home_borough: borough_label(app.home).to_string(),
                        certs,
                        bilingual: app.bilingual_ext,
                        years: app.years,
                        cleared: app.cleared,
                        cert_valid: app.cert_valid,
                        list_len: instance.applicant_prefs[ai].len(),
                        matched: true,
                        vacancy_id: Some(vac.id.clone()),
                        school_dbn: Some(school.dbn.clone()),
                        school_name: Some(school.name.clone()),
                        school_borough: Some(borough_label(school.borough).to_string()),
                        license_area: Some(vac.seat.label().to_string()),
                        hard_to_staff: school.hard_to_staff,
                        applicant_rank: applicant_rank(instance, id, emp),
                        school_rank: school_rank(instance, id, emp),
                        other_side_differs: assigned != other_assigned,
                        diff_kind: diff_kind_by_app.get(&(ai as u32)).map(|s| (*s).to_string()),
                    }
                }
                None => AssignmentRow {
                    applicant_id: app.id.clone(),
                    status: app.status.label().to_string(),
                    home_borough: borough_label(app.home).to_string(),
                    certs,
                    bilingual: app.bilingual_ext,
                    years: app.years,
                    cleared: app.cleared,
                    cert_valid: app.cert_valid,
                    list_len: instance.applicant_prefs[ai].len(),
                    matched: false,
                    vacancy_id: None,
                    school_dbn: None,
                    school_name: None,
                    school_borough: None,
                    license_area: None,
                    hard_to_staff: false,
                    applicant_rank: None,
                    school_rank: None,
                    other_side_differs: assigned != other_assigned,
                    diff_kind: diff_kind_by_app.get(&(ai as u32)).map(|s| (*s).to_string()),
                },
            }
        })
        .collect()
}
