//! Hard eligibility rules for NYC DOE teacher hiring.
//!
//! `eligible(applicant, vacancy, as_of)` evaluates every hard legal/contractual
//! gate (open seats, posting window, OPI/PETS fingerprint clearance, UFT
//! Article 18 Open Market Transfer window, NYSED certificate/extension
//! validity and grade-span coverage via `data/doe/license_rules.csv`, and
//! bilingual extension/language requirements) and returns all failing reasons.

mod reason;

use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};

use crate::applicant::{Applicant, Language};
use crate::credentials::BILINGUAL_EXTENSION_CODE;
use crate::data::{license_rules, titles, CertificateArea, LicenseRule};
use crate::employer::Vacancy;
use crate::grade::GradeSpan;
use crate::ids::CertificateCode;

pub use reason::Reason;

/// Evaluate all hard NYC DOE hiring eligibility rules for `(applicant, vacancy)`
/// on `as_of`, using the vendored rule table in `data/doe/license_rules.csv`.
///
/// Returns `Ok(())` when every hard rule passes, or `Err(reasons)` listing
/// every violated rule.
pub fn eligible(
    applicant: &Applicant,
    vacancy: &Vacancy,
    as_of: NaiveDate,
) -> Result<(), Vec<Reason>> {
    eligible_with_rules(applicant, vacancy, as_of, license_rules())
}

/// Same as [`eligible`], parameterized by an explicit rule table slice.
pub fn eligible_with_rules(
    applicant: &Applicant,
    vacancy: &Vacancy,
    as_of: NaiveDate,
    rules: &[LicenseRule],
) -> Result<(), Vec<Reason>> {
    let mut reasons = Vec::new();

    // 1. Vacancy must have open seats and be within its posting window.
    if vacancy.seats == 0 {
        reasons.push(Reason::NoOpenSeats);
    }
    if !vacancy.posting_window.contains(as_of) {
        reasons.push(Reason::OutsidePostingWindow {
            as_of,
            window: vacancy.posting_window,
        });
    }

    // 2. OPI / PETS fingerprint clearance must be complete.
    if !applicant.clearance.is_cleared() {
        reasons.push(Reason::ClearanceNotComplete {
            status: applicant.clearance,
        });
    }

    // 3. Current appointed DOE teachers must be inside the Open Market Transfer
    //    window unless they have a principal release (UFT Contract Article 18).
    if applicant.status.requires_transfer_window() {
        let window = vacancy.effective_open_market_window(as_of.year());
        if !window.contains(as_of) {
            reasons.push(Reason::OutsideTransferWindow { as_of, window });
        }
    }

    // 4. NYSED certificate / license-area and grade-span rule from data table.
    if let Err(reason) = check_license_rules(applicant, vacancy, as_of, rules) {
        reasons.push(reason);
    }

    // 5. Bilingual vacancy requires a valid Bilingual Education Extension (7093)
    //    and proficiency in the target language.
    if let Some(required_language) = vacancy.bilingual_language {
        check_bilingual(applicant, required_language, as_of, &mut reasons);
    }

    if reasons.is_empty() {
        Ok(())
    } else {
        Err(reasons)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CredentialStatus {
    Valid,
    Expired {
        title: String,
        expired_on: NaiveDate,
    },
    NotYetEffective {
        title: String,
        issued_on: NaiveDate,
    },
    Inactive {
        title: String,
    },
    Missing,
}

fn credential_status(
    applicant: &Applicant,
    code: &CertificateCode,
    as_of: NaiveDate,
) -> CredentialStatus {
    let mut latest_expired: Option<(String, NaiveDate)> = None;
    let mut earliest_future: Option<(String, NaiveDate)> = None;
    let mut inactive_title: Option<String> = None;

    for cert in applicant
        .certificates
        .iter()
        .filter(|c| c.code.as_str() == code.as_str())
    {
        if cert.is_valid_on(as_of) {
            return CredentialStatus::Valid;
        }
        if !cert.active {
            inactive_title.get_or_insert_with(|| cert.title.clone());
        } else if let Some(exp) = cert.expires_on.filter(|_| cert.is_expired_on(as_of)) {
            if latest_expired.as_ref().is_none_or(|(_, prev)| exp > *prev) {
                latest_expired = Some((cert.title.clone(), exp));
            }
        } else if cert.is_future_on(as_of)
            && earliest_future
                .as_ref()
                .is_none_or(|(_, prev)| cert.issued_on < *prev)
        {
            earliest_future = Some((cert.title.clone(), cert.issued_on));
        }
    }

    for ext in applicant
        .extensions
        .iter()
        .filter(|e| e.code.as_str() == code.as_str())
    {
        if ext.is_valid_on(as_of) {
            return CredentialStatus::Valid;
        }
        if !ext.active {
            inactive_title.get_or_insert_with(|| ext.title.clone());
        } else if let Some(exp) = ext.expires_on.filter(|_| ext.is_expired_on(as_of)) {
            if latest_expired.as_ref().is_none_or(|(_, prev)| exp > *prev) {
                latest_expired = Some((ext.title.clone(), exp));
            }
        } else if ext.is_future_on(as_of)
            && earliest_future
                .as_ref()
                .is_none_or(|(_, prev)| ext.issued_on < *prev)
        {
            earliest_future = Some((ext.title.clone(), ext.issued_on));
        }
    }

    if let Some((title, expired_on)) = latest_expired {
        CredentialStatus::Expired { title, expired_on }
    } else if let Some((title, issued_on)) = earliest_future {
        CredentialStatus::NotYetEffective { title, issued_on }
    } else if let Some(title) = inactive_title {
        CredentialStatus::Inactive { title }
    } else {
        CredentialStatus::Missing
    }
}

fn select_rules<'a>(rules: &'a [LicenseRule], vacancy: &Vacancy) -> Vec<&'a LicenseRule> {
    let area_and_setting: Vec<&LicenseRule> = rules
        .iter()
        .filter(|r| r.license_area == vacancy.license_area && r.matches_setting(vacancy.setting))
        .collect();

    let subject_specific: Vec<&LicenseRule> = area_and_setting
        .iter()
        .copied()
        .filter(|r| r.subject == Some(vacancy.subject))
        .collect();

    if !subject_specific.is_empty() {
        subject_specific
    } else {
        area_and_setting
            .into_iter()
            .filter(|r| r.subject.is_none())
            .collect()
    }
}

fn check_license_rules(
    applicant: &Applicant,
    vacancy: &Vacancy,
    as_of: NaiveDate,
    rules: &[LicenseRule],
) -> Result<(), Reason> {
    let active_rules = select_rules(rules, vacancy);
    if active_rules.is_empty() {
        return Err(Reason::NoRuleForLicenseArea {
            license_area: vacancy.license_area,
            setting: vacancy.setting,
            subject: vacancy.subject,
        });
    }

    // Pass 1: Look for any fully satisfied rule.
    for rule in &active_rules {
        if !rule.effective_grade_span.covers(vacancy.grade_band) {
            continue;
        }
        let base_ok =
            credential_status(applicant, &rule.cert_code, as_of) == CredentialStatus::Valid;
        let companion_ok = rule.required_companion_code.as_ref().is_none_or(|comp| {
            credential_status(applicant, comp, as_of) == CredentialStatus::Valid
        });
        if base_ok && companion_ok {
            return Ok(());
        }
    }

    // Pass 2: Expired, not-yet-effective, or inactive credential on a matching rule
    // whose grade span covers the vacancy.
    if let Some(date_err) = find_date_or_status_failure(applicant, vacancy, as_of, &active_rules) {
        return Err(date_err);
    }

    // Pass 3: Valid base cert covering the vacancy's grades, missing companion extension.
    for rule in &active_rules {
        if !rule.effective_grade_span.covers(vacancy.grade_band) {
            continue;
        }
        if rule.required_companion_code.is_some()
            && credential_status(applicant, &rule.cert_code, as_of) == CredentialStatus::Valid
        {
            let required_one_of: Vec<CertificateCode> = active_rules
                .iter()
                .filter(|r| {
                    r.cert_code == rule.cert_code
                        && r.effective_grade_span.covers(vacancy.grade_band)
                })
                .filter_map(|r| r.required_companion_code.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            return Err(Reason::MissingRequiredExtension {
                base_code: rule.cert_code.clone(),
                required_one_of,
            });
        }
    }

    // Pass 4: Valid certificate in the right area whose grade span doesn't cover the vacancy.
    if let Some(span_err) = find_grade_span_mismatch(applicant, vacancy, as_of, &active_rules) {
        return Err(span_err);
    }

    // Pass 5: No matching certificate found.
    let acceptable_codes = active_rules
        .iter()
        .map(|r| r.cert_code.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Err(Reason::MissingMatchingCertificate {
        license_area: vacancy.license_area,
        setting: vacancy.setting,
        subject: vacancy.subject,
        acceptable_codes,
    })
}

fn find_date_or_status_failure(
    applicant: &Applicant,
    vacancy: &Vacancy,
    as_of: NaiveDate,
    active_rules: &[&LicenseRule],
) -> Option<Reason> {
    for rule in active_rules {
        if !rule.effective_grade_span.covers(vacancy.grade_band) {
            continue;
        }
        let base_status = credential_status(applicant, &rule.cert_code, as_of);
        let comp_status = rule
            .required_companion_code
            .as_ref()
            .map(|c| (c, credential_status(applicant, c, as_of)));

        match (&base_status, &comp_status) {
            (
                CredentialStatus::Expired { title, expired_on },
                None | Some((_, CredentialStatus::Valid)),
            ) => {
                return Some(Reason::CertificateExpired {
                    code: rule.cert_code.clone(),
                    title: title.clone(),
                    expired_on: *expired_on,
                    as_of,
                });
            }
            (
                CredentialStatus::NotYetEffective { title, issued_on },
                None | Some((_, CredentialStatus::Valid)),
            ) => {
                return Some(Reason::CertificateNotYetEffective {
                    code: rule.cert_code.clone(),
                    title: title.clone(),
                    issued_on: *issued_on,
                    as_of,
                });
            }
            (CredentialStatus::Inactive { title }, None | Some((_, CredentialStatus::Valid))) => {
                return Some(Reason::CertificateInactive {
                    code: rule.cert_code.clone(),
                    title: title.clone(),
                });
            }
            (
                CredentialStatus::Valid,
                Some((comp_code, CredentialStatus::Expired { title, expired_on })),
            ) => {
                return Some(Reason::CertificateExpired {
                    code: (*comp_code).clone(),
                    title: title.clone(),
                    expired_on: *expired_on,
                    as_of,
                });
            }
            (
                CredentialStatus::Valid,
                Some((comp_code, CredentialStatus::NotYetEffective { title, issued_on })),
            ) => {
                return Some(Reason::CertificateNotYetEffective {
                    code: (*comp_code).clone(),
                    title: title.clone(),
                    issued_on: *issued_on,
                    as_of,
                });
            }
            (CredentialStatus::Valid, Some((comp_code, CredentialStatus::Inactive { title }))) => {
                return Some(Reason::CertificateInactive {
                    code: (*comp_code).clone(),
                    title: title.clone(),
                });
            }
            _ => {}
        }
    }
    None
}

fn find_grade_span_mismatch(
    applicant: &Applicant,
    vacancy: &Vacancy,
    as_of: NaiveDate,
    active_rules: &[&LicenseRule],
) -> Option<Reason> {
    for rule in active_rules {
        let base_ok =
            credential_status(applicant, &rule.cert_code, as_of) == CredentialStatus::Valid;
        let companion_ok = rule.required_companion_code.as_ref().is_none_or(|comp| {
            credential_status(applicant, comp, as_of) == CredentialStatus::Valid
        });
        if base_ok && companion_ok && !rule.effective_grade_span.covers(vacancy.grade_band) {
            return Some(Reason::GradeSpanMismatch {
                cert_code: rule.cert_code.clone(),
                cert_span: rule.effective_grade_span,
                required_span: vacancy.grade_band,
            });
        }
    }

    let expected_areas: BTreeSet<CertificateArea> = active_rules
        .iter()
        .filter_map(|r| catalog_entry(&r.cert_code).map(|t| t.area))
        .collect();
    for cert in &applicant.certificates {
        if !cert.is_valid_on(as_of) {
            continue;
        }
        if let Some(entry) = catalog_entry(&cert.code) {
            if expected_areas.contains(&entry.area) {
                if let Ok(cert_span) = entry.grade_span.parse::<GradeSpan>() {
                    if !cert_span.covers(vacancy.grade_band) {
                        return Some(Reason::GradeSpanMismatch {
                            cert_code: cert.code.clone(),
                            cert_span,
                            required_span: vacancy.grade_band,
                        });
                    }
                }
            }
        }
    }
    None
}

fn check_bilingual(
    applicant: &Applicant,
    required_language: Language,
    as_of: NaiveDate,
    reasons: &mut Vec<Reason>,
) {
    let bilingual_code =
        CertificateCode::new(BILINGUAL_EXTENSION_CODE).expect("7093 is a valid 4-digit code");
    match credential_status(applicant, &bilingual_code, as_of) {
        CredentialStatus::Valid => {}
        CredentialStatus::Expired { title, expired_on } => {
            reasons.push(Reason::CertificateExpired {
                code: bilingual_code,
                title,
                expired_on,
                as_of,
            });
        }
        CredentialStatus::NotYetEffective { title, issued_on } => {
            reasons.push(Reason::CertificateNotYetEffective {
                code: bilingual_code,
                title,
                issued_on,
                as_of,
            });
        }
        CredentialStatus::Inactive { title } => {
            reasons.push(Reason::CertificateInactive {
                code: bilingual_code,
                title,
            });
        }
        CredentialStatus::Missing => {
            reasons.push(Reason::MissingBilingualExtension { required_language });
        }
    }

    if !applicant.has_language_on(required_language, as_of) {
        reasons.push(Reason::MissingRequiredLanguage {
            required: required_language,
        });
    }
}

fn catalog_entry(code: &CertificateCode) -> Option<&'static crate::data::CertificateTitle> {
    titles().iter().find(|t| t.code == code.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::applicant::{ApplicantStatus, ClearanceStatus};
    use crate::credentials::{
        Certificate, CertificateType, DoeLicense, Extension, ExtensionKind, LicenseArea, Subject,
    };
    use crate::employer::{DateWindow, InstructionalSetting};
    use crate::grade::Grade;
    use crate::ids::{ApplicantId, SchoolDbn, VacancyId};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn cert(
        code: &str,
        title: &str,
        cert_type: CertificateType,
        issued: NaiveDate,
        expires: Option<NaiveDate>,
    ) -> Certificate {
        Certificate::new(
            CertificateCode::new(code).unwrap(),
            title,
            cert_type,
            issued,
            expires,
        )
    }

    fn ext(
        code: &str,
        kind: ExtensionKind,
        title: &str,
        issued: NaiveDate,
        expires: Option<NaiveDate>,
    ) -> Extension {
        Extension::new(
            CertificateCode::new(code).unwrap(),
            kind,
            title,
            issued,
            expires,
        )
    }

    fn spring_window() -> DateWindow {
        DateWindow::new(date(2026, 4, 1), date(2026, 8, 31)).unwrap()
    }

    #[test]
    fn swd_7_12_cert_is_eligible_for_a_math_7_12_ict_seat_but_not_gen_ed_or_self_contained_without_extension(
    ) {
        let as_of = date(2026, 5, 15);
        let alice = Applicant::new(
            ApplicantId::new("alice").unwrap(),
            "Alice Rivera",
            ApplicantStatus::NewHire,
            ClearanceStatus::Cleared,
        )
        .with_certificate(cert(
            "0086",
            "Students with Disabilities (grades 7-12)",
            CertificateType::Initial,
            date(2024, 9, 1),
            Some(date(2029, 8, 31)),
        ));

        let bronx_hs = SchoolDbn::new("10X440").unwrap();

        // 1. Math 7-12 ICT special-education co-teacher seat: Alice IS eligible.
        let ict_math_seat = Vacancy::new(
            VacancyId::new("vac-10x440-swd-ict-math").unwrap(),
            bronx_hs.clone(),
            LicenseArea::Swd7To12,
            Subject::Math,
            GradeSpan::grades_7_12(),
            1,
            spring_window(),
        )
        .with_setting(InstructionalSetting::Ict);

        assert_eq!(eligible(&alice, &ict_math_seat, as_of), Ok(()));

        // 2. General-education Math 7-12 seat: SWD 7-12 alone is NOT eligible.
        let gen_ed_math_seat = Vacancy::new(
            VacancyId::new("vac-10x440-math-gened").unwrap(),
            bronx_hs.clone(),
            LicenseArea::Math7To12,
            Subject::Math,
            GradeSpan::grades_7_12(),
            1,
            spring_window(),
        );

        let err = eligible(&alice, &gen_ed_math_seat, as_of).unwrap_err();
        assert!(matches!(
            err.as_slice(),
            [Reason::MissingMatchingCertificate {
                license_area: LicenseArea::Math7To12,
                ..
            }]
        ));

        // 3. Self-contained Math 7-12 special class: requires content extension
        //    (`0104` SWD-Math 7-12 Extension or `5130` Math 7-12).
        let self_contained_math = Vacancy::new(
            VacancyId::new("vac-10x440-swd-sc-math").unwrap(),
            bronx_hs,
            LicenseArea::Swd7To12,
            Subject::Math,
            GradeSpan::grades_7_12(),
            1,
            spring_window(),
        )
        .with_setting(InstructionalSetting::SelfContained);

        let err = eligible(&alice, &self_contained_math, as_of).unwrap_err();
        assert!(matches!(
            err.as_slice(),
            [Reason::MissingRequiredExtension { base_code, required_one_of }]
                if base_code.as_str() == "0086"
                    && required_one_of.iter().any(|c| c.as_str() == "0104")
                    && required_one_of.iter().any(|c| c.as_str() == "5130")
        ));

        // Adding the SWD - Mathematics 7-12 Extension (`0104`) makes Alice eligible.
        let alice_with_ext = alice.with_extension(ext(
            "0104",
            ExtensionKind::SubjectContent,
            "Students with Disabilities - Mathematics (grades 7-12) Extension",
            date(2025, 2, 1),
            None,
        ));
        assert_eq!(
            eligible(&alice_with_ext, &self_contained_math, as_of),
            Ok(())
        );
    }

    #[test]
    fn expired_initial_certificate_is_rejected_and_upgraded_professional_cert_passes() {
        let as_of = date(2026, 5, 15);
        let bob = Applicant::new(
            ApplicantId::new("bob").unwrap(),
            "Bob Chen",
            ApplicantStatus::NewHire,
            ClearanceStatus::Cleared,
        )
        .with_certificate(cert(
            "5130",
            "Mathematics (grades 7-12)",
            CertificateType::Initial,
            date(2020, 9, 1),
            Some(date(2025, 8, 31)),
        ));

        let math_vacancy = Vacancy::new(
            VacancyId::new("vac-02m416-math").unwrap(),
            SchoolDbn::new("02M416").unwrap(),
            LicenseArea::Math7To12,
            Subject::Math,
            GradeSpan::new(Grade::G9, Grade::G12).unwrap(),
            2,
            spring_window(),
        );

        let err = eligible(&bob, &math_vacancy, as_of).unwrap_err();
        assert_eq!(
            err,
            vec![Reason::CertificateExpired {
                code: CertificateCode::new("5130").unwrap(),
                title: "Mathematics (grades 7-12)".to_string(),
                expired_on: date(2025, 8, 31),
                as_of,
            }]
        );

        let bob_upgraded = bob.with_certificate(cert(
            "5130",
            "Mathematics (grades 7-12)",
            CertificateType::Professional,
            date(2025, 9, 1),
            None,
        ));
        assert_eq!(eligible(&bob_upgraded, &math_vacancy, as_of), Ok(()));
    }

    #[test]
    fn open_market_transfer_window_gates_current_doe_teachers_but_not_excessed_atr_or_released_teachers(
    ) {
        let school_window = DateWindow::new(date(2026, 4, 1), date(2026, 10, 31)).unwrap();
        let ps11_vacancy = Vacancy::new(
            VacancyId::new("vac-02m011-childhood").unwrap(),
            SchoolDbn::new("02M011").unwrap(),
            LicenseArea::Childhood1To6,
            Subject::CommonBranch,
            GradeSpan::grades_1_6(),
            1,
            school_window,
        );

        let base_teacher = |status: ApplicantStatus| {
            Applicant::new(
                ApplicantId::new("carla").unwrap(),
                "Carla Ortiz",
                status,
                ClearanceStatus::Cleared,
            )
            .with_certificate(cert(
                "3014",
                "Childhood Education (grades 1-6)",
                CertificateType::Professional,
                date(2019, 9, 1),
                None,
            ))
            .with_license(DoeLicense::appointed(
                LicenseArea::Childhood1To6,
                date(2019, 9, 1),
            ))
        };

        let current_without_release = base_teacher(ApplicantStatus::CurrentDoe {
            current_school: SchoolDbn::new("01M015").unwrap(),
            principal_release: false,
        });

        assert_eq!(
            eligible(&current_without_release, &ps11_vacancy, date(2026, 5, 15)),
            Ok(())
        );

        let err = eligible(&current_without_release, &ps11_vacancy, date(2026, 9, 10)).unwrap_err();
        assert_eq!(
            err,
            vec![Reason::OutsideTransferWindow {
                as_of: date(2026, 9, 10),
                window: DateWindow::standard_open_market(2026),
            }]
        );

        let current_with_release = base_teacher(ApplicantStatus::CurrentDoe {
            current_school: SchoolDbn::new("01M015").unwrap(),
            principal_release: true,
        });
        assert_eq!(
            eligible(&current_with_release, &ps11_vacancy, date(2026, 9, 10)),
            Ok(())
        );

        let excessed = base_teacher(ApplicantStatus::ExcessedAtr {
            former_school: Some(SchoolDbn::new("01M015").unwrap()),
        });
        assert_eq!(
            eligible(&excessed, &ps11_vacancy, date(2026, 9, 10)),
            Ok(())
        );
    }

    #[test]
    fn bilingual_vacancy_requires_extension_7093_and_target_language_not_just_esol() {
        let as_of = date(2026, 6, 1);
        let bilingual_elem = Vacancy::new(
            VacancyId::new("vac-06m004-bilingual").unwrap(),
            SchoolDbn::new("06M004").unwrap(),
            LicenseArea::Childhood1To6,
            Subject::CommonBranch,
            GradeSpan::grades_1_6(),
            1,
            spring_window(),
        )
        .with_bilingual(Language::Spanish);

        let david = Applicant::new(
            ApplicantId::new("david").unwrap(),
            "David Morales",
            ApplicantStatus::NewHire,
            ClearanceStatus::Cleared,
        )
        .with_language(Language::Spanish)
        .with_certificate(cert(
            "3014",
            "Childhood Education (grades 1-6)",
            CertificateType::Initial,
            date(2023, 9, 1),
            Some(date(2028, 8, 31)),
        ))
        .with_certificate(cert(
            "7080",
            "English to Speakers of other Languages (all grades)",
            CertificateType::Initial,
            date(2023, 9, 1),
            Some(date(2028, 8, 31)),
        ));

        let err = eligible(&david, &bilingual_elem, as_of).unwrap_err();
        assert_eq!(
            err,
            vec![Reason::MissingBilingualExtension {
                required_language: Language::Spanish,
            }]
        );

        let david_bilingual = david.with_extension(
            ext(
                "7093",
                ExtensionKind::Bilingual,
                "Bilingual Education Extension",
                date(2024, 9, 1),
                None,
            )
            .with_language(Language::Spanish),
        );
        assert_eq!(eligible(&david_bilingual, &bilingual_elem, as_of), Ok(()));
    }

    #[test]
    fn grade_span_mismatch_catches_swd_1_6_for_high_school_and_childhood_1_6_for_kindergarten() {
        let as_of = date(2026, 5, 1);

        let elena = Applicant::new(
            ApplicantId::new("elena").unwrap(),
            "Elena Park",
            ApplicantStatus::NewHire,
            ClearanceStatus::Cleared,
        )
        .with_certificate(cert(
            "9014",
            "Students with Disabilities (grades 1-6)",
            CertificateType::Initial,
            date(2024, 9, 1),
            Some(date(2029, 8, 31)),
        ));

        let hs_swd_ict = Vacancy::new(
            VacancyId::new("vac-13k430-swd").unwrap(),
            SchoolDbn::new("13K430").unwrap(),
            LicenseArea::Swd7To12,
            Subject::Ela,
            GradeSpan::new(Grade::G9, Grade::G12).unwrap(),
            1,
            spring_window(),
        )
        .with_setting(InstructionalSetting::Ict);

        let err = eligible(&elena, &hs_swd_ict, as_of).unwrap_err();
        assert_eq!(
            err,
            vec![Reason::GradeSpanMismatch {
                cert_code: CertificateCode::new("9014").unwrap(),
                cert_span: GradeSpan::grades_1_6(),
                required_span: GradeSpan::new(Grade::G9, Grade::G12).unwrap(),
            }]
        );

        let frank = Applicant::new(
            ApplicantId::new("frank").unwrap(),
            "Frank Kim",
            ApplicantStatus::NewHire,
            ClearanceStatus::Cleared,
        )
        .with_certificate(cert(
            "3014",
            "Childhood Education (grades 1-6)",
            CertificateType::Professional,
            date(2020, 9, 1),
            None,
        ));

        let k_seat = Vacancy::new(
            VacancyId::new("vac-01m015-k").unwrap(),
            SchoolDbn::new("01M015").unwrap(),
            LicenseArea::Childhood1To6,
            Subject::CommonBranch,
            GradeSpan::new(Grade::K, Grade::K).unwrap(),
            1,
            spring_window(),
        );

        let err = eligible(&frank, &k_seat, as_of).unwrap_err();
        assert_eq!(
            err,
            vec![Reason::GradeSpanMismatch {
                cert_code: CertificateCode::new("3014").unwrap(),
                cert_span: GradeSpan::grades_1_6(),
                required_span: GradeSpan::new(Grade::K, Grade::K).unwrap(),
            }]
        );
    }

    #[test]
    fn multiple_violations_are_collected_together_in_one_pass() {
        let as_of = date(2026, 10, 1);
        let grace = Applicant::new(
            ApplicantId::new("grace").unwrap(),
            "Grace Liu",
            ApplicantStatus::CurrentDoe {
                current_school: SchoolDbn::new("24Q005").unwrap(),
                principal_release: false,
            },
            ClearanceStatus::Pending,
        )
        .with_certificate(cert(
            "5130",
            "Mathematics (grades 7-12)",
            CertificateType::Transitional,
            date(2023, 7, 1),
            Some(date(2026, 6, 30)),
        ));

        let closed_bilingual_math = Vacancy::new(
            VacancyId::new("vac-24q005-math").unwrap(),
            SchoolDbn::new("24Q005").unwrap(),
            LicenseArea::Math7To12,
            Subject::Math,
            GradeSpan::grades_7_12(),
            0,
            spring_window(),
        )
        .with_bilingual(Language::Mandarin);

        let reasons = eligible(&grace, &closed_bilingual_math, as_of).unwrap_err();
        assert!(reasons.contains(&Reason::NoOpenSeats));
        assert!(reasons
            .iter()
            .any(|r| matches!(r, Reason::OutsidePostingWindow { .. })));
        assert!(reasons.contains(&Reason::ClearanceNotComplete {
            status: ClearanceStatus::Pending
        }));
        assert!(reasons
            .iter()
            .any(|r| matches!(r, Reason::OutsideTransferWindow { .. })));
        assert!(reasons
            .iter()
            .any(|r| matches!(r, Reason::CertificateExpired { .. })));
        assert!(reasons.contains(&Reason::MissingBilingualExtension {
            required_language: Language::Mandarin
        }));
        assert!(reasons.contains(&Reason::MissingRequiredLanguage {
            required: Language::Mandarin
        }));
    }

    #[test]
    fn math_7_12_plus_5_6_extension_covers_a_6_8_middle_school_math_seat() {
        let as_of = date(2026, 5, 10);
        let middle_math = Vacancy::new(
            VacancyId::new("vac-03m054-math-6-8").unwrap(),
            SchoolDbn::new("03M054").unwrap(),
            LicenseArea::Math5To9,
            Subject::Math,
            GradeSpan::new(Grade::G6, Grade::G8).unwrap(),
            1,
            spring_window(),
        );

        let hannah = Applicant::new(
            ApplicantId::new("hannah").unwrap(),
            "Hannah Patel",
            ApplicantStatus::NewHire,
            ClearanceStatus::Cleared,
        )
        .with_certificate(cert(
            "5130",
            "Mathematics (grades 7-12)",
            CertificateType::Initial,
            date(2024, 9, 1),
            Some(date(2029, 8, 31)),
        ));

        let err = eligible(&hannah, &middle_math, as_of).unwrap_err();
        assert!(matches!(
            err.as_slice(),
            [Reason::GradeSpanMismatch { .. }] | [Reason::MissingRequiredExtension { .. }]
        ));

        let hannah_extended = hannah.with_extension(ext(
            "5131",
            ExtensionKind::GradeLevel,
            "Mathematics 5-6 Extension",
            date(2025, 9, 1),
            None,
        ));
        assert_eq!(eligible(&hannah_extended, &middle_math, as_of), Ok(()));
    }
}
