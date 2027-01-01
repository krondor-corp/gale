//! NYC DOE teacher license areas and classroom subjects.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// NYC DOE teacher license area (used for vacancies, appointments, and seniority).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseArea {
    EarlyChildhoodB2,
    Childhood1To6,
    Ela5To9,
    Ela7To12,
    Math5To9,
    Math7To12,
    SocialStudies5To9,
    SocialStudies7To12,
    Biology7To12,
    Chemistry7To12,
    EarthScience7To12,
    Physics7To12,
    GeneralScience5To9,
    SwdB2,
    Swd1To6,
    Swd5To9,
    Swd7To12,
    SwdAll,
    Esol,
    LiteracyB6,
    Literacy5To12,
    VisualArts,
    Music,
    Dance,
    Theater,
    PhysicalEducation,
    HealthEducation,
    Spanish7To12,
    French7To12,
    Mandarin7To12,
    ComputerScience,
    LibraryMedia,
    EducationalTechnology,
    SpeechLanguage,
    DeafHardOfHearing,
    BlindVisuallyImpaired,
    CteAgriculture,
    CteBusiness,
    CteFcs,
    CteTechnology,
}

impl LicenseArea {
    /// Canonical snake_case identifier matching `data/doe/license_rules.csv`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EarlyChildhoodB2 => "early_childhood_b_2",
            Self::Childhood1To6 => "childhood_1_6",
            Self::Ela5To9 => "ela_5_9",
            Self::Ela7To12 => "ela_7_12",
            Self::Math5To9 => "math_5_9",
            Self::Math7To12 => "math_7_12",
            Self::SocialStudies5To9 => "social_studies_5_9",
            Self::SocialStudies7To12 => "social_studies_7_12",
            Self::Biology7To12 => "biology_7_12",
            Self::Chemistry7To12 => "chemistry_7_12",
            Self::EarthScience7To12 => "earth_science_7_12",
            Self::Physics7To12 => "physics_7_12",
            Self::GeneralScience5To9 => "general_science_5_9",
            Self::SwdB2 => "swd_b_2",
            Self::Swd1To6 => "swd_1_6",
            Self::Swd5To9 => "swd_5_9",
            Self::Swd7To12 => "swd_7_12",
            Self::SwdAll => "swd_all",
            Self::Esol => "esol",
            Self::LiteracyB6 => "literacy_b_6",
            Self::Literacy5To12 => "literacy_5_12",
            Self::VisualArts => "visual_arts",
            Self::Music => "music",
            Self::Dance => "dance",
            Self::Theater => "theater",
            Self::PhysicalEducation => "physical_education",
            Self::HealthEducation => "health_education",
            Self::Spanish7To12 => "spanish_7_12",
            Self::French7To12 => "french_7_12",
            Self::Mandarin7To12 => "mandarin_7_12",
            Self::ComputerScience => "computer_science",
            Self::LibraryMedia => "library_media",
            Self::EducationalTechnology => "educational_technology",
            Self::SpeechLanguage => "speech_language",
            Self::DeafHardOfHearing => "deaf_hard_of_hearing",
            Self::BlindVisuallyImpaired => "blind_visually_impaired",
            Self::CteAgriculture => "cte_agriculture",
            Self::CteBusiness => "cte_business",
            Self::CteFcs => "cte_fcs",
            Self::CteTechnology => "cte_technology",
        }
    }

    /// True if this license area is historically a chronic NYC DOE / NYSED shortage area.
    pub const fn is_shortage_area(self) -> bool {
        matches!(
            self,
            Self::SwdB2
                | Self::Swd1To6
                | Self::Swd5To9
                | Self::Swd7To12
                | Self::SwdAll
                | Self::Esol
                | Self::Math5To9
                | Self::Math7To12
                | Self::Biology7To12
                | Self::Chemistry7To12
                | Self::EarthScience7To12
                | Self::Physics7To12
                | Self::GeneralScience5To9
                | Self::SpeechLanguage
                | Self::DeafHardOfHearing
                | Self::BlindVisuallyImpaired
                | Self::CteAgriculture
                | Self::CteBusiness
                | Self::CteFcs
                | Self::CteTechnology
        )
    }
}

impl fmt::Display for LicenseArea {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LicenseArea {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "early_childhood_b_2" => Ok(Self::EarlyChildhoodB2),
            "childhood_1_6" => Ok(Self::Childhood1To6),
            "ela_5_9" => Ok(Self::Ela5To9),
            "ela_7_12" => Ok(Self::Ela7To12),
            "math_5_9" => Ok(Self::Math5To9),
            "math_7_12" => Ok(Self::Math7To12),
            "social_studies_5_9" => Ok(Self::SocialStudies5To9),
            "social_studies_7_12" => Ok(Self::SocialStudies7To12),
            "biology_7_12" => Ok(Self::Biology7To12),
            "chemistry_7_12" => Ok(Self::Chemistry7To12),
            "earth_science_7_12" => Ok(Self::EarthScience7To12),
            "physics_7_12" => Ok(Self::Physics7To12),
            "general_science_5_9" => Ok(Self::GeneralScience5To9),
            "swd_b_2" => Ok(Self::SwdB2),
            "swd_1_6" => Ok(Self::Swd1To6),
            "swd_5_9" => Ok(Self::Swd5To9),
            "swd_7_12" => Ok(Self::Swd7To12),
            "swd_all" => Ok(Self::SwdAll),
            "esol" => Ok(Self::Esol),
            "literacy_b_6" => Ok(Self::LiteracyB6),
            "literacy_5_12" => Ok(Self::Literacy5To12),
            "visual_arts" => Ok(Self::VisualArts),
            "music" => Ok(Self::Music),
            "dance" => Ok(Self::Dance),
            "theater" => Ok(Self::Theater),
            "physical_education" => Ok(Self::PhysicalEducation),
            "health_education" => Ok(Self::HealthEducation),
            "spanish_7_12" => Ok(Self::Spanish7To12),
            "french_7_12" => Ok(Self::French7To12),
            "mandarin_7_12" => Ok(Self::Mandarin7To12),
            "computer_science" => Ok(Self::ComputerScience),
            "library_media" => Ok(Self::LibraryMedia),
            "educational_technology" => Ok(Self::EducationalTechnology),
            "speech_language" => Ok(Self::SpeechLanguage),
            "deaf_hard_of_hearing" => Ok(Self::DeafHardOfHearing),
            "blind_visually_impaired" => Ok(Self::BlindVisuallyImpaired),
            "cte_agriculture" => Ok(Self::CteAgriculture),
            "cte_business" => Ok(Self::CteBusiness),
            "cte_fcs" => Ok(Self::CteFcs),
            "cte_technology" => Ok(Self::CteTechnology),
            other => Err(other.to_string()),
        }
    }
}

/// Instructional subject of a vacancy (used alongside `LicenseArea` and
/// `InstructionalSetting` to identify content-extension requirements in
/// secondary special-class settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    CommonBranch,
    EarlyChildhood,
    Ela,
    Math,
    SocialStudies,
    Biology,
    Chemistry,
    EarthScience,
    Physics,
    GeneralScience,
    SpecialEducation,
    Esol,
    Literacy,
    Arts,
    PhysicalEducation,
    Health,
    WorldLanguage,
    ComputerScience,
    LibraryMedia,
    SpeechLanguage,
    Cte,
}

impl Subject {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommonBranch => "common_branch",
            Self::EarlyChildhood => "early_childhood",
            Self::Ela => "ela",
            Self::Math => "math",
            Self::SocialStudies => "social_studies",
            Self::Biology => "biology",
            Self::Chemistry => "chemistry",
            Self::EarthScience => "earth_science",
            Self::Physics => "physics",
            Self::GeneralScience => "general_science",
            Self::SpecialEducation => "special_education",
            Self::Esol => "esol",
            Self::Literacy => "literacy",
            Self::Arts => "arts",
            Self::PhysicalEducation => "physical_education",
            Self::Health => "health",
            Self::WorldLanguage => "world_language",
            Self::ComputerScience => "computer_science",
            Self::LibraryMedia => "library_media",
            Self::SpeechLanguage => "speech_language",
            Self::Cte => "cte",
        }
    }
}

impl fmt::Display for Subject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Subject {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "common_branch" => Ok(Self::CommonBranch),
            "early_childhood" => Ok(Self::EarlyChildhood),
            "ela" => Ok(Self::Ela),
            "math" => Ok(Self::Math),
            "social_studies" => Ok(Self::SocialStudies),
            "biology" => Ok(Self::Biology),
            "chemistry" => Ok(Self::Chemistry),
            "earth_science" => Ok(Self::EarthScience),
            "physics" => Ok(Self::Physics),
            "general_science" => Ok(Self::GeneralScience),
            "special_education" => Ok(Self::SpecialEducation),
            "esol" => Ok(Self::Esol),
            "literacy" => Ok(Self::Literacy),
            "arts" => Ok(Self::Arts),
            "physical_education" => Ok(Self::PhysicalEducation),
            "health" => Ok(Self::Health),
            "world_language" => Ok(Self::WorldLanguage),
            "computer_science" => Ok(Self::ComputerScience),
            "library_media" => Ok(Self::LibraryMedia),
            "speech_language" => Ok(Self::SpeechLanguage),
            "cte" => Ok(Self::Cte),
            other => Err(other.to_string()),
        }
    }
}
