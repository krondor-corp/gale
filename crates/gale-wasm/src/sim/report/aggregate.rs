//! Fill and placement rates, grouped for the charts.

use gale_engine::{ApplicantId, EmployerId, Instance, Matching};

use super::super::model::{Status, Vacancy};
use super::super::schools::Borough;
use super::super::world::World;
use super::{FillRateRow, StatusRateRow};

pub(super) fn ratio(num: usize, den: usize) -> f64 {
    if den == 0 {
        0.0
    } else {
        num as f64 / den as f64
    }
}

/// Seats filled per group, in first-seen order: `(key, label, filled, seats, baseline filled)`.
fn fill_rows<K: PartialEq>(
    world: &World,
    primary: &Matching,
    baseline: Option<&Matching>,
    group: impl Fn(&Vacancy) -> (K, &'static str, &'static str),
) -> Vec<FillRateRow> {
    let mut groups: Vec<(K, &'static str, &'static str, usize, usize, usize)> = Vec::new();
    for (vi, vac) in world.vacancies.iter().enumerate() {
        let emp = EmployerId::new(vi as u32);
        let (k, key, label) = group(vac);
        let idx = match groups.iter().position(|g| g.0 == k) {
            Some(idx) => idx,
            None => {
                groups.push((k, key, label, 0, 0, 0));
                groups.len() - 1
            }
        };
        let g = &mut groups[idx];
        g.3 += primary.applicants_of(emp).len();
        g.4 += vac.seats as usize;
        g.5 += baseline.map_or(0, |m| m.applicants_of(emp).len());
    }
    groups
        .into_iter()
        .map(|(_, key, label, filled, seats, base)| FillRateRow {
            key: key.to_string(),
            label: label.to_string(),
            filled: filled as u32,
            seats: seats as u32,
            rate: ratio(filled, seats),
            compare_rate: baseline.map(|_| ratio(base, seats)),
        })
        .collect()
}

/// Lowest fill first, as in `docs/sim/fill-by-area.svg`.
fn by_rate(mut rows: Vec<FillRateRow>) -> Vec<FillRateRow> {
    rows.sort_by(|a, b| a.rate.total_cmp(&b.rate).then_with(|| a.key.cmp(&b.key)));
    rows
}

pub(super) fn fill_by_area(
    world: &World,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<FillRateRow> {
    by_rate(fill_rows(world, primary, baseline, |v| {
        (v.seat, v.seat.key(), v.seat.label())
    }))
}

pub(super) fn fill_by_borough(
    world: &World,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<FillRateRow> {
    let mut rows = fill_rows(world, primary, baseline, |v| {
        let b = world.schools[v.school].borough;
        (b, b.key(), b.label())
    });
    let order = |key: &str| Borough::ALL.iter().position(|b| b.key() == key);
    rows.sort_by_key(|r| order(&r.key));
    rows
}

pub(super) fn fill_by_hts(
    world: &World,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<FillRateRow> {
    let mut rows = fill_rows(world, primary, baseline, |v| {
        if world.schools[v.school].hard_to_staff {
            (true, "hard_to_staff", "Hard-to-staff schools")
        } else {
            (false, "other", "Other schools")
        }
    });
    rows.sort_by(|a, b| a.key.cmp(&b.key));
    rows
}

pub(super) fn placed_by_status(
    world: &World,
    instance: &Instance,
    primary: &Matching,
    baseline: Option<&Matching>,
) -> Vec<StatusRateRow> {
    Status::ALL
        .into_iter()
        .map(|status| {
            let (mut placed, mut total, mut ineligible, mut base) = (0, 0, 0, 0);
            for (ai, app) in world.applicants.iter().enumerate() {
                if app.status != status {
                    continue;
                }
                let id = ApplicantId::new(ai as u32);
                total += 1;
                placed += usize::from(primary.employer_of(id).is_some());
                ineligible += usize::from(instance.applicant_prefs[ai].is_empty());
                base += baseline.map_or(0, |m| usize::from(m.employer_of(id).is_some()));
            }
            StatusRateRow {
                key: status.key().to_string(),
                label: status.label().to_string(),
                placed,
                total,
                ineligible,
                rate: ratio(placed, total),
                compare_rate: baseline.map(|_| ratio(base, total)),
            }
        })
        .collect()
}

/// Mean list positions of placed pairs: `(applicant side, school side)`.
pub(super) fn mean_ranks(instance: &Instance, matching: &Matching) -> (f64, f64) {
    let (mut app_sum, mut sch_sum, mut count) = (0, 0, 0);
    for (ai, assigned) in matching.applicant_assignments().iter().enumerate() {
        if let Some(emp) = *assigned {
            let id = ApplicantId::new(ai as u32);
            app_sum += position(&instance.applicant_prefs[ai], emp);
            sch_sum += position(&instance.employer_prefs[emp.index()], id);
            count += 1;
        }
    }
    (ratio(app_sum, count), ratio(sch_sum, count))
}

/// 1-based position of `x` in a preference list (0 if absent, which a
/// matching from `deferred_acceptance` never produces).
pub(super) fn position<T: PartialEq>(list: &[T], x: T) -> usize {
    list.iter().position(|y| *y == x).map_or(0, |p| p + 1)
}
