//! From a typed market to a [`gale_sim::World`]: who may work where, and
//! what each side thinks of each pair before policy and noise.
//!
//! The world's employers are vacancies, not schools, as in `gale match`:
//! eligibility is per vacancy (license area, grade span), and a vacancy's
//! seats are its capacity. A vacancy is hard-to-staff when its school is.
//!
//! Each applicant's candidates are the eligible vacancies it scores
//! highest, at most [`DEFAULT_LIST_LEN`] of them (ties by vacancy id), so
//! the world stays sparse however large the market is. Both sides' values
//! are the match policy's scores; excessed priority is left to the
//! simulation policy. Nobody has an outside option: any candidate beats
//! being unplaced, and any candidate beats an open seat.

use std::cmp::Ordering;

use chrono::NaiveDate;
use gale_doe::{eligible, Market};
use gale_sim::{Eligibility, Features, PairFeatures, SchoolFeatures, TeacherFeatures, World};

use crate::build::{score, DEFAULT_LIST_LEN};
use crate::policy::MatchPolicy;
use crate::signals::Signals;

/// The world `market` makes on hiring date `on`, scored under `policy`,
/// with draws adding Gumbel noise of scale `taste_noise`.
pub fn world_of(
    market: &Market,
    signals: &Signals,
    policy: &MatchPolicy,
    taste_noise: f64,
    on: NaiveDate,
) -> World {
    let pairs = market
        .applicants
        .iter()
        .map(|a| {
            let mut candidates: Vec<(usize, f64)> = market
                .vacancies
                .iter()
                .enumerate()
                .filter(|(_, v)| eligible(&a.applicant, &v.vacancy, on).is_ok())
                .map(|(j, v)| {
                    let s = market.school_of(v);
                    let value = score::applicant_score(a, v, s, signals, &policy.applicant);
                    (j, value.total)
                })
                .collect();
            let id = |j: usize| market.vacancies[j].node.external_id.as_str();
            candidates.sort_by(|(x, ux), (y, uy)| {
                uy.partial_cmp(ux)
                    .unwrap_or(Ordering::Equal)
                    .then_with(|| id(*x).cmp(id(*y)))
            });
            candidates.truncate(DEFAULT_LIST_LEN);
            candidates
                .into_iter()
                .map(|(j, teacher_value)| {
                    let v = &market.vacancies[j];
                    let s = market.school_of(v);
                    PairFeatures {
                        school: j,
                        eligibility: Eligibility::Eligible,
                        teacher_value,
                        school_value: score::school_score(a, v, s, signals, &policy.school, on)
                            .total,
                    }
                })
                .collect()
        })
        .collect();

    World {
        teachers: market
            .applicants
            .iter()
            .map(|a| a.node.external_id.to_string())
            .collect(),
        schools: market
            .vacancies
            .iter()
            .map(|v| v.node.external_id.to_string())
            .collect(),
        seats: market
            .vacancies
            .iter()
            .map(|v| u32::from(v.vacancy.seats))
            .collect(),
        features: Features {
            teachers: market
                .applicants
                .iter()
                .map(|a| TeacherFeatures {
                    excessed: a.is_excessed(),
                    outside_option: f64::NEG_INFINITY,
                })
                .collect(),
            schools: market
                .vacancies
                .iter()
                .map(|v| SchoolFeatures {
                    hard_to_staff: market.school_of(v).profile.hard_to_staff,
                    outside_option: f64::NEG_INFINITY,
                })
                .collect(),
            pairs,
        },
        taste_noise,
    }
}
