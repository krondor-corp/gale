//! Typed identifiers for NYC DOE hiring entities.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::data::Borough;

/// Errors returned while constructing or parsing typed DOE identifiers.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum IdError {
    #[error("identifier for {field} must be non-empty")]
    Empty { field: &'static str },

    #[error("invalid NYC DOE DBN `{0}`: expected 6 characters (DD + borough M/X/K/Q/R + NNN)")]
    InvalidDbn(String),

    #[error("invalid NYSED certificate code `{0}`: expected 4 ASCII digits")]
    InvalidCertificateCode(String),

    #[error("invalid NYC DOE district number `{0}`: expected 1..=32, 75, 79, or 84")]
    InvalidDistrict(u8),
}

fn require_non_empty(raw: impl Into<String>, field: &'static str) -> Result<String, IdError> {
    let s = raw.into();
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(IdError::Empty { field });
    }
    Ok(trimmed.to_string())
}

/// Stable identifier for a teacher applicant or current DOE teacher.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ApplicantId(String);

impl ApplicantId {
    pub fn new(raw: impl Into<String>) -> Result<Self, IdError> {
        Ok(Self(require_non_empty(raw, "applicant_id")?))
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ApplicantId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Stable identifier for an open vacancy at a school.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VacancyId(String);

impl VacancyId {
    pub fn new(raw: impl Into<String>) -> Result<Self, IdError> {
        Ok(Self(require_non_empty(raw, "vacancy_id")?))
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for VacancyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Six-character NYC DOE District-Borough-Number identifier (e.g. `01M015`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SchoolDbn(String);

impl SchoolDbn {
    /// Validate and construct a canonical uppercase NYC DOE DBN.
    pub fn new(raw: impl AsRef<str>) -> Result<Self, IdError> {
        let s = raw.as_ref().trim().to_ascii_uppercase();
        let bytes = s.as_bytes();
        if bytes.len() != 6
            || !bytes[0].is_ascii_digit()
            || !bytes[1].is_ascii_digit()
            || !bytes[3].is_ascii_digit()
            || !bytes[4].is_ascii_digit()
            || !bytes[5].is_ascii_digit()
        {
            return Err(IdError::InvalidDbn(raw.as_ref().to_string()));
        }
        let district: u8 = s[0..2]
            .parse()
            .map_err(|_| IdError::InvalidDbn(raw.as_ref().to_string()))?;
        DistrictNumber::new(district).map_err(|_| IdError::InvalidDbn(raw.as_ref().to_string()))?;
        s[2..3]
            .parse::<Borough>()
            .map_err(|_| IdError::InvalidDbn(raw.as_ref().to_string()))?;
        Ok(Self(s))
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn district(&self) -> DistrictNumber {
        let n: u8 = self.0[0..2]
            .parse()
            .expect("validated DBN starts with two digits");
        DistrictNumber(n)
    }

    pub fn borough(&self) -> Borough {
        self.0[2..3]
            .parse()
            .expect("validated DBN has a valid borough letter")
    }
}

impl FromStr for SchoolDbn {
    type Err = IdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for SchoolDbn {
    type Error = IdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<SchoolDbn> for String {
    fn from(dbn: SchoolDbn) -> Self {
        dbn.0
    }
}

impl fmt::Display for SchoolDbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Official 4-digit NYSED certificate title or extension code (e.g. `5130`, `0086`, `7093`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CertificateCode(String);

impl CertificateCode {
    pub fn new(raw: impl AsRef<str>) -> Result<Self, IdError> {
        let s = raw.as_ref().trim();
        if s.len() != 4 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(IdError::InvalidCertificateCode(raw.as_ref().to_string()));
        }
        Ok(Self(s.to_string()))
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for CertificateCode {
    type Err = IdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for CertificateCode {
    type Error = IdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<CertificateCode> for String {
    fn from(code: CertificateCode) -> Self {
        code.0
    }
}

impl fmt::Display for CertificateCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// NYC DOE administrative district number: community districts `1..=32`,
/// District 75 (citywide special education), District 79 (alternative), or
/// District 84 (charter sector in NYC Open Data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct DistrictNumber(u8);

impl DistrictNumber {
    pub fn new(raw: u8) -> Result<Self, IdError> {
        if matches!(raw, 1..=32 | 75 | 79 | 84) {
            Ok(Self(raw))
        } else {
            Err(IdError::InvalidDistrict(raw))
        }
    }

    /* Getters */

    pub const fn as_u8(self) -> u8 {
        self.0
    }

    /// True for District 75 (citywide special education).
    pub const fn is_district_75(self) -> bool {
        self.0 == 75
    }
}

impl TryFrom<u8> for DistrictNumber {
    type Error = IdError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<DistrictNumber> for u8 {
    fn from(d: DistrictNumber) -> Self {
        d.0
    }
}

impl fmt::Display for DistrictNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dbn_parses_district_and_borough_and_rejects_malformed_codes() {
        let ps15 = SchoolDbn::new("01m015").unwrap();
        assert_eq!(ps15.as_str(), "01M015");
        assert_eq!(ps15.district().as_u8(), 1);
        assert_eq!(ps15.borough(), Borough::Manhattan);

        let d75 = SchoolDbn::new("75Q256").unwrap();
        assert!(d75.district().is_district_75());
        assert_eq!(d75.borough(), Borough::Queens);

        assert!(matches!(
            SchoolDbn::new("99M015"),
            Err(IdError::InvalidDbn(_))
        ));
        assert!(matches!(
            SchoolDbn::new("01Z015"),
            Err(IdError::InvalidDbn(_))
        ));
        assert!(matches!(
            SchoolDbn::new("01M15"),
            Err(IdError::InvalidDbn(_))
        ));
    }

    #[test]
    fn certificate_code_requires_four_digits() {
        assert_eq!(CertificateCode::new("5130").unwrap().as_str(), "5130");
        assert_eq!(CertificateCode::new("0086").unwrap().as_str(), "0086");
        assert!(matches!(
            CertificateCode::new("513"),
            Err(IdError::InvalidCertificateCode(_))
        ));
        assert!(matches!(
            CertificateCode::new("513A"),
            Err(IdError::InvalidCertificateCode(_))
        ));
    }

    #[test]
    fn district_number_allows_community_and_citywide_districts_only() {
        assert_eq!(DistrictNumber::new(2).unwrap().as_u8(), 2);
        assert!(DistrictNumber::new(75).unwrap().is_district_75());
        assert!(DistrictNumber::new(79).is_ok());
        assert!(DistrictNumber::new(84).is_ok());
        assert!(matches!(
            DistrictNumber::new(0),
            Err(IdError::InvalidDistrict(0))
        ));
        assert!(matches!(
            DistrictNumber::new(33),
            Err(IdError::InvalidDistrict(33))
        ));
    }
}
