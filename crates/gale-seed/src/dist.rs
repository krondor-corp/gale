//! Distributions the generator draws from, loaded from `data/seed/dist.toml`.
//!
//! The numbers live in the TOML file, not here: this module only gives them
//! types and checks that they agree with the vendored NYSED titles and the
//! DOE license rules.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use gale_doe::data::{license_rules, titles};
use gale_doe::{LicenseArea, Subject};
use serde::{Deserialize, Serialize};

use crate::error::SeedError;
use crate::DIST_TOML;

/// Area of an NYSED certificate, as the distributions group them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CertArea {
    Childhood,
    Ela,
    Math,
    Swd,
    Science,
    Tesol,
    SocialStudies,
    Other,
}

impl CertArea {
    /* Getters */

    /// Science and math: the STEM shortage areas.
    pub fn is_stem(self) -> bool {
        matches!(self, Self::Math | Self::Science)
    }

    /// Plain-English name for template text.
    pub fn phrase(self) -> &'static str {
        match self {
            Self::Childhood => "elementary common branch",
            Self::Ela => "English language arts",
            Self::Math => "mathematics",
            Self::Swd => "special education",
            Self::Science => "science",
            Self::Tesol => "English as a new language",
            Self::SocialStudies => "social studies",
            Self::Other => "enrichment",
        }
    }
}

/// NYSED certificate type drawn for an applicant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CertType {
    Initial,
    Professional,
    Transitional,
    Internship,
}

impl CertType {
    /* Getters */

    /// Years the certificate is valid for, or `None` if indefinite.
    pub fn validity_years(self) -> Option<u32> {
        match self {
            Self::Initial => Some(5),
            Self::Professional => None,
            Self::Transitional => Some(3),
            Self::Internship => Some(2),
        }
    }
}

/// Hiring pathway drawn for an applicant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    NewHire,
    CurrentDoe,
    ExcessedAtr,
    OmtSeeking,
}

/// Fingerprint clearance drawn for an applicant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clearance {
    Cleared,
    Pending,
    NotStarted,
}

/// A school level a certificate teaches and a vacancy hires for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Elementary,
    Middle,
    High,
}

/// A language other than English an applicant speaks, or a bilingual seat needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    Es,
    Zh,
}

/// Weights keyed by category, in the category's sort order.
pub type Weights<K> = BTreeMap<K, f64>;

/// The whole of `data/seed/dist.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dist {
    pub version: u32,
    pub applicant: ApplicantDist,
    pub certificate: Vec<CertOption>,
    pub schools: SchoolDist,
    pub levels: BTreeMap<Level, String>,
    pub vacancies: VacancyDist,
    pub vacancy: Vec<VacancyOption>,
    pub ict_partner: BTreeMap<Level, String>,
    pub truth: TruthDist,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicantDist {
    pub cert_area: Weights<CertArea>,
    pub cert_type: Weights<CertType>,
    pub certs: CertsDist,
    pub status: Weights<Status>,
    pub clearance: Weights<Clearance>,
    pub seniority: SeniorityDist,
    pub language: Weights<Lang>,
    pub bilingual: BilingualDist,
    pub home: HomeDist,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CertsDist {
    pub initial_expired_pct: f64,
    pub second_cert_pct: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeniorityDist {
    pub median_years: f64,
    pub max_years: u32,
    pub tenure_years: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BilingualDist {
    pub extension_pct: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeDist {
    pub districts: [u8; 2],
    pub jitter_deg: f64,
}

/// A certificate an area can draw, and the license it leads to.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CertOption {
    pub area: CertArea,
    pub code: String,
    pub license: String,
    pub levels: Vec<Level>,
    pub weight: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchoolDist {
    pub exclude_districts: Vec<u8>,
    pub applicants_per_school: usize,
    pub min: usize,
    pub hard_to_staff_need_index: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VacancyDist {
    pub seats_per_applicant: f64,
    pub ict_pct: f64,
    pub bilingual_pct: f64,
    pub bilingual_areas: Vec<CertArea>,
    pub posting_opens_days_before: u32,
    pub posting_closes_days_after: u32,
    pub area: Weights<CertArea>,
    /// Weight of 1 seat, 2 seats, … per vacancy.
    pub seats: Vec<f64>,
    pub bilingual_language: Weights<Lang>,
}

/// A vacancy an area can post: its license area, subject and level.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VacancyOption {
    pub area: CertArea,
    pub license: String,
    pub subject: String,
    pub level: Level,
    pub weight: f64,
}

/// Planted utility coefficients, copied into `truth.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TruthDist {
    pub outside_option: f64,
    pub noise: String,
    pub scale: f64,
    pub teacher: BTreeMap<String, f64>,
    pub school: BTreeMap<String, f64>,
}

impl Dist {
    /// The distributions vendored in `data/seed/dist.toml`, parsed and checked once.
    pub fn vendored() -> &'static Dist {
        static CACHE: OnceLock<Dist> = OnceLock::new();
        CACHE.get_or_init(|| Dist::parse(DIST_TOML).expect("data/seed/dist.toml must be valid"))
    }

    /// Parse and check a distributions file.
    pub fn parse(input: &str) -> Result<Self, SeedError> {
        let dist: Dist = toml::from_str(input)?;
        dist.check()?;
        Ok(dist)
    }

    /* Getters */

    /// The certificate options of `area`, with their weights.
    pub fn certs_in(&self, area: CertArea) -> Vec<(&CertOption, f64)> {
        self.certificate
            .iter()
            .filter(|c| c.area == area)
            .map(|c| (c, c.weight))
            .collect()
    }

    /// The vacancy options of `area` at one of `levels`, with their weights.
    pub fn vacancies_in(&self, area: CertArea, levels: &[Level]) -> Vec<(&VacancyOption, f64)> {
        self.vacancy
            .iter()
            .filter(|v| v.area == area && levels.contains(&v.level))
            .map(|v| (v, v.weight))
            .collect()
    }

    fn check(&self) -> Result<(), SeedError> {
        let bad = |msg: String| Err(SeedError::Dist(msg));
        if self.version != 1 {
            return bad(format!("unsupported version {}", self.version));
        }
        for area in self.applicant.cert_area.keys() {
            if self.certs_in(*area).is_empty() {
                return bad(format!("applicant area {area:?} has no [[certificate]]"));
            }
        }
        for cert in &self.certificate {
            if !titles().iter().any(|t| t.code == cert.code) {
                return bad(format!("certificate {} is not an NYSED title", cert.code));
            }
            let license = parse_license(&cert.license)?;
            let leads = license_rules().iter().any(|r| {
                r.license_area == license
                    && r.cert_code.as_str() == cert.code
                    && r.required_companion_code.is_none()
            });
            if !leads {
                return bad(format!(
                    "certificate {} alone does not qualify for license {}",
                    cert.code, cert.license
                ));
            }
        }
        for vac in &self.vacancy {
            parse_license(&vac.license)?;
            parse_subject(&vac.subject)?;
        }
        for level in [Level::Elementary, Level::Middle, Level::High] {
            let Some(span) = self.levels.get(&level) else {
                return bad(format!("[levels] is missing {level:?}"));
            };
            span.parse::<gale_doe::GradeSpan>()
                .map_err(|e| SeedError::Dist(format!("[levels] {level:?}: {e}")))?;
            let Some(partner) = self.ict_partner.get(&level) else {
                return bad(format!("[ict_partner] is missing {level:?}"));
            };
            parse_license(partner)?;
        }
        if self.vacancies.seats.is_empty() {
            return bad("[vacancies] seats needs at least one weight".to_string());
        }
        Ok(())
    }
}

/// Parse a license area named in the distributions.
pub fn parse_license(raw: &str) -> Result<LicenseArea, SeedError> {
    raw.parse()
        .map_err(|bad| SeedError::Dist(format!("unknown license area `{bad}`")))
}

/// Parse a subject named in the distributions.
pub fn parse_subject(raw: &str) -> Result<Subject, SeedError> {
    raw.parse()
        .map_err(|bad| SeedError::Dist(format!("unknown subject `{bad}`")))
}

/// Turn a weight map into the slice form [`crate::rng::Stream::weighted`] takes.
pub fn table<K: Copy>(weights: &Weights<K>) -> Vec<(K, f64)> {
    weights.iter().map(|(k, w)| (*k, *w)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendored_distributions_parse_and_agree_with_nysed_and_the_license_rules() {
        let dist = Dist::vendored();
        assert_eq!(dist.applicant.cert_area[&CertArea::Childhood], 30.0);
        assert_eq!(dist.applicant.status[&Status::OmtSeeking], 9.0);
        assert!(dist.truth.teacher.contains_key("distance_km"));
    }

    #[test]
    fn a_certificate_that_does_not_lead_to_its_license_is_rejected() {
        // Childhood 1-6 (3014) does not make Alice a high-school math teacher.
        let broken = DIST_TOML.replacen(
            "code = \"3014\"\nlicense = \"childhood_1_6\"",
            "code = \"3014\"\nlicense = \"math_7_12\"",
            1,
        );
        assert!(matches!(Dist::parse(&broken), Err(SeedError::Dist(_))));
    }

    #[test]
    fn a_misspelled_key_is_rejected() {
        let broken = DIST_TOML.replacen("second_cert_pct", "second_certs_pct", 1);
        assert!(matches!(Dist::parse(&broken), Err(SeedError::DistParse(_))));
    }
}
