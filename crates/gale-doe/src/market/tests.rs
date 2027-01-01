//! Story: P.S. 11 in Brooklyn posts a bilingual Spanish first-grade seat and
//! a middle-school math seat; Maria (bilingual, cleared), Bob (excessed math
//! teacher) and Carol (fingerprints pending) apply.

use std::io::Cursor;

use chrono::{NaiveDate, TimeZone, Utc};
use gale_store::{ingest_reader, Database, GraphSnapshot, IngestOptions};

use super::*;
use crate::applicant::{ApplicantStatus, ClearanceStatus, Language};
use crate::credentials::LicenseArea;
use crate::data::SchoolBand;
use crate::eligibility::{eligible, Reason};
use crate::preferences::{ApplicantPreference, SchoolPreference};

const FEED: &str = r#"
{"type":"node","kind":"school","external_id":"sch:15K011","label":"P.S. 11"}
{"type":"node","kind":"borough","external_id":"boro:K","label":"Brooklyn"}
{"type":"node","kind":"district","external_id":"dist:15","label":"District 15"}
{"type":"node","kind":"grade_band","external_id":"band:k8","label":"k8"}
{"type":"node","kind":"license_area","external_id":"lic:childhood_1_6","label":"childhood_1_6"}
{"type":"node","kind":"license_area","external_id":"lic:math_5_9","label":"math_5_9"}
{"type":"node","kind":"subject","external_id":"subj:common_branch","label":"common_branch"}
{"type":"node","kind":"subject","external_id":"subj:math","label":"math"}
{"type":"node","kind":"extension","external_id":"ext:7093","label":"Bilingual Education Extension"}
{"type":"node","kind":"language","external_id":"lang:es","label":"Spanish"}
{"type":"node","kind":"certificate","external_id":"cert:3014","label":"Childhood Education (grades 1-6)"}
{"type":"node","kind":"certificate","external_id":"cert:4013","label":"Mathematics (grades 5-9)"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:001","label":"bilingual first grade"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:002","label":"middle school math"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:003","label":"no grade span"}
{"type":"node","kind":"applicant","external_id":"app:maria","label":"Maria"}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"node","kind":"applicant","external_id":"app:carol","label":"Carol"}
{"type":"attr","node":"ext:7093","key":"code","value":"7093"}
{"type":"attr","node":"ext:7093","key":"kind","value":"bilingual"}
{"type":"attr","node":"lang:es","key":"iso_code","value":"es"}
{"type":"attr","node":"cert:3014","key":"code","value":"3014"}
{"type":"attr","node":"cert:4013","key":"code","value":"4013"}
{"type":"edge","src":"sch:15K011","rel":"located_in","dst":"boro:K"}
{"type":"edge","src":"sch:15K011","rel":"located_in","dst":"dist:15"}
{"type":"edge","src":"sch:15K011","rel":"serves_grade_band","dst":"band:k8"}
{"type":"edge","src":"sch:15K011","rel":"prefers","dst":"ext:7093","weight":0.5}
{"type":"attr","node":"sch:15K011","key":"hard_to_staff","value":true}
{"type":"attr","node":"sch:15K011","key":"lat","value":40.67}
{"type":"attr","node":"sch:15K011","key":"lon","value":-73.98}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:001"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:002"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:003"}
{"type":"edge","src":"vac:15K011:001","rel":"requires_license","dst":"lic:childhood_1_6"}
{"type":"edge","src":"vac:15K011:001","rel":"for_subject","dst":"subj:common_branch"}
{"type":"edge","src":"vac:15K011:001","rel":"requires_extension","dst":"ext:7093"}
{"type":"edge","src":"vac:15K011:001","rel":"requires_language","dst":"lang:es"}
{"type":"attr","node":"vac:15K011:001","key":"grade_span","value":"1-1"}
{"type":"attr","node":"vac:15K011:001","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:15K011:001","key":"posting_end","value":"2026-07-31"}
{"type":"attr","node":"vac:15K011:002","key":"license_area","value":"math_5_9"}
{"type":"attr","node":"vac:15K011:002","key":"subject","value":"math"}
{"type":"attr","node":"vac:15K011:002","key":"setting","value":"general_ed"}
{"type":"attr","node":"vac:15K011:002","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:15K011:002","key":"seats","value":2}
{"type":"attr","node":"vac:15K011:002","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:15K011:002","key":"posting_end","value":"2026-07-31"}
{"type":"attr","node":"vac:15K011:003","key":"license_area","value":"math_5_9"}
{"type":"attr","node":"vac:15K011:003","key":"subject","value":"math"}
{"type":"edge","src":"app:maria","rel":"holds_certificate","dst":"cert:3014","value":{"cert_type":"professional","issued_on":"2020-09-01","active":true}}
{"type":"edge","src":"app:maria","rel":"holds_license","dst":"lic:childhood_1_6","value":{"appointed":false}}
{"type":"edge","src":"app:maria","rel":"holds_extension","dst":"ext:7093","value":{"issued_on":"2021-01-01","language":"spanish"}}
{"type":"edge","src":"app:maria","rel":"speaks","dst":"lang:es"}
{"type":"edge","src":"app:maria","rel":"prefers","dst":"boro:K","weight":0.8}
{"type":"attr","node":"app:maria","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:maria","key":"status","value":{"kind":"new_hire"}}
{"type":"attr","node":"app:maria","key":"home_borough","value":"K"}
{"type":"attr","node":"app:maria","key":"lat","value":40.68}
{"type":"attr","node":"app:maria","key":"lon","value":-73.99}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2012-09-01"}}
{"type":"edge","src":"app:bob","rel":"holds_license","dst":"lic:math_5_9","value":{"appointed":true}}
{"type":"edge","src":"app:bob","rel":"employed_at","dst":"sch:15K011"}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:bob","key":"status","value":{"kind":"excessed_atr","former_school":"15K011"}}
{"type":"attr","node":"app:bob","key":"years_experience","value":12}
{"type":"attr","node":"app:bob","key":"seniority_years","value":12}
{"type":"attr","node":"app:bob","key":"home_district","value":"not a number"}
{"type":"edge","src":"app:carol","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"initial","issued_on":"2024-09-01","expires_on":"2029-09-01"}}
"#;

fn market() -> Market {
    let mut db = Database::open_in_memory().unwrap();
    let at = Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap();
    ingest_reader(&mut db, Cursor::new(FEED), &IngestOptions::new("test", at)).unwrap();
    Market::from_snapshot(&GraphSnapshot::at(None, &db).unwrap())
}

fn june_1() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 6, 1).unwrap()
}

#[test]
fn ps_11_is_read_from_its_edges_and_its_dbn() {
    let m = market();
    assert_eq!(m.schools.len(), 1);
    let ps_11 = &m.schools[0];
    assert_eq!(ps_11.profile.dbn.as_str(), "15K011");
    assert_eq!(ps_11.profile.borough, Borough::Brooklyn);
    assert_eq!(ps_11.profile.district.as_u8(), 15);
    assert_eq!(ps_11.profile.band, SchoolBand::K8);
    assert!(ps_11.profile.hard_to_staff);
    assert!(ps_11.location.is_some());
}

#[test]
fn a_vacancy_without_a_grade_span_is_left_out_and_reported() {
    let m = market();
    let ids: Vec<&str> = m
        .vacancies
        .iter()
        .map(|v| v.node.external_id.as_str())
        .collect();
    assert_eq!(ids, ["vac:15K011:001", "vac:15K011:002"]);
    assert!(m
        .issues
        .iter()
        .any(|i| i.node.as_str() == "vac:15K011:003" && i.problem.contains("grade span")));
}

#[test]
fn the_bilingual_seat_is_read_from_its_required_extension_and_language() {
    let m = market();
    let bilingual = &m.vacancies[0].vacancy;
    assert_eq!(bilingual.license_area, LicenseArea::Childhood1To6);
    assert_eq!(bilingual.bilingual_language, Some(Language::Spanish));
    assert_eq!(bilingual.seats, 1);
    // P.S. 11's stated preference for the bilingual extension reaches its vacancies.
    assert_eq!(
        bilingual.preferred_traits[0].trait_spec,
        SchoolPreference::BilingualExtension { language: None }
    );
    let math = &m.vacancies[1].vacancy;
    assert_eq!(math.seats, 2);
    assert_eq!(math.bilingual_language, None);
}

#[test]
fn maria_is_eligible_for_the_bilingual_seat_and_bob_for_math() {
    let m = market();
    let who = |id: &str| {
        m.applicants
            .iter()
            .find(|a| a.node.external_id.as_str() == id)
            .unwrap()
    };
    let (maria, bob, carol) = (who("app:maria"), who("app:bob"), who("app:carol"));
    let (bilingual, math) = (&m.vacancies[0].vacancy, &m.vacancies[1].vacancy);

    // Maria: bilingual, prefers Brooklyn at 0.8.
    assert_eq!(eligible(&maria.applicant, bilingual, june_1()), Ok(()));
    assert_eq!(
        maria.applicant.preferences[0].trait_spec,
        ApplicantPreference::Borough {
            borough: Borough::Brooklyn
        }
    );
    assert_eq!(maria.applicant.preferences[0].weight, 0.8);
    assert_eq!(maria.home_borough, Some(Borough::Brooklyn));

    // Bob: excessed, 12 years, employed at P.S. 11; eligible for math only.
    assert!(bob.is_excessed());
    assert_eq!(bob.employed_at.as_ref().unwrap().as_str(), "sch:15K011");
    assert_eq!(eligible(&bob.applicant, math, june_1()), Ok(()));
    assert!(eligible(&bob.applicant, bilingual, june_1()).is_err());
    assert_eq!(
        bob.applicant.seniority.as_ref().unwrap().years_of_service,
        12
    );
    assert!(m
        .issues
        .iter()
        .any(|i| i.node.as_str() == "app:bob" && i.problem.contains("home_district")));

    // Carol: no clearance recorded, so she counts as not started.
    assert_eq!(carol.applicant.clearance, ClearanceStatus::NotStarted);
    assert_eq!(carol.applicant.status, ApplicantStatus::NewHire);
    let reasons = eligible(&carol.applicant, math, june_1()).unwrap_err();
    assert!(reasons
        .iter()
        .any(|r| matches!(r, Reason::ClearanceNotComplete { .. })));
}

#[test]
fn distances_are_great_circle_kilometres() {
    let city_hall = GeoPoint {
        lat: 40.7128,
        lon: -74.0060,
    };
    let yankee_stadium = GeoPoint {
        lat: 40.8296,
        lon: -73.9262,
    };
    let km = city_hall.distance_km(yankee_stadium);
    assert!((14.0..15.5).contains(&km), "{km}");
}

#[test]
fn carol_withdraws_and_leaves_the_market_while_maria_says_she_is_still_looking() {
    let mut db = Database::open_in_memory().unwrap();
    let june_1 = Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap();
    ingest_reader(
        &mut db,
        Cursor::new(FEED),
        &IngestOptions::new("test", june_1),
    )
    .unwrap();

    // June 2: Carol is no longer looking; Maria says she still is.
    let june_2 = Utc.with_ymd_and_hms(2026, 6, 2, 9, 0, 0).unwrap();
    let update = r#"
{"type":"attr","node":"app:carol","key":"seeking","value":false}
{"type":"attr","node":"app:maria","key":"seeking","value":true}
"#;
    ingest_reader(
        &mut db,
        Cursor::new(update),
        &IngestOptions::new("test", june_2),
    )
    .unwrap();

    let ids = |m: &Market| -> Vec<String> {
        m.applicants
            .iter()
            .map(|a| a.node.external_id.to_string())
            .collect()
    };
    let before = Market::from_snapshot(&GraphSnapshot::at(Some(june_1), &db).unwrap());
    let after = Market::from_snapshot(&GraphSnapshot::at(Some(june_2), &db).unwrap());
    assert_eq!(ids(&before), ["app:bob", "app:carol", "app:maria"]);
    assert_eq!(ids(&after), ["app:bob", "app:maria"]);
    assert!(after.issues.iter().all(|i| i.node.as_str() != "app:carol"));
}
