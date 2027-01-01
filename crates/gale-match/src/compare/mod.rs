//! Comparing two ways to fill the same market: deferred acceptance on both
//! sides' preferences, and a random draw among the qualified.
//!
//! Both read the same pinned graph and the same hard eligibility rules. The
//! random draw ignores preferences; it is what "anyone qualified will do"
//! looks like. Each outcome is then measured against the preferences: how
//! many got their first choice, how far down their lists each side went, and
//! how many blocking pairs it leaves (an applicant and a vacancy who would
//! both rather have each other).
//!
//! Lists are not truncated here, so the two outcomes are judged on every
//! eligible pair. Nothing is stored.

mod baseline;
mod rounds;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use gale_doe::{Applicant, GeoPoint, Market, SchoolProfile, Vacancy};
use gale_engine::{
    deferred_acceptance_with_trace, is_stable, ApplicantId, EmployerId, Instance, Matching,
    Proposer,
};
use gale_store::{Database, ExternalId};
use serde::{Deserialize, Serialize};

use crate::build::{BuildOptions, Preferences, Ranked, Score};
use crate::error::MatchError;
use crate::pin::{AsOf, Pin};
use crate::policy::MatchPolicy;
use crate::run::{stability, BlockingPairRef};
use crate::summary::{applicant_rank, vacancy_rank};

pub use rounds::{Hold, Round};

/// What to compare.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareRequest {
    pub as_of: AsOf,
    pub policy: MatchPolicy,
    /// Seeds the tie-breaking lottery and the random draw.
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
pub struct ComparedApplicant {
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
pub struct ComparedVacancy {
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

/// How good an outcome is, measured against both sides' preferences.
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
    pub blocking_pairs: usize,
    /// Applicants in at least one blocking pair: each has somewhere better
    /// to go that would take them.
    pub applicants_with_a_better_offer: usize,
}

/// One way of filling the market, and how it measures up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub quality: Quality,
    /// Per applicant, in market order.
    pub placements: Vec<Placement>,
    pub blocking_pairs: Vec<BlockingPairRef>,
    /// How the outcome came about, step by step: rounds of deferred
    /// acceptance, or the random draw's turns. Replaying every round's
    /// moves gives `placements`.
    pub rounds: Vec<Round>,
}

/// The same market filled two ways.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub pin: Pin,
    pub policy: String,
    pub seed: u64,
    pub seats: u64,
    pub applicants: Vec<ComparedApplicant>,
    pub vacancies: Vec<ComparedVacancy>,
    /// Applicant-proposing deferred acceptance on both sides' lists.
    pub deferred_acceptance: Outcome,
    /// Applicants in lottery order, each taking a random open seat among the
    /// vacancies they are eligible for.
    pub random: Outcome,
}

/// Fill the market pinned by `request` both ways and measure each.
pub fn compare(store: &Database, request: &CompareRequest) -> Result<Comparison, MatchError> {
    let pin = Pin::resolve(request.as_of, store)?;
    let market = Market::from_snapshot(&pin.snapshot(store)?);
    let options = BuildOptions {
        list_len: usize::MAX,
        seed: request.seed,
    };
    let prefs = Preferences::build(&market, &request.policy, options, pin.hiring_date());
    let instance = prefs.instance(&market);

    let stable = deferred_acceptance_with_trace(&instance, Proposer::Applicants)?;
    let turns = baseline::random_among_eligible(&market, &prefs, request.seed);
    let mut assigned = vec![None; market.applicants.len()];
    for &(i, pick) in &turns {
        assigned[i] = pick.map(|j| EmployerId::new(j as u32));
    }
    let drawn = Matching::from_assignments(&instance, assigned)?;

    let vacancy_id = |j: usize| market.vacancies[j].node.external_id.clone();
    let applicant_id = |i: usize| market.applicants[i].node.external_id.clone();
    Ok(Comparison {
        pin,
        policy: request.policy.name.clone(),
        seed: request.seed,
        seats: instance.capacity.iter().map(|&c| u64::from(c)).sum(),
        applicants: market
            .applicants
            .iter()
            .zip(&prefs.applicants)
            .map(|(a, list)| ComparedApplicant {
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
                ComparedVacancy {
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
        deferred_acceptance: outcome(
            &market,
            &prefs,
            &instance,
            &stable,
            rounds::of_trace(&market, stable.trace().unwrap_or_default()),
        ),
        random: outcome(
            &market,
            &prefs,
            &instance,
            &drawn,
            rounds::of_turns(&market, &turns),
        ),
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

/// Measure `matching` against `prefs`.
fn outcome(
    market: &Market,
    prefs: &Preferences,
    instance: &Instance,
    matching: &Matching,
    rounds: Vec<Round>,
) -> Outcome {
    let placements: Vec<Placement> = market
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
        .collect();
    let blocking_pairs = stability(market, is_stable(instance, matching)).blocking_pairs;
    let movers: BTreeSet<&ExternalId> = blocking_pairs.iter().map(|b| &b.applicant).collect();

    Outcome {
        quality: Quality {
            matched: matching.matched_count(),
            first_choice: placements
                .iter()
                .filter(|p| p.applicant_rank == Some(1))
                .count(),
            mean_applicant_rank: mean(ranks(&placements, |p| p.applicant_rank)),
            mean_vacancy_rank: mean(ranks(&placements, |p| p.vacancy_rank)),
            mean_distance_km: mean(placements.iter().filter_map(|p| p.distance_km)),
            blocking_pairs: blocking_pairs.len(),
            applicants_with_a_better_offer: movers.len(),
        },
        placements,
        blocking_pairs,
        rounds,
    }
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
