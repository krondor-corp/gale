//! The features the planted utilities in `truth.json` are linear in.
//!
//! For teacher `i` and a vacancy at school `j`:
//!
//! ```text
//! u_ij = Σ_k truth.teacher[k] · teacher(i, j)[k] + ε_ij
//! v_ji = Σ_k truth.school[k]  · school(i, j)[k]  + η_ji
//! ```
//!
//! with ε, η i.i.d. `truth.noise` (Gumbel) of scale `truth.scale`, and
//! `truth.outside_option` the utility of staying unmatched. Every feature is
//! computable from the ingested graph:
//!
//! | Side | Feature | Definition |
//! |------|---------|------------|
//! | teacher | `distance_km` | Haversine km from the applicant's `lat`/`lon` to the school's |
//! | teacher | `same_borough` | 1 if `home_borough` equals the school's `borough` |
//! | teacher | `band_match` | 1 if the applicant `prefers` the school's `grade_band` |
//! | teacher | `hts` | 1 if the school is `hard_to_staff` |
//! | teacher | `enrolment` | School `enrolment` in thousands of students |
//! | teacher | `need_index` | School `need_index` (Economic Need Index, 0–1) |
//! | teacher | `incumbent` | 1 if the applicant is `employed_at` the school |
//! | school | `experience_years` | Applicant `years_experience` |
//! | school | `excessed` | 1 if the applicant's `status` is `excessed_atr` |
//! | school | `bilingual_ext` | 1 if the applicant `holds_extension` 7093 |
//! | school | `cert_match` | 1 if the applicant `holds_license` the vacancy `requires_license` |

use std::collections::BTreeMap;

use crate::dist::Status;
use crate::world::{SeedApplicant, SeedSchool, SeedVacancy};

/// Feature values keyed by feature name.
pub type Features = BTreeMap<&'static str, f64>;

const EARTH_RADIUS_KM: f64 = 6371.0;

/// What teacher `a` sees in the vacancy `v` at school `s`.
pub fn teacher(a: &SeedApplicant, v: &SeedVacancy, s: &SeedSchool) -> Features {
    teacher_at(a, v.school, s)
}

/// What teacher `a` sees in school `s`, index `school` in the world (a
/// vacancy there, or staying put if `a` works there).
pub fn teacher_at(a: &SeedApplicant, school: usize, s: &SeedSchool) -> Features {
    let sch = s.school;
    let incumbent = a.is_employed() && a.school == Some(school);
    Features::from([
        (
            "distance_km",
            haversine_km(a.home.lat, a.home.lon, sch.lat, sch.lon),
        ),
        ("same_borough", flag(a.home.borough == sch.borough)),
        ("band_match", flag(a.preferred_band == sch.band)),
        ("hts", flag(s.hard_to_staff)),
        ("enrolment", f64::from(sch.enrolment) / 1000.0),
        ("need_index", sch.need_index),
        ("incumbent", flag(incumbent)),
    ])
}

/// What the school posting `v` sees in teacher `a`.
pub fn school(a: &SeedApplicant, v: &SeedVacancy) -> Features {
    Features::from([
        ("experience_years", f64::from(a.seniority)),
        ("excessed", flag(a.status == Status::ExcessedAtr)),
        ("bilingual_ext", flag(a.bilingual_ext.is_some())),
        (
            "cert_match",
            flag(a.certs.iter().any(|c| c.license == v.license)),
        ),
    ])
}

/// The deterministic part of a utility: coefficients dotted with features.
pub fn utility(coefficients: &BTreeMap<String, f64>, features: &Features) -> f64 {
    features
        .iter()
        .map(|(k, x)| coefficients.get(*k).copied().unwrap_or(0.0) * x)
        .sum()
}

fn flag(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = p2 - p1;
    let dl = (lon2 - lon1).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * h.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn city_hall_to_yankee_stadium_is_about_fifteen_km() {
        let km = haversine_km(40.7128, -74.0060, 40.8296, -73.9262);
        assert!((km - 14.6).abs() < 0.5, "{km}");
    }
}
