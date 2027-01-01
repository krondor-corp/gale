//! NYSED certificates, extensions, NYC DOE licenses, and tenure areas.

mod license;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::applicant::Language;
use crate::ids::CertificateCode;

pub use license::{LicenseArea, Subject};

/// Official NYSED code for the Bilingual Education Extension (`data/nysed/titles.csv`).
pub const BILINGUAL_EXTENSION_CODE: &str = "7093";

/// Official NYSED code for the Gifted Education Extension (`data/nysed/titles.csv`).
pub const GIFTED_EXTENSION_CODE: &str = "9170";

/// NYC DOE tenure area (in NYC, tenure is conferred within a specific license
/// area; this newtype distinguishes tenure area from active vacancy license).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TenureArea(pub LicenseArea);

/// NYSED classroom teaching certificate type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CertificateType {
    /// Entry-level certificate, typically valid for 5 years.
    Initial,
    /// Indefinitely valid while 5-year NYSED registration / 100 CTLE hours are maintained.
    Professional,
    /// Alternative-pathway certificate (Transitional A / B / C), valid up to 3 years.
    Transitional,
    /// Graduate student internship certificate, valid up to 2 years while enrolled.
    Internship,
    /// Legacy pre-2004 permanent NYSED certificate (indefinitely valid).
    Permanent,
    /// Shortage-area supplementary certificate for already-certified teachers.
    Supplementary,
}

impl CertificateType {
    /// Standard NYSED statutory validity length in years, or `None` for
    /// indefinite certificates (`Professional`, `Permanent`).
    pub const fn standard_validity_years(self) -> Option<u32> {
        match self {
            Self::Initial => Some(5),
            Self::Professional | Self::Permanent => None,
            Self::Transitional => Some(3),
            Self::Internship => Some(2),
            Self::Supplementary => Some(5),
        }
    }
}

/// Category of an NYSED certificate extension or annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionKind {
    Bilingual,
    Gifted,
    SubjectContent,
    GradeLevel,
    Other,
}

/// An NYSED teaching certificate held by an applicant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Certificate {
    pub code: CertificateCode,
    pub title: String,
    pub cert_type: CertificateType,
    pub issued_on: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_on: Option<NaiveDate>,
    pub active: bool,
}

impl Certificate {
    pub fn new(
        code: CertificateCode,
        title: impl Into<String>,
        cert_type: CertificateType,
        issued_on: NaiveDate,
        expires_on: Option<NaiveDate>,
    ) -> Self {
        Self {
            code,
            title: title.into(),
            cert_type,
            issued_on,
            expires_on,
            active: true,
        }
    }

    /* Getters */

    /// True if this certificate is active and valid on `as_of`.
    pub fn is_valid_on(&self, as_of: NaiveDate) -> bool {
        self.active && as_of >= self.issued_on && self.expires_on.is_none_or(|exp| as_of <= exp)
    }

    /// True if this certificate has passed its expiration date on `as_of`.
    pub fn is_expired_on(&self, as_of: NaiveDate) -> bool {
        self.expires_on.is_some_and(|exp| as_of > exp)
    }

    /// True if this certificate's effective date is strictly after `as_of`.
    pub fn is_future_on(&self, as_of: NaiveDate) -> bool {
        as_of < self.issued_on
    }

    /* Setters */

    pub fn with_active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

/// An NYSED certificate extension held by an applicant (e.g. Bilingual Education
/// Extension `7093`, Gifted Education Extension `9170`, SWD-Math 7–12 Extension
/// `0104`, or a 5–6 grade extension `5131`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extension {
    pub code: CertificateCode,
    pub kind: ExtensionKind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    pub issued_on: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_on: Option<NaiveDate>,
    pub active: bool,
}

impl Extension {
    pub fn new(
        code: CertificateCode,
        kind: ExtensionKind,
        title: impl Into<String>,
        issued_on: NaiveDate,
        expires_on: Option<NaiveDate>,
    ) -> Self {
        Self {
            code,
            kind,
            title: title.into(),
            language: None,
            issued_on,
            expires_on,
            active: true,
        }
    }

    pub fn with_language(mut self, language: Language) -> Self {
        self.language = Some(language);
        self
    }

    /* Getters */

    /// True if this extension is active and valid on `as_of`.
    pub fn is_valid_on(&self, as_of: NaiveDate) -> bool {
        self.active && as_of >= self.issued_on && self.expires_on.is_none_or(|exp| as_of <= exp)
    }

    /// True if this extension has passed its expiration date on `as_of`.
    pub fn is_expired_on(&self, as_of: NaiveDate) -> bool {
        self.expires_on.is_some_and(|exp| as_of > exp)
    }

    /// True if this extension's effective date is strictly after `as_of`.
    pub fn is_future_on(&self, as_of: NaiveDate) -> bool {
        as_of < self.issued_on
    }

    /* Setters */

    pub fn with_active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

/// An NYC DOE license area held by an applicant, along with appointment status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoeLicense {
    pub area: LicenseArea,
    pub appointed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appointed_on: Option<NaiveDate>,
}

impl DoeLicense {
    pub fn appointed(area: LicenseArea, appointed_on: NaiveDate) -> Self {
        Self {
            area,
            appointed: true,
            appointed_on: Some(appointed_on),
        }
    }

    pub fn unappointed(area: LicenseArea) -> Self {
        Self {
            area,
            appointed: false,
            appointed_on: None,
        }
    }
}
