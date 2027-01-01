//! The preference builder: from a typed market to ranked lists on both sides
//! and an engine [`Instance`].
//!
//! For each applicant and each vacancy:
//!
//! 1. keep only the counterparts that pass `gale_doe::eligible` on the
//!    hiring date;
//! 2. score them (see [`score`]): applicants score vacancies, and each
//!    school scores applicants for each of its vacancies, independently;
//! 3. rank by priority, then score, then (schools, under `tiebreak =
//!    "seniority"`) seniority in the vacancy's license area, then a seeded
//!    lottery, then external id;
//! 4. keep the top `list_len`.
//!
//! Seniority and the lottery break exact ties only. The lottery draws one
//! number per candidate from `(seed, external id)` (single-lottery
//! tie-breaking), so a run is reproducible from its pin, policy and seed.

pub mod score;

use std::cmp::Ordering;

use chrono::NaiveDate;
use gale_doe::{eligible, Market};
use gale_engine::{ApplicantId, EmployerId, Instance};
use serde::{Deserialize, Serialize};

use crate::policy::MatchPolicy;
use crate::signals::Signals;
pub use score::Score;

/// Default length of each ranked list.
pub const DEFAULT_LIST_LEN: usize = 20;

/// How long the lists are and which lottery breaks ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildOptions {
    pub list_len: usize,
    pub seed: u64,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            list_len: DEFAULT_LIST_LEN,
            seed: 0,
        }
    }
}

/// One entry of a ranked list: a counterpart (by index into the market) and
/// the owner's score of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ranked {
    pub candidate: usize,
    pub score: Score,
}

/// Ranked lists for both sides of a market.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preferences {
    /// Per applicant (market order): the vacancies it ranks.
    pub applicants: Vec<Vec<Ranked>>,
    /// Per vacancy (market order): the applicants its school ranks.
    pub vacancies: Vec<Vec<Ranked>>,
    /// Per applicant: how many vacancies it was eligible for, before truncation.
    pub applicant_eligible: Vec<usize>,
    /// Per vacancy: how many applicants were eligible for it, before truncation.
    pub vacancy_eligible: Vec<usize>,
}

impl Preferences {
    /// Build both sides' lists for `market` on hiring date `on`.
    pub fn build(
        market: &Market,
        signals: &Signals,
        policy: &MatchPolicy,
        opts: BuildOptions,
        on: NaiveDate,
    ) -> Self {
        let n_app = market.applicants.len();
        let n_vac = market.vacancies.len();
        let mut applicants: Vec<Vec<Ranked>> = vec![Vec::new(); n_app];
        let mut vacancies: Vec<Vec<Ranked>> = vec![Vec::new(); n_vac];

        for (i, a) in market.applicants.iter().enumerate() {
            for (j, v) in market.vacancies.iter().enumerate() {
                if eligible(&a.applicant, &v.vacancy, on).is_err() {
                    continue;
                }
                let s = market.school_of(v);
                applicants[i].push(Ranked {
                    candidate: j,
                    score: score::applicant_score(a, v, s, signals, &policy.applicant),
                });
                vacancies[j].push(Ranked {
                    candidate: i,
                    score: score::school_score(a, v, s, signals, &policy.school, on),
                });
            }
        }

        let applicant_eligible = applicants.iter().map(Vec::len).collect();
        let vacancy_eligible = vacancies.iter().map(Vec::len).collect();
        let vacancy_ids: Vec<&str> = market
            .vacancies
            .iter()
            .map(|v| v.node.external_id.as_str())
            .collect();
        let applicant_ids: Vec<&str> = market
            .applicants
            .iter()
            .map(|a| a.node.external_id.as_str())
            .collect();
        for list in &mut applicants {
            rank(list, &vacancy_ids, opts);
        }
        for list in &mut vacancies {
            rank(list, &applicant_ids, opts);
        }
        Self {
            applicants,
            vacancies,
            applicant_eligible,
            vacancy_eligible,
        }
    }

    /* Getters */

    /// The engine instance: applicants propose to (or are proposed to by)
    /// vacancies, whose capacity is their seat count.
    pub fn instance(&self, market: &Market) -> Instance {
        Instance {
            applicants: self.applicants.len(),
            employers: self.vacancies.len(),
            applicant_prefs: self
                .applicants
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|r| EmployerId::new(r.candidate as u32))
                        .collect()
                })
                .collect(),
            employer_prefs: self
                .vacancies
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|r| ApplicantId::new(r.candidate as u32))
                        .collect()
                })
                .collect(),
            capacity: market
                .vacancies
                .iter()
                .map(|v| u32::from(v.vacancy.seats))
                .collect(),
        }
    }
}

/// Sort `list` best first and keep the top `opts.list_len`.
fn rank(list: &mut Vec<Ranked>, ids: &[&str], opts: BuildOptions) {
    list.sort_by(|x, y| {
        y.score
            .priority
            .cmp(&x.score.priority)
            .then_with(|| {
                y.score
                    .total
                    .partial_cmp(&x.score.total)
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| y.score.seniority.cmp(&x.score.seniority))
            .then_with(|| {
                lottery(opts.seed, ids[x.candidate]).cmp(&lottery(opts.seed, ids[y.candidate]))
            })
            .then_with(|| ids[x.candidate].cmp(ids[y.candidate]))
    });
    list.truncate(opts.list_len);
}

/// A candidate's lottery number: FNV-1a over `id`, keyed by `seed`, through
/// the SplitMix64 finalizer. Stable across platforms and releases.
pub(crate) fn lottery(seed: u64, id: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ seed;
    for b in id.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

#[cfg(test)]
mod tests;
