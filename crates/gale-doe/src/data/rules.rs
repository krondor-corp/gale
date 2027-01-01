//! Data-driven eligibility rules table (`data/doe/license_rules.csv`).
//!
//! Maps NYC DOE vacancy license areas (optionally qualified by instructional
//! setting and subject) to acceptable NYSED classroom certificate codes,
//! required companion extensions/certificates, and effective grade spans.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::credentials::{LicenseArea, Subject};
use crate::employer::InstructionalSetting;
use crate::grade::GradeSpan;
use crate::ids::CertificateCode;

use super::DataError;

const LICENSE_RULES_CSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/doe/license_rules.csv"
));

/// One data-driven rule row from `data/doe/license_rules.csv`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseRule {
    pub license_area: LicenseArea,
    /// `None` matches any instructional setting (`any` in CSV).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setting: Option<InstructionalSetting>,
    /// `None` matches any subject (`any` in CSV).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<Subject>,
    pub cert_code: CertificateCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_companion_code: Option<CertificateCode>,
    pub effective_grade_span: GradeSpan,
}

impl LicenseRule {
    /* Getters */

    /// True if this rule applies to a vacancy's instructional setting.
    pub fn matches_setting(&self, setting: InstructionalSetting) -> bool {
        self.setting.is_none_or(|required| required == setting)
    }
}

#[derive(Deserialize)]
struct LicenseRuleRow {
    license_area: String,
    setting: String,
    subject: String,
    cert_code: String,
    required_companion_code: String,
    effective_grade_span: String,
}

/// Return all vendored license-to-certificate eligibility rules, parsed once
/// from `data/doe/license_rules.csv`.
pub fn license_rules() -> &'static [LicenseRule] {
    static CACHE: OnceLock<Vec<LicenseRule>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_license_rules(LICENSE_RULES_CSV)
            .expect("vendored data/doe/license_rules.csv must be valid")
    })
}

fn parse_license_rules(input: &str) -> Result<Vec<LicenseRule>, DataError> {
    let mut reader = csv::Reader::from_reader(input.as_bytes());
    let mut out = Vec::new();

    for (idx, record) in reader.deserialize::<LicenseRuleRow>().enumerate() {
        let row_num = idx + 2;
        let raw = record?;

        let license_area = raw
            .license_area
            .trim()
            .parse::<LicenseArea>()
            .map_err(|v| DataError::InvalidLicenseArea {
                row: row_num,
                value: v,
            })?;

        let setting_raw = raw.setting.trim();
        let setting = if setting_raw.eq_ignore_ascii_case("any") {
            None
        } else {
            Some(setting_raw.parse::<InstructionalSetting>().map_err(|v| {
                DataError::InvalidSetting {
                    row: row_num,
                    value: v,
                }
            })?)
        };

        let subject_raw = raw.subject.trim();
        let subject = if subject_raw.eq_ignore_ascii_case("any") {
            None
        } else {
            Some(
                subject_raw
                    .parse::<Subject>()
                    .map_err(|v| DataError::InvalidSubject {
                        row: row_num,
                        value: v,
                    })?,
            )
        };

        let cert_code = CertificateCode::new(&raw.cert_code).map_err(|_| {
            DataError::InvalidCertificateCode {
                row: row_num,
                value: raw.cert_code.trim().to_string(),
            }
        })?;

        let comp_raw = raw.required_companion_code.trim();
        let required_companion_code = if comp_raw.is_empty() {
            None
        } else {
            Some(
                CertificateCode::new(comp_raw).map_err(|_| DataError::InvalidCertificateCode {
                    row: row_num,
                    value: comp_raw.to_string(),
                })?,
            )
        };

        let effective_grade_span = raw
            .effective_grade_span
            .trim()
            .parse::<GradeSpan>()
            .map_err(|_| DataError::InvalidGradeSpan {
                row: row_num,
                value: raw.effective_grade_span.trim().to_string(),
            })?;

        out.push(LicenseRule {
            license_area,
            setting,
            subject,
            cert_code,
            required_companion_code,
            effective_grade_span,
        });
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::data::titles;

    use super::*;

    #[test]
    fn every_certificate_code_in_license_rules_exists_in_nysed_titles_catalog() {
        let catalog_codes: HashSet<&str> = titles().iter().map(|t| t.code.as_str()).collect();
        let rules = license_rules();

        assert!(
            rules.len() >= 100,
            "expected comprehensive rule table, got {} rows",
            rules.len()
        );

        for rule in rules {
            assert!(
                catalog_codes.contains(rule.cert_code.as_str()),
                "rule cert_code `{}` (for {}) not found in data/nysed/titles.csv",
                rule.cert_code,
                rule.license_area
            );
            if let Some(comp) = &rule.required_companion_code {
                assert!(
                    catalog_codes.contains(comp.as_str()),
                    "rule required_companion_code `{comp}` (for {}) not found in data/nysed/titles.csv",
                    rule.license_area
                );
            }
        }
    }

    #[test]
    fn malformed_rule_rows_are_rejected() {
        let bad_license =
            "license_area,setting,subject,cert_code,required_companion_code,effective_grade_span\n\
             wizardry,any,any,5130,,7-12\n";
        assert!(matches!(
            parse_license_rules(bad_license),
            Err(DataError::InvalidLicenseArea { row: 2, .. })
        ));

        let bad_span =
            "license_area,setting,subject,cert_code,required_companion_code,effective_grade_span\n\
             math_7_12,any,any,5130,,12-7\n";
        assert!(matches!(
            parse_license_rules(bad_span),
            Err(DataError::InvalidGradeSpan { row: 2, .. })
        ));

        let bad_code =
            "license_area,setting,subject,cert_code,required_companion_code,effective_grade_span\n\
             math_7_12,any,any,513X,,7-12\n";
        assert!(matches!(
            parse_license_rules(bad_code),
            Err(DataError::InvalidCertificateCode { row: 2, .. })
        ));
    }
}
