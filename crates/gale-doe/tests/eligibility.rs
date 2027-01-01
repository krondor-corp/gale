//! End-to-end domain tests for NYC DOE schools, vacancies, applicants,
//! preferences, and data-driven eligibility rules.

use chrono::NaiveDate;
use gale_doe::data::{schools, Borough, LicenseRule, SchoolBand};
use gale_doe::{
    eligible, eligible_with_rules, Applicant, ApplicantId, ApplicantPreference, ApplicantStatus,
    Certificate, CertificateCode, CertificateType, ClearanceStatus, DateWindow, DistrictNumber,
    DoeLicense, Extension, ExtensionKind, Grade, GradeSpan, InstructionalSetting, Language,
    LicenseArea, Reason, SchoolDbn, SchoolPreference, SchoolProfile, SchoolType, Seniority,
    StatementKind, Subject, TenureArea, Vacancy, VacancyId, WeightedTrait,
};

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

#[test]
fn school_profiles_hydrate_from_vendored_nyc_schools_including_district_75() {
    // Hydrate P.S. 015 (Manhattan elementary) and a District 75 school from data/nyc/schools.csv.
    let ps15_row = schools()
        .iter()
        .find(|s| s.dbn == "01M015")
        .expect("P.S. 015 is in vendored schools.csv");
    let ps15 = SchoolProfile::from_catalog(ps15_row)
        .unwrap()
        .with_hard_to_staff(false)
        .with_shortage_areas(vec![LicenseArea::Swd1To6, LicenseArea::Esol]);

    assert_eq!(ps15.dbn.as_str(), "01M015");
    assert_eq!(ps15.borough, Borough::Manhattan);
    assert_eq!(ps15.band, SchoolBand::Elementary);
    assert_eq!(ps15.school_type, SchoolType::Traditional);
    assert!(!ps15.is_hard_to_staff());
    assert!(ps15.has_shortage_area(LicenseArea::Swd1To6));

    let d75_row = schools()
        .iter()
        .find(|s| s.district == 75)
        .expect("District 75 schools are present");
    let d75 = SchoolProfile::from_catalog(d75_row)
        .unwrap()
        .with_hard_to_staff(true);
    assert_eq!(d75.school_type, SchoolType::District75);
    assert!(d75.district.is_district_75());
    assert!(d75.is_hard_to_staff());
}

#[test]
fn bronx_high_school_evaluates_a_diverse_pool_of_applicants_for_swd_ict_and_bilingual_math() {
    // Pick a real Bronx high school from the vendored catalog.
    let bronx_hs_row = schools()
        .iter()
        .find(|s| s.borough == Borough::Bronx && s.band == SchoolBand::High)
        .expect("Bronx high school exists");
    let bronx_hs = SchoolProfile::from_catalog(bronx_hs_row)
        .unwrap()
        .with_hard_to_staff(true)
        .with_shortage_areas(vec![LicenseArea::Swd7To12, LicenseArea::Math7To12]);

    let posting = DateWindow::new(date(2026, 4, 15), date(2026, 8, 31)).unwrap();

    // Vacancy 1: Math 7-12 ICT special-education co-teacher seat.
    let ict_math_seat = Vacancy::new(
        VacancyId::new("vac-bronx-ict-math").unwrap(),
        bronx_hs.dbn.clone(),
        LicenseArea::Swd7To12,
        Subject::Math,
        GradeSpan::new(Grade::G9, Grade::G12).unwrap(),
        2,
        posting,
    )
    .with_setting(InstructionalSetting::Ict)
    .with_preferred_trait(
        WeightedTrait::new(
            SchoolPreference::GradeBandExperience {
                band: SchoolBand::High,
                min_years: Some(2),
            },
            0.9,
        )
        .unwrap(),
    )
    .with_preferred_trait(
        WeightedTrait::new(
            SchoolPreference::BilingualExtension {
                language: Some(Language::Spanish),
            },
            0.7,
        )
        .unwrap(),
    );

    // Vacancy 2: Bilingual Spanish Mathematics 7-12 general-ed seat.
    let bilingual_math_seat = Vacancy::new(
        VacancyId::new("vac-bronx-bilingual-math").unwrap(),
        bronx_hs.dbn.clone(),
        LicenseArea::Math7To12,
        Subject::Math,
        GradeSpan::new(Grade::G9, Grade::G12).unwrap(),
        1,
        posting,
    )
    .with_bilingual(Language::Spanish);

    // Alice: NYC Teaching Fellow on an active Transitional B SWD All Grades (`0254`) cert.
    let alice = Applicant::new(
        ApplicantId::new("alice").unwrap(),
        "Alice Rivera",
        ApplicantStatus::NewHire,
        ClearanceStatus::Cleared,
    )
    .with_certificate(cert(
        "0254",
        "Students with Disabilities (all grades)",
        CertificateType::Transitional,
        date(2025, 7, 1),
        Some(date(2028, 6, 30)),
    ))
    .with_willing_boroughs(vec![Borough::Bronx, Borough::Manhattan])
    .with_willing_districts(vec![DistrictNumber::new(10).unwrap()])
    .with_statement(
        StatementKind::TeachingPhilosophy,
        "Co-teaching inclusive algebra classrooms in the Bronx.",
    )
    .with_preference(
        WeightedTrait::new(
            ApplicantPreference::Borough {
                borough: Borough::Bronx,
            },
            0.95,
        )
        .unwrap(),
    )
    .with_preference(WeightedTrait::new(ApplicantPreference::HardToStaff, 0.8).unwrap());

    // Bob: Returning DOE teacher (resigned 2 years ago) with Professional Math 7-12 (`5130`)
    // and Spanish Bilingual Education Extension (`7093`), 8 years experience.
    let bob = Applicant::new(
        ApplicantId::new("bob").unwrap(),
        "Bob Morales",
        ApplicantStatus::Returning {
            resigned_on: Some(date(2024, 6, 30)),
        },
        ClearanceStatus::Cleared,
    )
    .with_certificate(cert(
        "5130",
        "Mathematics (grades 7-12)",
        CertificateType::Professional,
        date(2017, 9, 1),
        None,
    ))
    .with_extension(
        Extension::new(
            CertificateCode::new("7093").unwrap(),
            ExtensionKind::Bilingual,
            "Bilingual Education Extension",
            date(2018, 9, 1),
            None,
        )
        .with_language(Language::Spanish),
    )
    .with_license(DoeLicense::unappointed(LicenseArea::Math7To12))
    .with_tenure(
        TenureArea(LicenseArea::Math7To12),
        true,
        Seniority {
            license_area: LicenseArea::Math7To12,
            years_of_service: 8,
            service_start_date: Some(date(2016, 9, 1)),
        },
    )
    .with_experience(8, vec![SchoolBand::High])
    .with_language(Language::Spanish);

    // Chloe: Graduate intern on an Internship SWD 7-12 cert whose fingerprint
    // clearance is still pending at OPI.
    let chloe = Applicant::new(
        ApplicantId::new("chloe").unwrap(),
        "Chloe Nguyen",
        ApplicantStatus::NewHire,
        ClearanceStatus::Pending,
    )
    .with_certificate(cert(
        "0086",
        "Students with Disabilities (grades 7-12)",
        CertificateType::Internship,
        date(2025, 9, 1),
        Some(date(2027, 8, 31)),
    ));

    let as_of = date(2026, 6, 10);

    // Alice qualifies for the ICT SWD seat via `0254` (SWD All Grades), not Bilingual Math.
    assert_eq!(eligible(&alice, &ict_math_seat, as_of), Ok(()));
    assert!(eligible(&alice, &bilingual_math_seat, as_of).is_err());
    assert!(alice.is_willing_in_borough(Borough::Bronx));
    assert!(!alice.is_willing_in_borough(Borough::StatenIsland));

    // Bob qualifies for the Bilingual Math 7-12 seat (not the SWD ICT seat).
    assert_eq!(eligible(&bob, &bilingual_math_seat, as_of), Ok(()));
    assert!(eligible(&bob, &ict_math_seat, as_of).is_err());
    assert!(bob.status.has_prior_doe_service());

    // Chloe has the right certificate for ICT SWD 7-12, but is blocked solely by pending clearance.
    assert_eq!(
        eligible(&chloe, &ict_math_seat, as_of),
        Err(vec![Reason::ClearanceNotComplete {
            status: ClearanceStatus::Pending
        }])
    );
}

#[test]
fn eligibility_is_driven_by_rule_table_data_not_hardcoded_match_arms() {
    // Provide a custom one-row rule table allowing Computer Science (`0236`)
    // for a `math_7_12` vacancy, proving `eligible_with_rules` obeys the data table.
    let custom_rules = vec![LicenseRule {
        license_area: LicenseArea::Math7To12,
        setting: None,
        subject: None,
        cert_code: CertificateCode::new("0236").unwrap(),
        required_companion_code: None,
        effective_grade_span: GradeSpan::all(),
    }];

    let as_of = date(2026, 5, 1);
    let dana = Applicant::new(
        ApplicantId::new("dana").unwrap(),
        "Dana Brooks",
        ApplicantStatus::NewHire,
        ClearanceStatus::Cleared,
    )
    .with_certificate(cert(
        "0236",
        "Computer Science (all grades)",
        CertificateType::Professional,
        date(2024, 9, 1),
        None,
    ));

    let math_vacancy = Vacancy::new(
        VacancyId::new("vac-custom").unwrap(),
        SchoolDbn::new("02M416").unwrap(),
        LicenseArea::Math7To12,
        Subject::Math,
        GradeSpan::grades_7_12(),
        1,
        DateWindow::new(date(2026, 4, 1), date(2026, 8, 31)).unwrap(),
    );

    // Fails under the real vendored DOE table (`0236` is not accepted for Math 7-12).
    assert!(eligible(&dana, &math_vacancy, as_of).is_err());
    // Passes under the custom data table.
    assert_eq!(
        eligible_with_rules(&dana, &math_vacancy, as_of, &custom_rules),
        Ok(())
    );
}
