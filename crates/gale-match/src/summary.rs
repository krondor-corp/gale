//! What a run reports: who matched, who did not and why, which seats went
//! unfilled, and how far down their lists each side had to go.

use std::collections::BTreeMap;

use gale_doe::data::Borough;
use gale_doe::{LicenseArea, Market};
use gale_engine::{ApplicantId, EmployerId, Matching};
use gale_store::ExternalId;
use serde::{Deserialize, Serialize};

use crate::build::Preferences;

/// Unfilled seats in one license area and borough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfilledSeats {
    pub license_area: LicenseArea,
    pub borough: Borough,
    pub seats: u64,
}

/// A run's headline numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    pub applicants: usize,
    pub vacancies: usize,
    pub seats: u64,
    pub matched: usize,
    /// Unmatched applicants who passed the hard rules for no vacancy.
    pub eligible_for_nothing: Vec<ExternalId>,
    /// Unmatched applicants who were eligible somewhere but lost out.
    pub lost_out: Vec<ExternalId>,
    pub unfilled_seats: u64,
    /// Unfilled seats by license area and borough, most first.
    pub unfilled: Vec<UnfilledSeats>,
    /// Mean 1-based rank of their vacancy on matched applicants' own lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean_applicant_rank: Option<f64>,
    /// Mean 1-based rank of the matched applicant on its vacancy's list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean_vacancy_rank: Option<f64>,
    /// Graph nodes left out of the market or values ignored while reading it.
    pub market_issues: usize,
}

impl RunSummary {
    /// Summarize `matching` of `market` under `prefs`.
    pub fn of(market: &Market, prefs: &Preferences, matching: &Matching) -> Self {
        let mut eligible_for_nothing = Vec::new();
        let mut lost_out = Vec::new();
        let mut applicant_ranks = Vec::new();
        let mut vacancy_ranks = Vec::new();
        for (i, a) in market.applicants.iter().enumerate() {
            match matching.employer_of(ApplicantId::new(i as u32)) {
                Some(e) => {
                    applicant_ranks.extend(applicant_rank(prefs, i, e.index()));
                    vacancy_ranks.extend(vacancy_rank(prefs, i, e.index()));
                }
                None if prefs.applicant_eligible[i] == 0 => {
                    eligible_for_nothing.push(a.node.external_id.clone())
                }
                None => lost_out.push(a.node.external_id.clone()),
            }
        }

        let mut groups: BTreeMap<(LicenseArea, Borough), u64> = BTreeMap::new();
        for (j, v) in market.vacancies.iter().enumerate() {
            let open = u64::from(matching.unfilled_seats_of(EmployerId::new(j as u32)));
            if open > 0 {
                let borough = market.school_of(v).profile.borough;
                *groups.entry((v.vacancy.license_area, borough)).or_default() += open;
            }
        }
        let mut unfilled: Vec<UnfilledSeats> = groups
            .into_iter()
            .map(|((license_area, borough), seats)| UnfilledSeats {
                license_area,
                borough,
                seats,
            })
            .collect();
        unfilled.sort_by_key(|u| std::cmp::Reverse(u.seats));

        Self {
            applicants: market.applicants.len(),
            vacancies: market.vacancies.len(),
            seats: market
                .vacancies
                .iter()
                .map(|v| u64::from(v.vacancy.seats))
                .sum(),
            matched: matching.matched_count(),
            eligible_for_nothing,
            lost_out,
            unfilled_seats: matching.total_unfilled_seats(),
            unfilled,
            mean_applicant_rank: mean(&applicant_ranks),
            mean_vacancy_rank: mean(&vacancy_ranks),
            market_issues: market.issues.len(),
        }
    }
}

/// 1-based rank of vacancy `j` on applicant `i`'s list.
pub(crate) fn applicant_rank(prefs: &Preferences, i: usize, j: usize) -> Option<u32> {
    prefs.applicants[i]
        .iter()
        .position(|r| r.candidate == j)
        .map(|p| p as u32 + 1)
}

/// 1-based rank of applicant `i` on vacancy `j`'s list.
pub(crate) fn vacancy_rank(prefs: &Preferences, i: usize, j: usize) -> Option<u32> {
    prefs.vacancies[j]
        .iter()
        .position(|r| r.candidate == i)
        .map(|p| p as u32 + 1)
}

fn mean(ranks: &[u32]) -> Option<f64> {
    (!ranks.is_empty())
        .then(|| ranks.iter().map(|&r| f64::from(r)).sum::<f64>() / ranks.len() as f64)
}
