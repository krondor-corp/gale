//! Typed NYC DOE graph schema vocabulary for `gale-store` (`--schema doe`).

mod validate;

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

pub use validate::DoeSchema;

/// Allowed graph node kinds in the NYC DOE vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoeNodeKind {
    Applicant,
    School,
    Vacancy,
    Certificate,
    Extension,
    LicenseArea,
    TenureArea,
    District,
    Borough,
    Language,
    SchoolType,
    GradeBand,
    Subject,
}

impl DoeNodeKind {
    pub const ALL: [Self; 13] = [
        Self::Applicant,
        Self::School,
        Self::Vacancy,
        Self::Certificate,
        Self::Extension,
        Self::LicenseArea,
        Self::TenureArea,
        Self::District,
        Self::Borough,
        Self::Language,
        Self::SchoolType,
        Self::GradeBand,
        Self::Subject,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applicant => "applicant",
            Self::School => "school",
            Self::Vacancy => "vacancy",
            Self::Certificate => "certificate",
            Self::Extension => "extension",
            Self::LicenseArea => "license_area",
            Self::TenureArea => "tenure_area",
            Self::District => "district",
            Self::Borough => "borough",
            Self::Language => "language",
            Self::SchoolType => "school_type",
            Self::GradeBand => "grade_band",
            Self::Subject => "subject",
        }
    }
}

impl fmt::Display for DoeNodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DoeNodeKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "applicant" => Ok(Self::Applicant),
            "school" => Ok(Self::School),
            "vacancy" => Ok(Self::Vacancy),
            "certificate" => Ok(Self::Certificate),
            "extension" => Ok(Self::Extension),
            "license_area" => Ok(Self::LicenseArea),
            "tenure_area" => Ok(Self::TenureArea),
            "district" => Ok(Self::District),
            "borough" => Ok(Self::Borough),
            "language" => Ok(Self::Language),
            "school_type" => Ok(Self::SchoolType),
            "grade_band" => Ok(Self::GradeBand),
            "subject" => Ok(Self::Subject),
            other => Err(other.to_string()),
        }
    }
}

/// Allowed directed edge relations in the NYC DOE vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoeRelation {
    HoldsCertificate,
    HoldsExtension,
    HoldsLicense,
    InTenureArea,
    Speaks,
    WillingIn,
    EmployedAt,
    ExperiencedIn,
    LocatedIn,
    HasSchoolType,
    ServesGradeBand,
    HasShortageArea,
    HasVacancy,
    RequiresLicense,
    RequiresExtension,
    RequiresLanguage,
    ForSubject,
    ForGradeBand,
    Prefers,
}

impl DoeRelation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HoldsCertificate => "holds_certificate",
            Self::HoldsExtension => "holds_extension",
            Self::HoldsLicense => "holds_license",
            Self::InTenureArea => "in_tenure_area",
            Self::Speaks => "speaks",
            Self::WillingIn => "willing_in",
            Self::EmployedAt => "employed_at",
            Self::ExperiencedIn => "experienced_in",
            Self::LocatedIn => "located_in",
            Self::HasSchoolType => "has_school_type",
            Self::ServesGradeBand => "serves_grade_band",
            Self::HasShortageArea => "has_shortage_area",
            Self::HasVacancy => "has_vacancy",
            Self::RequiresLicense => "requires_license",
            Self::RequiresExtension => "requires_extension",
            Self::RequiresLanguage => "requires_language",
            Self::ForSubject => "for_subject",
            Self::ForGradeBand => "for_grade_band",
            Self::Prefers => "prefers",
        }
    }

    /// True if `(src, self, dst)` is a valid typed relation in the DOE graph.
    pub fn allows_endpoints(self, src: DoeNodeKind, dst: DoeNodeKind) -> bool {
        use DoeNodeKind::*;
        match self {
            Self::HoldsCertificate => matches!((src, dst), (Applicant, Certificate)),
            Self::HoldsExtension => matches!((src, dst), (Applicant, Extension)),
            Self::HoldsLicense => matches!((src, dst), (Applicant, LicenseArea)),
            Self::InTenureArea => matches!((src, dst), (Applicant, TenureArea)),
            Self::Speaks => matches!((src, dst), (Applicant, Language)),
            Self::WillingIn => matches!((src, dst), (Applicant, Borough | District)),
            Self::EmployedAt => matches!((src, dst), (Applicant, School)),
            Self::ExperiencedIn => matches!((src, dst), (Applicant, GradeBand | Subject)),
            Self::LocatedIn => matches!((src, dst), (School, District | Borough)),
            Self::HasSchoolType => matches!((src, dst), (School, SchoolType)),
            Self::ServesGradeBand => matches!((src, dst), (School, GradeBand)),
            Self::HasShortageArea => matches!((src, dst), (School, LicenseArea)),
            Self::HasVacancy => matches!((src, dst), (School, Vacancy)),
            Self::RequiresLicense => matches!((src, dst), (Vacancy, LicenseArea)),
            Self::RequiresExtension => matches!((src, dst), (Vacancy, Extension)),
            Self::RequiresLanguage => matches!((src, dst), (Vacancy, Language)),
            Self::ForSubject => matches!((src, dst), (Vacancy, Subject)),
            Self::ForGradeBand => matches!((src, dst), (Vacancy, GradeBand)),
            Self::Prefers => matches!(
                (src, dst),
                (
                    Applicant,
                    School | Vacancy | Borough | District | GradeBand | SchoolType
                ) | (
                    School | Vacancy,
                    Extension | LicenseArea | Language | GradeBand | Subject | Certificate
                )
            ),
        }
    }
}

impl fmt::Display for DoeRelation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DoeRelation {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "holds_certificate" => Ok(Self::HoldsCertificate),
            "holds_extension" => Ok(Self::HoldsExtension),
            "holds_license" => Ok(Self::HoldsLicense),
            "in_tenure_area" => Ok(Self::InTenureArea),
            "speaks" => Ok(Self::Speaks),
            "willing_in" => Ok(Self::WillingIn),
            "employed_at" => Ok(Self::EmployedAt),
            "experienced_in" => Ok(Self::ExperiencedIn),
            "located_in" => Ok(Self::LocatedIn),
            "has_school_type" => Ok(Self::HasSchoolType),
            "serves_grade_band" => Ok(Self::ServesGradeBand),
            "has_shortage_area" => Ok(Self::HasShortageArea),
            "has_vacancy" => Ok(Self::HasVacancy),
            "requires_license" => Ok(Self::RequiresLicense),
            "requires_extension" => Ok(Self::RequiresExtension),
            "requires_language" => Ok(Self::RequiresLanguage),
            "for_subject" => Ok(Self::ForSubject),
            "for_grade_band" => Ok(Self::ForGradeBand),
            "prefers" => Ok(Self::Prefers),
            other => Err(other.to_string()),
        }
    }
}

/// Allowed scalar attribute keys in the NYC DOE vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoeAttrKey {
    Status,
    Clearance,
    YearsExperience,
    SeniorityYears,
    Tenured,
    PrincipalRelease,
    ResignedOn,
    Seeking,
    OpenMarket,
    Statement,
    MaxCommuteMinutes,
    Dbn,
    District,
    Borough,
    GradeBand,
    SchoolType,
    HardToStaff,
    ShortageAreas,
    LicenseArea,
    Setting,
    Subject,
    GradeSpan,
    BilingualLanguage,
    Seats,
    PostingStart,
    PostingEnd,
    OpenMarketStart,
    OpenMarketEnd,
    Description,
    Code,
    Area,
    Kind,
    ShortageArea,
    Number,
    IsoCode,
    ApplicantStatement,
    HomeDistrict,
    HomeBorough,
    SchoolNeed,
    Enrolment,
    NeedIndex,
    Lat,
    Lon,
    VacancyDescription,
}

impl DoeAttrKey {
    /// True if `self` is permitted on nodes of `kind`.
    pub fn allows_node_kind(self, kind: DoeNodeKind) -> bool {
        use DoeNodeKind as K;
        match self {
            Self::Status
            | Self::Clearance
            | Self::YearsExperience
            | Self::SeniorityYears
            | Self::Tenured
            | Self::PrincipalRelease
            | Self::ResignedOn
            | Self::Seeking
            | Self::OpenMarket
            | Self::Statement
            | Self::MaxCommuteMinutes
            | Self::ApplicantStatement
            | Self::HomeDistrict
            | Self::HomeBorough => kind == K::Applicant,
            Self::Dbn
            | Self::District
            | Self::GradeBand
            | Self::SchoolType
            | Self::HardToStaff
            | Self::ShortageAreas
            | Self::SchoolNeed
            | Self::Enrolment
            | Self::NeedIndex => kind == K::School,
            Self::Lat | Self::Lon => matches!(kind, K::Applicant | K::School),
            Self::Borough => matches!(kind, K::School | K::District),
            Self::LicenseArea
            | Self::Setting
            | Self::Subject
            | Self::BilingualLanguage
            | Self::Seats
            | Self::PostingStart
            | Self::PostingEnd
            | Self::OpenMarketStart
            | Self::OpenMarketEnd
            | Self::Description
            | Self::VacancyDescription => kind == K::Vacancy,
            Self::GradeSpan => matches!(kind, K::Vacancy | K::Certificate | K::Extension),
            Self::Code => matches!(kind, K::Certificate | K::Extension | K::Borough),
            Self::Area => kind == K::Certificate,
            Self::Kind => kind == K::Extension,
            Self::ShortageArea => kind == K::LicenseArea,
            Self::Number => kind == K::District,
            Self::IsoCode => kind == K::Language,
        }
    }
}

impl FromStr for DoeAttrKey {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "status" => Ok(Self::Status),
            "clearance" => Ok(Self::Clearance),
            "years_experience" => Ok(Self::YearsExperience),
            "seniority_years" => Ok(Self::SeniorityYears),
            "tenured" => Ok(Self::Tenured),
            "principal_release" => Ok(Self::PrincipalRelease),
            "resigned_on" => Ok(Self::ResignedOn),
            "seeking" => Ok(Self::Seeking),
            "open_market" => Ok(Self::OpenMarket),
            "statement" => Ok(Self::Statement),
            "max_commute_minutes" => Ok(Self::MaxCommuteMinutes),
            "dbn" => Ok(Self::Dbn),
            "district" => Ok(Self::District),
            "borough" => Ok(Self::Borough),
            "grade_band" => Ok(Self::GradeBand),
            "school_type" => Ok(Self::SchoolType),
            "hard_to_staff" => Ok(Self::HardToStaff),
            "shortage_areas" => Ok(Self::ShortageAreas),
            "license_area" => Ok(Self::LicenseArea),
            "setting" => Ok(Self::Setting),
            "subject" => Ok(Self::Subject),
            "grade_span" => Ok(Self::GradeSpan),
            "bilingual_language" => Ok(Self::BilingualLanguage),
            "seats" => Ok(Self::Seats),
            "posting_start" => Ok(Self::PostingStart),
            "posting_end" => Ok(Self::PostingEnd),
            "open_market_start" => Ok(Self::OpenMarketStart),
            "open_market_end" => Ok(Self::OpenMarketEnd),
            "description" => Ok(Self::Description),
            "code" => Ok(Self::Code),
            "area" => Ok(Self::Area),
            "kind" => Ok(Self::Kind),
            "shortage_area" => Ok(Self::ShortageArea),
            "number" => Ok(Self::Number),
            "iso_code" => Ok(Self::IsoCode),
            "applicant_statement" => Ok(Self::ApplicantStatement),
            "home_district" => Ok(Self::HomeDistrict),
            "home_borough" => Ok(Self::HomeBorough),
            "school_need" => Ok(Self::SchoolNeed),
            "enrolment" => Ok(Self::Enrolment),
            "need_index" => Ok(Self::NeedIndex),
            "lat" => Ok(Self::Lat),
            "lon" => Ok(Self::Lon),
            "vacancy_description" => Ok(Self::VacancyDescription),
            other => Err(other.to_string()),
        }
    }
}
