//! Each side's score of the other: a weighted sum of typed-trait
//! preferences, graph features and similarity signals.
//!
//! A score keeps its non-zero terms by name (`parts`), so `gale explain` can
//! say why one vacancy outranks another.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use gale_doe::{MarketApplicant, MarketSchool, MarketVacancy, BILINGUAL_EXTENSION_CODE};
use serde::{Deserialize, Serialize};

use crate::policy::{ApplicantWeights, ExcessedPriority, SchoolWeights, Tiebreak};
use crate::signals::Signals;

/// Assumed door-to-door travel time per kilometre, used to check a
/// `max_commute_minutes` preference against the straight-line distance.
pub const COMMUTE_MINUTES_PER_KM: f64 = 3.0;

/// A score and the named terms that sum to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub total: f64,
    /// Ranked above every candidate without priority, whatever the total
    /// (excessed teachers under `excessed_priority = "first"`).
    pub priority: bool,
    /// Years of service in the vacancy's license area, breaking exact ties
    /// before the lottery (schools' scores under `tiebreak = "seniority"`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub seniority: u16,
    /// Non-zero `weight × feature` terms by feature name.
    pub parts: BTreeMap<String, f64>,
}

impl Score {
    fn new() -> Self {
        Self {
            total: 0.0,
            priority: false,
            seniority: 0,
            parts: BTreeMap::new(),
        }
    }

    fn add(&mut self, name: &str, weight: f64, value: f64) {
        let term = weight * value;
        if term != 0.0 && term.is_finite() {
            self.total += term;
            self.parts.insert(name.to_string(), term);
        }
    }
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

fn flag(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

/// Applicant `a`'s score of vacancy `v` at school `s`.
pub fn applicant_score(
    a: &MarketApplicant,
    v: &MarketVacancy,
    s: &MarketSchool,
    signals: &Signals,
    w: &ApplicantWeights,
) -> Score {
    let mut score = Score::new();
    let distance = a.home.zip(s.location).map(|(h, l)| h.distance_km(l));
    let commute = distance.map(|d| d * COMMUTE_MINUTES_PER_KM);

    let stated: f64 = a
        .applicant
        .preferences
        .iter()
        .filter(|p| p.trait_spec.is_met_by(&v.vacancy, &s.profile, commute))
        .map(|p| p.weight)
        .sum();
    score.add("stated", w.stated, stated);
    if let Some(d) = distance {
        score.add("distance_km", w.distance_km, d);
    }
    score.add(
        "same_borough",
        w.same_borough,
        flag(a.home_borough == Some(s.profile.borough)),
    );
    score.add("hts", w.hts, flag(s.profile.hard_to_staff));
    if let Some(e) = s.enrolment {
        score.add("enrolment", w.enrolment, f64::from(e) / 1000.0);
    }
    if let Some(n) = s.need_index {
        score.add("need_index", w.need_index, n);
    }
    score.add(
        "incumbent",
        w.incumbent,
        flag(a.employed_at.as_ref() == Some(&s.node.external_id)),
    );
    score.add("graph", w.graph, signals.graph(a, v, s));
    if let Some(sim) = signals.semantic(a, v, s) {
        score.add("semantic", w.semantic, sim);
    }
    score
}

/// School `s`'s score of applicant `a` for vacancy `v`, on `on`.
pub fn school_score(
    a: &MarketApplicant,
    v: &MarketVacancy,
    s: &MarketSchool,
    signals: &Signals,
    w: &SchoolWeights,
    on: NaiveDate,
) -> Score {
    let mut score = Score::new();
    let app = &a.applicant;

    let stated: f64 = v
        .vacancy
        .preferred_traits
        .iter()
        .filter(|p| p.trait_spec.is_met_by(app, on))
        .map(|p| p.weight)
        .sum();
    score.add("stated", w.stated, stated);
    score.add(
        "experience_years",
        w.experience_years,
        f64::from(app.years_experience),
    );
    score.add("excessed", w.excessed, flag(a.is_excessed()));
    let bilingual = app
        .extensions
        .iter()
        .any(|e| e.code.as_str() == BILINGUAL_EXTENSION_CODE && e.is_valid_on(on));
    score.add("bilingual_ext", w.bilingual_ext, flag(bilingual));
    let licensed = app
        .licenses
        .iter()
        .any(|l| l.area == v.vacancy.license_area);
    score.add("cert_match", w.cert_match, flag(licensed));
    score.add("graph", w.graph, signals.graph(a, v, s));
    if let Some(sim) = signals.semantic(a, v, s) {
        score.add("semantic", w.semantic, sim);
    }
    score.priority = w.excessed_priority == ExcessedPriority::First && a.is_excessed();
    if w.tiebreak == Tiebreak::Seniority {
        score.seniority = app
            .seniority
            .as_ref()
            .filter(|s| s.license_area == v.vacancy.license_area)
            .map_or(0, |s| s.years_of_service);
    }
    score
}
