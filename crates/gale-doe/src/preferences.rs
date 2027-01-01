//! Typed preference traits with validated weights for applicants and schools.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::applicant::Language;
use crate::credentials::LicenseArea;
use crate::data::{Borough, SchoolBand};
use crate::employer::{InstructionalSetting, SchoolType};
use crate::ids::DistrictNumber;

/// Errors returned while constructing weighted preferences.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum PreferenceError {
    #[error("preference weight must be finite and non-negative, got {0}")]
    InvalidWeight(f64),
}

/// A typed preference paired with a finite, non-negative weight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeightedTrait<T> {
    pub trait_spec: T,
    pub weight: f64,
}

impl<T> WeightedTrait<T> {
    /// Pair a typed trait with a finite, non-negative preference weight.
    pub fn new(trait_spec: T, weight: f64) -> Result<Self, PreferenceError> {
        if !weight.is_finite() || weight < 0.0 {
            return Err(PreferenceError::InvalidWeight(weight));
        }
        let weight = if weight == 0.0 { 0.0 } else { weight };
        Ok(Self { trait_spec, weight })
    }

    /* Getters */

    pub fn trait_spec(&self) -> &T {
        &self.trait_spec
    }

    pub fn weight(&self) -> f64 {
        self.weight
    }
}

/// Soft preference held by a school or vacancy when ranking eligible applicants.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SchoolPreference {
    /// Prefers applicants with prior experience in a school grade band.
    GradeBandExperience {
        band: SchoolBand,
        #[serde(skip_serializing_if = "Option::is_none")]
        min_years: Option<u16>,
    },
    /// Prefers applicants holding an NYSED Bilingual Education Extension.
    BilingualExtension {
        #[serde(skip_serializing_if = "Option::is_none")]
        language: Option<Language>,
    },
    /// Prefers applicants certified in a shortage / high-need license area.
    ShortageArea { area: LicenseArea },
    /// Prefers applicants with at least `min_years` of DOE seniority.
    MinimumSeniority { min_years: u16 },
    /// Prefers applicants fluent in a specific community language.
    LanguageFluency { language: Language },
    /// Prefers applicants holding the NYSED Gifted Education Extension (`9170`).
    GiftedExtension,
    /// Prefers applicants with prior NYC DOE service (current, ATR, or returning).
    PriorDoeService,
}

/// Soft preference held by an applicant when ranking eligible vacancies.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApplicantPreference {
    /// Prefers schools in a specific NYC borough.
    Borough { borough: Borough },
    /// Prefers schools in a specific NYC DOE district.
    District { district: DistrictNumber },
    /// Prefers schools within a target maximum commute time in minutes.
    MaxCommuteMinutes { minutes: u16 },
    /// Prefers teaching in a specific school grade band.
    GradeBand { band: SchoolBand },
    /// Prefers a specific school type (e.g. dual language, specialized, District 75).
    SchoolType { school_type: SchoolType },
    /// Prefers hard-to-staff schools (e.g. Bronx Plan salary differential).
    HardToStaff,
    /// Prefers a particular instructional setting (general ed, ICT, self-contained).
    InstructionalSetting { setting: InstructionalSetting },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_traits_accept_finite_non_negative_weights_and_reject_invalid_ones() {
        let pref = WeightedTrait::new(
            SchoolPreference::BilingualExtension {
                language: Some(Language::Spanish),
            },
            0.85,
        )
        .unwrap();
        assert_eq!(pref.weight(), 0.85);
        assert!(matches!(
            pref.trait_spec(),
            SchoolPreference::BilingualExtension {
                language: Some(Language::Spanish)
            }
        ));

        let applicant_pref =
            WeightedTrait::new(ApplicantPreference::MaxCommuteMinutes { minutes: 35 }, 0.6)
                .unwrap();
        assert_eq!(applicant_pref.weight(), 0.6);

        assert!(matches!(
            WeightedTrait::new(ApplicantPreference::HardToStaff, -0.1),
            Err(PreferenceError::InvalidWeight(_))
        ));
        assert!(matches!(
            WeightedTrait::new(ApplicantPreference::HardToStaff, f64::NAN),
            Err(PreferenceError::InvalidWeight(_))
        ));
        assert!(matches!(
            WeightedTrait::new(ApplicantPreference::HardToStaff, f64::INFINITY),
            Err(PreferenceError::InvalidWeight(_))
        ));
    }
}
