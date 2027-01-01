//! The whole pinned pool and its match, in one value a reader can explore:
//! every applicant and vacancy with its profile and ranked list, where
//! everyone was placed, how the match formed round by round, and how good
//! it is by both sides' preferences.
//!
//! Lists are not truncated here, so the match is judged on every eligible
//! pair. Nothing is stored; `gale match` is the stored run.

mod rounds;
#[cfg(test)]
mod tests;

use gale_doe::{Applicant, GeoPoint, Market, SchoolProfile, Vacancy};
use gale_engine::{
    deferred_acceptance_with_trace, is_stable, ApplicantId, EmployerId, Matching, Proposer,
};
use gale_store::{Database, ExternalId};
use serde::{Deserialize, Serialize};

use crate::build::{BuildOptions, Preferences, Ranked, Score};
use crate::error::MatchError;
use crate::pin::{AsOf, Pin};
use crate::policy::MatchPolicy;
use crate::summary::{applicant_rank, vacancy_rank};

pub use rounds::{Hold, Round};

/// Which pool to read, and how to rank it.
#[derive(Debug, Clone, PartialEq)]
pub struct PoolRequest {
    pub as_of: AsOf,
    pub policy: MatchPolicy,
    /// Seeds the tie-breaking lottery.
    pub seed: u64,
}

/// One entry of a ranked list: who, and the owner's score of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub id: ExternalId,
    pub score: Score,
}

/// An applicant and every vacancy they are eligible for, best first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoolApplicant {
    pub id: ExternalId,
    pub label: String,
    /// Where the applicant lives, when the graph says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<GeoPoint>,
    /// What the graph says about them: status, certificates, licenses,
    /// experience, languages and stated preferences.
    pub profile: Applicant,
    pub list: Vec<Choice>,
}

/// A vacancy and every applicant eligible for it, best first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoolVacancy {
    pub id: ExternalId,
    pub label: String,
    pub school: String,
    pub license_area: String,
    pub borough: String,
    pub seats: u32,
    /// Where the school is, when the graph says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<GeoPoint>,
    /// The posting: subject, setting, grades and what the school prefers.
    pub posting: Vacancy,
    /// The school: district, band, type, whether it is hard to staff.
    pub school_profile: SchoolProfile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enrolment: Option<u32>,
    /// Economic Need Index, `0..=1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub need_index: Option<f64>,
    pub list: Vec<Choice>,
}

/// Where one applicant ended up, and how each side ranked the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub applicant: ExternalId,
    pub vacancy: Option<ExternalId>,
    /// 1-based rank of the vacancy on the applicant's list.
    pub applicant_rank: Option<u32>,
    /// 1-based rank of the applicant on the vacancy's list.
    pub vacancy_rank: Option<u32>,
    /// Straight-line distance from the applicant's home to the school.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_km: Option<f64>,
}

/// How good the match is, measured against both sides' preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quality {
    pub matched: usize,
    /// Matched applicants placed at the top of their own list.
    pub first_choice: usize,
    pub mean_applicant_rank: Option<f64>,
    pub mean_vacancy_rank: Option<f64>,
    /// Mean straight-line distance from home to school, over the placed
    /// applicants whose home and school locations are both known.
    pub mean_distance_km: Option<f64>,
    /// Pairs who would both rather have each other than what they got.
    /// Deferred acceptance leaves none; this is the check that it did.
    pub blocking_pairs: usize,
}

/// A pinned pool, matched by applicant-proposing deferred acceptance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub pin: Pin,
    pub policy: String,
    pub seed: u64,
    pub seats: u64,
    pub applicants: Vec<PoolApplicant>,
    pub vacancies: Vec<PoolVacancy>,
    pub quality: Quality,
    /// Per applicant, in market order.
    pub placements: Vec<Placement>,
    /// How the match formed, round by round. Replaying every round's moves
    /// gives `placements`.
    pub rounds: Vec<Round>,
}

/// Read the pool pinned by `request`, match it and measure the match.
pub fn pool(store: &Database, request: &PoolRequest) -> Result<Pool, MatchError> {
    let pin = Pin::resolve(request.as_of, store)?;
    let market = Market::from_snapshot(&pin.snapshot(store)?);
    let options = BuildOptions {
        list_len: usize::MAX,
        seed: request.seed,
    };
    let prefs = Preferences::build(&market, &request.policy, options, pin.hiring_date());
    let instance = prefs.instance(&market);
    let matching = deferred_acceptance_with_trace(&instance, Proposer::Applicants)?;
    let placements = placements(&market, &prefs, &matching);
    let blocking_pairs = is_stable(&instance, &matching).err().map_or(0, |b| b.len());

    let vacancy_id = |j: usize| market.vacancies[j].node.external_id.clone();
    let applicant_id = |i: usize| market.applicants[i].node.external_id.clone();
    Ok(Pool {
        pin,
        policy: request.policy.name.clone(),
        seed: request.seed,
        seats: instance.capacity.iter().map(|&c| u64::from(c)).sum(),
        applicants: market
            .applicants
            .iter()
            .zip(&prefs.applicants)
            .map(|(a, list)| PoolApplicant {
                id: a.node.external_id.clone(),
                label: a.node.label.clone(),
                home: a.home,
                profile: a.applicant.clone(),
                list: choices(list, vacancy_id),
            })
            .collect(),
        vacancies: market
            .vacancies
            .iter()
            .zip(&prefs.vacancies)
            .map(|(v, list)| {
                let school = market.school_of(v);
                PoolVacancy {
                    id: v.node.external_id.clone(),
                    label: v.node.label.clone(),
                    school: school.node.label.clone(),
                    license_area: v.vacancy.license_area.as_str().to_string(),
                    borough: school.profile.borough.to_string(),
                    seats: u32::from(v.vacancy.seats),
                    location: school.location,
                    posting: v.vacancy.clone(),
                    school_profile: school.profile.clone(),
                    enrolment: school.enrolment,
                    need_index: school.need_index,
                    list: choices(list, applicant_id),
                }
            })
            .collect(),
        quality: Quality {
            matched: matching.matched_count(),
            first_choice: placements
                .iter()
                .filter(|p| p.applicant_rank == Some(1))
                .count(),
            mean_applicant_rank: mean(ranks(&placements, |p| p.applicant_rank)),
            mean_vacancy_rank: mean(ranks(&placements, |p| p.vacancy_rank)),
            mean_distance_km: mean(placements.iter().filter_map(|p| p.distance_km)),
            blocking_pairs,
        },
        placements,
        rounds: rounds::of_trace(&market, matching.trace().unwrap_or_default()),
    })
}

fn choices(list: &[Ranked], id: impl Fn(usize) -> ExternalId) -> Vec<Choice> {
    list.iter()
        .map(|r| Choice {
            id: id(r.candidate),
            score: r.score.clone(),
        })
        .collect()
}

/// Where `matching` put each applicant, in market order.
fn placements(market: &Market, prefs: &Preferences, matching: &Matching) -> Vec<Placement> {
    market
        .applicants
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let j = matching
                .employer_of(ApplicantId::new(i as u32))
                .map(EmployerId::index);
            Placement {
                applicant: a.node.external_id.clone(),
                vacancy: j.map(|j| market.vacancies[j].node.external_id.clone()),
                applicant_rank: j.and_then(|j| applicant_rank(prefs, i, j)),
                vacancy_rank: j.and_then(|j| vacancy_rank(prefs, i, j)),
                distance_km: j.and_then(|j| {
                    let school = market.school_of(&market.vacancies[j]);
                    Some(a.home?.distance_km(school.location?))
                }),
            }
        })
        .collect()
}

fn ranks<'a>(
    placements: &'a [Placement],
    rank: impl Fn(&Placement) -> Option<u32> + 'a,
) -> impl Iterator<Item = f64> + 'a {
    placements.iter().filter_map(rank).map(f64::from)
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / f64::from(n))
}
