//! Typed preference traits with validated weights for applicants and schools.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use chrono::NaiveDate;

use crate::applicant::{Applicant, Language};
use crate::credentials::{LicenseArea, BILINGUAL_EXTENSION_CODE, GIFTED_EXTENSION_CODE};
use crate::data::{Borough, SchoolBand};
use crate::employer::{InstructionalSetting, SchoolProfile, SchoolType, Vacancy};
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

impl SchoolPreference {
    /* Getters */

    /// True if `applicant` has the trait this preference asks for on `as_of`.
    pub fn is_met_by(&self, applicant: &Applicant, as_of: NaiveDate) -> bool {
        let holds_extension = |code: &str| {
            applicant
                .extensions
                .iter()
                .any(|e| e.code.as_str() == code && e.is_valid_on(as_of))
        };
        match self {
            Self::GradeBandExperience { band, min_years } => {
                applicant.experienced_bands.contains(band)
                    && min_years.is_none_or(|m| applicant.years_experience >= m)
            }
            Self::BilingualExtension { language } => {
                holds_extension(BILINGUAL_EXTENSION_CODE)
                    && language.is_none_or(|l| applicant.has_language_on(l, as_of))
            }
            Self::ShortageArea { area } => applicant.licenses.iter().any(|l| l.area == *area),
            Self::MinimumSeniority { min_years } => applicant
                .seniority
                .as_ref()
                .is_some_and(|s| s.years_of_service >= *min_years),
            Self::LanguageFluency { language } => applicant.has_language_on(*language, as_of),
            Self::GiftedExtension => holds_extension(GIFTED_EXTENSION_CODE),
            Self::PriorDoeService => applicant.status.has_prior_doe_service(),
        }
    }
}

impl ApplicantPreference {
    /* Getters */

    /// True if `vacancy`, posted by `school`, has what this preference asks
    /// for. `commute_minutes` is the estimated commute to the school, when
    /// known; a commute preference is unmet without one.
    pub fn is_met_by(
        &self,
        vacancy: &Vacancy,
        school: &SchoolProfile,
        commute_minutes: Option<f64>,
    ) -> bool {
        match self {
            Self::Borough { borough } => school.borough == *borough,
            Self::District { district } => school.district == *district,
            Self::MaxCommuteMinutes { minutes } => {
                commute_minutes.is_some_and(|m| m <= f64::from(*minutes))
            }
            Self::GradeBand { band } => school.band == *band,
            Self::SchoolType { school_type } => school.school_type == *school_type,
            Self::HardToStaff => school.hard_to_staff,
            Self::InstructionalSetting { setting } => vacancy.setting == *setting,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::applicant::{ApplicantStatus, ClearanceStatus};
    use crate::credentials::{Extension, ExtensionKind, Subject};
    use crate::employer::DateWindow;
    use crate::grade::GradeSpan;
    use crate::ids::{ApplicantId, CertificateCode, SchoolDbn, VacancyId};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn maria_is_bilingual_in_spanish_and_meets_a_spanish_bilingual_preference_only() {
        // Maria holds the Bilingual Education Extension for Spanish since 2022.
        let maria = Applicant::new(
            ApplicantId::new("maria").unwrap(),
            "Maria",
            ApplicantStatus::NewHire,
            ClearanceStatus::Cleared,
        )
        .with_extension(
            Extension::new(
                CertificateCode::new(BILINGUAL_EXTENSION_CODE).unwrap(),
                ExtensionKind::Bilingual,
                "Bilingual Education Extension",
                date(2022, 5, 1),
                None,
            )
            .with_language(Language::Spanish),
        );
        let on = date(2026, 6, 1);

        let spanish = SchoolPreference::BilingualExtension {
            language: Some(Language::Spanish),
        };
        let mandarin = SchoolPreference::BilingualExtension {
            language: Some(Language::Mandarin),
        };
        assert!(spanish.is_met_by(&maria, on));
        assert!(!mandarin.is_met_by(&maria, on));
        // Before the extension was issued, she does not meet it.
        assert!(!spanish.is_met_by(&maria, date(2021, 1, 1)));
        // A new hire has no prior DOE service.
        assert!(!SchoolPreference::PriorDoeService.is_met_by(&maria, on));
    }

    #[test]
    fn alice_wants_brooklyn_within_thirty_minutes_and_ps_11_is_in_brooklyn() {
        let ps_11 = SchoolProfile {
            dbn: SchoolDbn::new("15K011").unwrap(),
            name: "P.S. 11".into(),
            district: DistrictNumber::new(15).unwrap(),
            borough: Borough::Brooklyn,
            band: SchoolBand::Elementary,
            school_type: SchoolType::Traditional,
            hard_to_staff: false,
            shortage_areas: Vec::new(),
        };
        let vacancy = Vacancy::new(
            VacancyId::new("ps-11-1").unwrap(),
            ps_11.dbn.clone(),
            LicenseArea::Childhood1To6,
            Subject::CommonBranch,
            GradeSpan::grades_1_6(),
            1,
            DateWindow::new(date(2026, 5, 1), date(2026, 7, 31)).unwrap(),
        );

        let brooklyn = ApplicantPreference::Borough {
            borough: Borough::Brooklyn,
        };
        let commute = ApplicantPreference::MaxCommuteMinutes { minutes: 30 };
        assert!(brooklyn.is_met_by(&vacancy, &ps_11, None));
        assert!(commute.is_met_by(&vacancy, &ps_11, Some(25.0)));
        assert!(!commute.is_met_by(&vacancy, &ps_11, Some(45.0)));
        // Without a commute estimate, a commute preference is not met.
        assert!(!commute.is_met_by(&vacancy, &ps_11, None));
        assert!(!ApplicantPreference::HardToStaff.is_met_by(&vacancy, &ps_11, None));
    }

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
