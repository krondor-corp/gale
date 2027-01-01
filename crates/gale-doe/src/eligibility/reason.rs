//! Typed failure reasons returned by [`super::eligible`].

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::applicant::{ClearanceStatus, Language};
use crate::credentials::{LicenseArea, Subject};
use crate::employer::{DateWindow, InstructionalSetting};
use crate::grade::GradeSpan;
use crate::ids::CertificateCode;

/// A hard eligibility rule failure returned by [`super::eligible`].
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reason {
    #[error("vacancy has no open seats")]
    NoOpenSeats,

    #[error("date {as_of} is outside vacancy posting window {window}")]
    OutsidePostingWindow {
        as_of: NaiveDate,
        window: DateWindow,
    },

    #[error("fingerprint / OPI clearance is not complete (status: {status})")]
    ClearanceNotComplete { status: ClearanceStatus },

    #[error(
        "current DOE teacher cannot transfer on {as_of} outside Open Market window {window} without a principal release"
    )]
    OutsideTransferWindow {
        as_of: NaiveDate,
        window: DateWindow,
    },

    #[error(
        "no eligibility rule configured for license area `{license_area}` (setting: {setting}, subject: {subject})"
    )]
    NoRuleForLicenseArea {
        license_area: LicenseArea,
        setting: InstructionalSetting,
        subject: Subject,
    },

    #[error("certificate `{code}` ({title}) expired on {expired_on} (checked as of {as_of})")]
    CertificateExpired {
        code: CertificateCode,
        title: String,
        expired_on: NaiveDate,
        as_of: NaiveDate,
    },

    #[error(
        "certificate `{code}` ({title}) is not effective until {issued_on} (checked as of {as_of})"
    )]
    CertificateNotYetEffective {
        code: CertificateCode,
        title: String,
        issued_on: NaiveDate,
        as_of: NaiveDate,
    },

    #[error("certificate `{code}` ({title}) is inactive or revoked")]
    CertificateInactive {
        code: CertificateCode,
        title: String,
    },

    #[error(
        "certificate `{base_code}` requires a companion extension/certificate (one of: {})",
        format_codes(required_one_of)
    )]
    MissingRequiredExtension {
        base_code: CertificateCode,
        required_one_of: Vec<CertificateCode>,
    },

    #[error(
        "certificate `{cert_code}` covers grades {cert_span}, which does not cover required grades {required_span}"
    )]
    GradeSpanMismatch {
        cert_code: CertificateCode,
        cert_span: GradeSpan,
        required_span: GradeSpan,
    },

    #[error(
        "no valid NYSED certificate for license area `{license_area}` (setting: {setting}, subject: {subject}); acceptable codes: {}",
        format_codes(acceptable_codes)
    )]
    MissingMatchingCertificate {
        license_area: LicenseArea,
        setting: InstructionalSetting,
        subject: Subject,
        acceptable_codes: Vec<CertificateCode>,
    },

    #[error(
        "vacancy requires a valid NYSED Bilingual Education Extension (7093) for {required_language}"
    )]
    MissingBilingualExtension { required_language: Language },

    #[error("vacancy requires proficiency in {required}")]
    MissingRequiredLanguage { required: Language },
}

fn format_codes(codes: &[CertificateCode]) -> String {
    codes
        .iter()
        .map(CertificateCode::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}
