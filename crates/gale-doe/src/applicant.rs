//! Applicant domain model: candidates, current DOE teachers (Open Market
//! Transfer), excessed / ATR teachers, and returning teachers.

use std::fmt;
use std::str::FromStr;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::credentials::{
    Certificate, DoeLicense, Extension, LicenseArea, TenureArea, BILINGUAL_EXTENSION_CODE,
};
use crate::data::{Borough, SchoolBand};
use crate::ids::{ApplicantId, DistrictNumber, SchoolDbn};
use crate::preferences::{ApplicantPreference, WeightedTrait};

/// Language of instruction or fluency relevant to NYC DOE schools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    English,
    Spanish,
    Mandarin,
    Cantonese,
    Arabic,
    Bengali,
    HaitianCreole,
    Russian,
    French,
    Korean,
    Urdu,
    Polish,
    Asl,
}

impl Language {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::English => "english",
            Self::Spanish => "spanish",
            Self::Mandarin => "mandarin",
            Self::Cantonese => "cantonese",
            Self::Arabic => "arabic",
            Self::Bengali => "bengali",
            Self::HaitianCreole => "haitian_creole",
            Self::Russian => "russian",
            Self::French => "french",
            Self::Korean => "korean",
            Self::Urdu => "urdu",
            Self::Polish => "polish",
            Self::Asl => "asl",
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Language {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "english" | "en" => Ok(Self::English),
            "spanish" | "es" => Ok(Self::Spanish),
            "mandarin" | "zh" => Ok(Self::Mandarin),
            "cantonese" | "yue" => Ok(Self::Cantonese),
            "arabic" | "ar" => Ok(Self::Arabic),
            "bengali" | "bn" => Ok(Self::Bengali),
            "haitian_creole" | "ht" => Ok(Self::HaitianCreole),
            "russian" | "ru" => Ok(Self::Russian),
            "french" | "fr" => Ok(Self::French),
            "korean" | "ko" => Ok(Self::Korean),
            "urdu" | "ur" => Ok(Self::Urdu),
            "polish" | "pl" => Ok(Self::Polish),
            "asl" => Ok(Self::Asl),
            other => Err(other.to_string()),
        }
    }
}

/// Employment / hiring pathway status of an applicant in NYC DOE.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApplicantStatus {
    /// External candidate entering the DOE (TeachNYC, Teaching Fellows, student teacher).
    NewHire,
    /// Currently appointed DOE teacher seeking an Open Market Transfer (or an
    /// administrative transfer with a principal release outside the window).
    CurrentDoe {
        current_school: SchoolDbn,
        principal_release: bool,
    },
    /// Excessed teacher / Absent Teacher Reserve (UFT Article 17B). Retains
    /// citywide seniority and is not blocked by the Open Market closing date.
    ExcessedAtr {
        #[serde(skip_serializing_if = "Option::is_none")]
        former_school: Option<SchoolDbn>,
    },
    /// Former DOE teacher returning via Withdrawal of Resignation. Returning
    /// within five years preserves eligibility to reinstate prior tenure.
    Returning {
        #[serde(skip_serializing_if = "Option::is_none")]
        resigned_on: Option<NaiveDate>,
    },
}

impl ApplicantStatus {
    /// True if the applicant is a current appointed DOE teacher subject to the
    /// Open Market Transfer window unless they hold a principal release.
    pub const fn requires_transfer_window(&self) -> bool {
        matches!(
            self,
            Self::CurrentDoe {
                principal_release: false,
                ..
            }
        )
    }

    /// True if the applicant has current or prior NYC DOE pedagogical service.
    pub const fn has_prior_doe_service(&self) -> bool {
        !matches!(self, Self::NewHire)
    }
}

/// NYC DOE Office of Personnel Investigation (OPI) / PETS fingerprint clearance status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClearanceStatus {
    NotStarted,
    Pending,
    Cleared,
    Flagged,
    Revoked,
}

impl ClearanceStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotStarted => "not_started",
            Self::Pending => "pending",
            Self::Cleared => "cleared",
            Self::Flagged => "flagged",
            Self::Revoked => "revoked",
        }
    }

    pub const fn is_cleared(self) -> bool {
        matches!(self, Self::Cleared)
    }
}

impl fmt::Display for ClearanceStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ClearanceStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "not_started" => Ok(Self::NotStarted),
            "pending" => Ok(Self::Pending),
            "cleared" => Ok(Self::Cleared),
            "flagged" => Ok(Self::Flagged),
            "revoked" => Ok(Self::Revoked),
            other => Err(other.to_string()),
        }
    }
}

/// Citywide NYC DOE seniority within a license / tenure area (UFT Article 17B).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seniority {
    pub license_area: LicenseArea,
    pub years_of_service: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_start_date: Option<NaiveDate>,
}

/// Category of free-text statement stored on an applicant for the future semantic layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatementKind {
    TeachingPhilosophy,
    Bio,
    Specialties,
    Other,
}

/// Free-text statement authored by an applicant (consumed by the semantic layer later).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreeTextStatement {
    pub kind: StatementKind,
    pub text: String,
}

/// A teacher candidate or current/former NYC DOE teacher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Applicant {
    pub id: ApplicantId,
    pub name: String,
    pub status: ApplicantStatus,
    pub clearance: ClearanceStatus,
    pub certificates: Vec<Certificate>,
    pub extensions: Vec<Extension>,
    pub licenses: Vec<DoeLicense>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tenure_area: Option<TenureArea>,
    pub tenured: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seniority: Option<Seniority>,
    pub years_experience: u16,
    pub experienced_bands: Vec<SchoolBand>,
    pub languages: Vec<Language>,
    pub willing_boroughs: Vec<Borough>,
    pub willing_districts: Vec<DistrictNumber>,
    pub statements: Vec<FreeTextStatement>,
    pub preferences: Vec<WeightedTrait<ApplicantPreference>>,
}

impl Applicant {
    /// Start building an applicant with minimal required identity, status, and clearance.
    pub fn new(
        id: ApplicantId,
        name: impl Into<String>,
        status: ApplicantStatus,
        clearance: ClearanceStatus,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            status,
            clearance,
            certificates: Vec::new(),
            extensions: Vec::new(),
            licenses: Vec::new(),
            tenure_area: None,
            tenured: false,
            seniority: None,
            years_experience: 0,
            experienced_bands: Vec::new(),
            languages: vec![Language::English],
            willing_boroughs: Vec::new(),
            willing_districts: Vec::new(),
            statements: Vec::new(),
            preferences: Vec::new(),
        }
    }

    /* Getters */

    /// True if the applicant holds an active DOE appointment in `area`.
    pub fn has_appointment_in(&self, area: LicenseArea) -> bool {
        self.licenses
            .iter()
            .any(|lic| lic.area == area && lic.appointed)
    }

    /// True if the applicant speaks `language` (either in `languages` or on a
    /// valid Bilingual Education Extension `7093` on `as_of`).
    pub fn has_language_on(&self, language: Language, as_of: NaiveDate) -> bool {
        self.languages.contains(&language)
            || self.extensions.iter().any(|ext| {
                ext.code.as_str() == BILINGUAL_EXTENSION_CODE
                    && ext.is_valid_on(as_of)
                    && ext.language == Some(language)
            })
    }

    /// True if the applicant is willing to work in `borough` (empty means citywide).
    pub fn is_willing_in_borough(&self, borough: Borough) -> bool {
        self.willing_boroughs.is_empty() || self.willing_boroughs.contains(&borough)
    }

    /// True if the applicant is willing to work in `district` (empty means any district).
    pub fn is_willing_in_district(&self, district: DistrictNumber) -> bool {
        self.willing_districts.is_empty() || self.willing_districts.contains(&district)
    }

    /* Setters */

    pub fn with_certificate(mut self, cert: Certificate) -> Self {
        self.certificates.push(cert);
        self
    }

    pub fn with_extension(mut self, ext: Extension) -> Self {
        self.extensions.push(ext);
        self
    }

    pub fn with_license(mut self, license: DoeLicense) -> Self {
        self.licenses.push(license);
        self
    }

    pub fn with_tenure(mut self, area: TenureArea, tenured: bool, seniority: Seniority) -> Self {
        self.tenure_area = Some(area);
        self.tenured = tenured;
        self.seniority = Some(seniority);
        self
    }

    pub fn with_experience(mut self, years: u16, bands: Vec<SchoolBand>) -> Self {
        self.years_experience = years;
        self.experienced_bands = bands;
        self
    }

    pub fn with_language(mut self, language: Language) -> Self {
        if !self.languages.contains(&language) {
            self.languages.push(language);
        }
        self
    }

    pub fn with_willing_boroughs(mut self, boroughs: Vec<Borough>) -> Self {
        self.willing_boroughs = boroughs;
        self
    }

    pub fn with_willing_districts(mut self, districts: Vec<DistrictNumber>) -> Self {
        self.willing_districts = districts;
        self
    }

    pub fn with_statement(mut self, kind: StatementKind, text: impl Into<String>) -> Self {
        self.statements.push(FreeTextStatement {
            kind,
            text: text.into(),
        });
        self
    }

    pub fn with_preference(mut self, pref: WeightedTrait<ApplicantPreference>) -> Self {
        self.preferences.push(pref);
        self
    }
}
