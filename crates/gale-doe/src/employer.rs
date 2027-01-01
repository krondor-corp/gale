//! Employer domain model: NYC DOE schools (employers that rank) and their
//! open teaching vacancies (the entities the matching engine matches).

use std::fmt;
use std::str::FromStr;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::applicant::Language;
use crate::credentials::{LicenseArea, Subject};
use crate::data::{Borough, School, SchoolBand};
use crate::grade::GradeSpan;
use crate::ids::{DistrictNumber, IdError, SchoolDbn, VacancyId};
use crate::preferences::{SchoolPreference, WeightedTrait};

/// Errors returned while constructing a date window.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DateWindowError {
    #[error("invalid date window: start {start} is after end {end}")]
    Inverted { start: NaiveDate, end: NaiveDate },
}

/// Inclusive calendar-date window `[start, end]`, used for vacancy posting
/// windows and the annual NYC DOE Open Market Transfer window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DateWindow {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

impl DateWindow {
    pub fn new(start: NaiveDate, end: NaiveDate) -> Result<Self, DateWindowError> {
        if start > end {
            return Err(DateWindowError::Inverted { start, end });
        }
        Ok(Self { start, end })
    }

    /// Standard NYC DOE Open Market Transfer window for `year`: April 15
    /// through August 7 (inclusive), per UFT Contract Article 18.
    pub fn standard_open_market(year: i32) -> Self {
        let start = NaiveDate::from_ymd_opt(year, 4, 15).expect("April 15 is a valid date");
        let end = NaiveDate::from_ymd_opt(year, 8, 7).expect("August 7 is a valid date");
        Self { start, end }
    }

    /* Getters */

    pub fn contains(self, date: NaiveDate) -> bool {
        date >= self.start && date <= self.end
    }
}

impl fmt::Display for DateWindow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..={}", self.start, self.end)
    }
}

/// Broad organizational category of an NYC DOE school.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchoolType {
    Traditional,
    District75,
    TransferHigh,
    DualLanguage,
    Specialized,
    Cte,
    Alternative,
}

impl SchoolType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Traditional => "traditional",
            Self::District75 => "district_75",
            Self::TransferHigh => "transfer_high",
            Self::DualLanguage => "dual_language",
            Self::Specialized => "specialized",
            Self::Cte => "cte",
            Self::Alternative => "alternative",
        }
    }
}

impl fmt::Display for SchoolType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SchoolType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "traditional" => Ok(Self::Traditional),
            "district_75" => Ok(Self::District75),
            "transfer_high" => Ok(Self::TransferHigh),
            "dual_language" => Ok(Self::DualLanguage),
            "specialized" => Ok(Self::Specialized),
            "cte" => Ok(Self::Cte),
            "alternative" => Ok(Self::Alternative),
            other => Err(other.to_string()),
        }
    }
}

/// Classroom instructional setting for a vacancy.
///
/// In grades 7–12 special education, NYSED distinguishes Integrated Co-Teaching
/// (ICT), where the special education co-teacher needs only an SWD 7–12 or SWD
/// All Grades certificate, from Self-Contained (Special Class) core-subject
/// teaching, which also requires a subject-area extension or content certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstructionalSetting {
    GeneralEd,
    Ict,
    SelfContained,
}

impl InstructionalSetting {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GeneralEd => "general_ed",
            Self::Ict => "ict",
            Self::SelfContained => "self_contained",
        }
    }
}

impl fmt::Display for InstructionalSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for InstructionalSetting {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "general_ed" => Ok(Self::GeneralEd),
            "ict" => Ok(Self::Ict),
            "self_contained" => Ok(Self::SelfContained),
            other => Err(other.to_string()),
        }
    }
}

/// An NYC DOE school profile (the employer party that ranks applicants for its
/// vacancies).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchoolProfile {
    pub dbn: SchoolDbn,
    pub name: String,
    pub district: DistrictNumber,
    pub borough: Borough,
    pub band: SchoolBand,
    pub school_type: SchoolType,
    /// Hard-to-staff designation (e.g. Bronx Plan / Title I hard-to-staff schools).
    pub hard_to_staff: bool,
    /// Shortage license areas actively flagged at this school.
    pub shortage_areas: Vec<LicenseArea>,
}

impl SchoolProfile {
    /// Construct a `SchoolProfile` from a vendored [`crate::data::School`] row.
    pub fn from_catalog(school: &School) -> Result<Self, IdError> {
        let dbn = SchoolDbn::new(&school.dbn)?;
        let district = DistrictNumber::new(school.district)?;
        let school_type = if district.is_district_75() {
            SchoolType::District75
        } else if district.as_u8() == 79 {
            SchoolType::Alternative
        } else {
            SchoolType::Traditional
        };
        Ok(Self {
            dbn,
            name: school.name.clone(),
            district,
            borough: school.borough,
            band: school.band,
            school_type,
            hard_to_staff: false,
            shortage_areas: Vec::new(),
        })
    }

    /* Getters */

    pub fn is_hard_to_staff(&self) -> bool {
        self.hard_to_staff
    }

    pub fn has_shortage_area(&self, area: LicenseArea) -> bool {
        self.shortage_areas.contains(&area)
    }

    /* Setters */

    pub fn with_school_type(mut self, school_type: SchoolType) -> Self {
        self.school_type = school_type;
        self
    }

    pub fn with_hard_to_staff(mut self, hard_to_staff: bool) -> Self {
        self.hard_to_staff = hard_to_staff;
        self
    }

    pub fn with_shortage_areas(mut self, areas: Vec<LicenseArea>) -> Self {
        self.shortage_areas = areas;
        self
    }
}

/// An open teaching vacancy at an NYC DOE school — the unit matched by the
/// deferred-acceptance engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vacancy {
    pub id: VacancyId,
    pub school_dbn: SchoolDbn,
    pub license_area: LicenseArea,
    pub setting: InstructionalSetting,
    pub subject: Subject,
    pub grade_band: GradeSpan,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bilingual_language: Option<Language>,
    pub seats: u16,
    pub posting_window: DateWindow,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_market_window: Option<DateWindow>,
    pub preferred_traits: Vec<WeightedTrait<SchoolPreference>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Vacancy {
    pub fn new(
        id: VacancyId,
        school_dbn: SchoolDbn,
        license_area: LicenseArea,
        subject: Subject,
        grade_band: GradeSpan,
        seats: u16,
        posting_window: DateWindow,
    ) -> Self {
        Self {
            id,
            school_dbn,
            license_area,
            setting: InstructionalSetting::GeneralEd,
            subject,
            grade_band,
            bilingual_language: None,
            seats,
            posting_window,
            open_market_window: None,
            preferred_traits: Vec::new(),
            description: None,
        }
    }

    /* Getters */

    pub fn is_open_on(&self, date: NaiveDate) -> bool {
        self.seats > 0 && self.posting_window.contains(date)
    }

    pub fn is_bilingual(&self) -> bool {
        self.bilingual_language.is_some()
    }

    /// Open Market Transfer window applicable to this vacancy in `year`: uses
    /// `open_market_window` when configured, otherwise the standard April 15 –
    /// August 7 window.
    pub fn effective_open_market_window(&self, year: i32) -> DateWindow {
        self.open_market_window
            .unwrap_or_else(|| DateWindow::standard_open_market(year))
    }

    /* Setters */

    pub fn with_setting(mut self, setting: InstructionalSetting) -> Self {
        self.setting = setting;
        self
    }

    pub fn with_bilingual(mut self, language: Language) -> Self {
        self.bilingual_language = Some(language);
        self
    }

    pub fn with_open_market_window(mut self, window: DateWindow) -> Self {
        self.open_market_window = Some(window);
        self
    }

    pub fn with_preferred_trait(mut self, pref: WeightedTrait<SchoolPreference>) -> Self {
        self.preferred_traits.push(pref);
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}
