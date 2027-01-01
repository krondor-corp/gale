//! The baseline: a random draw among the qualified, ignoring preferences.

use gale_doe::Market;
use gale_engine::EmployerId;

use crate::build::{lottery, Preferences};

/// Applicants take turns in lottery order; each takes a random vacancy with
/// an open seat among those they are eligible for, or none if all are full.
///
/// The draw is a pure function of `seed` and the external ids, so it is
/// reproducible. Returns each applicant's vacancy, in market order.
pub(crate) fn random_among_eligible(
    market: &Market,
    prefs: &Preferences,
    seed: u64,
) -> Vec<Option<EmployerId>> {
    let id = |i: usize| market.applicants[i].node.external_id.as_str();
    let mut turns: Vec<usize> = (0..market.applicants.len()).collect();
    turns.sort_by_key(|&i| (lottery(seed, id(i)), id(i)));

    let mut open: Vec<u16> = market.vacancies.iter().map(|v| v.vacancy.seats).collect();
    let mut assigned = vec![None; market.applicants.len()];
    for i in turns {
        let pick = prefs.applicants[i]
            .iter()
            .map(|r| r.candidate)
            .filter(|&j| open[j] > 0)
            .min_by_key(|&j| {
                let vacancy = market.vacancies[j].node.external_id.as_str();
                (lottery(seed, &format!("{}>{vacancy}", id(i))), vacancy)
            });
        if let Some(j) = pick {
            open[j] -= 1;
            assigned[i] = Some(EmployerId::new(j as u32));
        }
    }
    assigned
}
