//! Rows for one applicant, school or vacancy, with the vocabulary they use.

use gale_doe::{ApplicantStatus, ClearanceStatus, DoeNodeKind, DoeRelation, SchoolDbn};
use serde_json::{json, Value};

use super::{vocab, RowSet};
use crate::dist::{Clearance, Status};
use crate::world::{band_of, SeedApplicant, SeedCert, SeedSchool, SeedVacancy};

/// A school: its node, location, band, features and need statement.
pub fn school(s: &SeedSchool) -> RowSet {
    let mut rows = RowSet::default();
    let id = school_node(&mut rows, s);
    let sch = s.school;

    let district = vocab::district(&mut rows, sch.district);
    rows.edge(&id, DoeRelation::LocatedIn, &district, None);
    let borough = vocab::borough(&mut rows, sch.borough);
    rows.edge(&id, DoeRelation::LocatedIn, &borough, None);
    let band = vocab::grade_band(&mut rows, sch.band);
    rows.edge(&id, DoeRelation::ServesGradeBand, &band, None);

    rows.attr(&id, "dbn", sch.dbn.as_str());
    rows.attr(&id, "district", sch.district);
    rows.attr(&id, "borough", sch.borough.to_string());
    rows.attr(&id, "grade_band", sch.band.to_string());
    rows.attr(&id, "hard_to_staff", s.hard_to_staff);
    rows.attr(&id, "enrolment", sch.enrolment);
    rows.attr(&id, "need_index", sch.need_index);
    rows.attr(&id, "lat", sch.lat);
    rows.attr(&id, "lon", sch.lon);
    if !s.need.is_empty() {
        rows.attr(&id, "school_need", s.need.as_str());
    }
    rows
}

/// A vacancy, the school posting it, and what it requires.
pub fn vacancy(v: &SeedVacancy, s: &SeedSchool) -> RowSet {
    let mut rows = RowSet::default();
    let school = school_node(&mut rows, s);
    let label = format!(
        "{} {} at {}",
        v.license.as_str(),
        v.setting.as_str(),
        s.school.dbn
    );
    rows.node(DoeNodeKind::Vacancy, &v.id, &label);
    rows.edge(&school, DoeRelation::HasVacancy, &v.id, None);

    let license = vocab::license(&mut rows, v.license);
    rows.edge(&v.id, DoeRelation::RequiresLicense, &license, None);
    let subject = vocab::subject(&mut rows, v.subject);
    rows.edge(&v.id, DoeRelation::ForSubject, &subject, None);
    let band = vocab::grade_band(&mut rows, band_of(v.level));
    rows.edge(&v.id, DoeRelation::ForGradeBand, &band, None);

    rows.attr(&v.id, "license_area", v.license.as_str());
    rows.attr(&v.id, "setting", v.setting.as_str());
    rows.attr(&v.id, "subject", v.subject.as_str());
    rows.attr(&v.id, "grade_span", v.grade_span.as_str());
    rows.attr(&v.id, "seats", v.seats);
    rows.attr(&v.id, "posting_start", v.posting_start.to_string());
    rows.attr(&v.id, "posting_end", v.posting_end.to_string());

    if let Some(lang) = v.bilingual {
        let ext = vocab::bilingual_extension(&mut rows);
        rows.edge(&v.id, DoeRelation::RequiresExtension, &ext, None);
        let language = vocab::language(&mut rows, lang);
        rows.edge(&v.id, DoeRelation::RequiresLanguage, &language, None);
        rows.attr(
            &v.id,
            "bilingual_language",
            vocab::doe_language(lang).as_str(),
        );
    }
    if !v.description.is_empty() {
        rows.attr(&v.id, "vacancy_description", v.description.as_str());
    }
    rows
}

/// An applicant: pathway, credentials, languages, home and statement.
pub fn applicant(a: &SeedApplicant, schools: &[SeedSchool]) -> RowSet {
    let mut rows = RowSet::default();
    let id = a.id.as_str();
    rows.node(
        DoeNodeKind::Applicant,
        id,
        &format!("Applicant {}", &id[4..]),
    );

    let school = a.school.map(|i| &schools[i]);
    let dbn = school.map(|s| SchoolDbn::new(&s.school.dbn).expect("vendored DBNs are valid"));
    let status = match a.status {
        Status::NewHire => ApplicantStatus::NewHire,
        Status::CurrentDoe | Status::OmtSeeking => ApplicantStatus::CurrentDoe {
            current_school: dbn.expect("DOE teachers have a school"),
            principal_release: a.status == Status::CurrentDoe,
        },
        Status::ExcessedAtr => ApplicantStatus::ExcessedAtr { former_school: dbn },
    };
    if let ApplicantStatus::CurrentDoe {
        principal_release, ..
    } = &status
    {
        rows.attr(id, "principal_release", *principal_release);
    }
    if a.is_employed() {
        let s = school.expect("DOE teachers have a school");
        let sch = school_node(&mut rows, s);
        rows.edge(id, DoeRelation::EmployedAt, &sch, None);
    }
    rows.attr(
        id,
        "status",
        serde_json::to_value(&status).expect("status serializes"),
    );

    let clearance = match a.clearance {
        Clearance::Cleared => ClearanceStatus::Cleared,
        Clearance::Pending => ClearanceStatus::Pending,
        Clearance::NotStarted => ClearanceStatus::NotStarted,
    };
    rows.attr(
        id,
        "clearance",
        serde_json::to_value(clearance).expect("clearance serializes"),
    );
    rows.attr(id, "years_experience", a.seniority);
    rows.attr(id, "seniority_years", a.seniority);
    rows.attr(id, "tenured", a.tenured);

    for cert in &a.certs {
        let c = vocab::certificate(&mut rows, &cert.code);
        rows.edge(
            id,
            DoeRelation::HoldsCertificate,
            &c,
            Some(certificate_value(cert, true)),
        );
        let license = vocab::license(&mut rows, cert.license);
        rows.edge(
            id,
            DoeRelation::HoldsLicense,
            &license,
            Some(json!({ "appointed": a.status != Status::NewHire })),
        );
    }

    if let Some(lang) = a.language {
        let language = vocab::language(&mut rows, lang);
        rows.edge(id, DoeRelation::Speaks, &language, None);
        if let Some(issued) = a.bilingual_ext {
            let ext = vocab::bilingual_extension(&mut rows);
            let value = json!({
                "language": vocab::doe_language(lang).as_str(),
                "issued_on": issued.to_string(),
            });
            rows.edge(id, DoeRelation::HoldsExtension, &ext, Some(value));
        }
    }

    let band = vocab::grade_band(&mut rows, a.preferred_band);
    rows.weighted_edge(id, DoeRelation::Prefers, &band, 1.0);
    rows.attr(id, "home_district", a.home.district);
    rows.attr(id, "home_borough", a.home.borough.to_string());
    rows.attr(id, "lat", a.home.lat);
    rows.attr(id, "lon", a.home.lon);
    if !a.statement.is_empty() {
        rows.attr(id, "applicant_statement", a.statement.as_str());
    }
    rows
}

/// The value of a `holds_certificate` edge; `active: false` once it lapses.
pub fn certificate_value(cert: &SeedCert, active: bool) -> Value {
    let mut value = json!({
        "cert_type": cert.cert_type,
        "issued_on": cert.issued_on.to_string(),
        "active": active,
    });
    if let Some(e) = cert.expires_on {
        value["expires_on"] = json!(e.to_string());
    }
    value
}

/// Declare a school's node (same label everywhere) and return its id.
fn school_node(rows: &mut RowSet, s: &SeedSchool) -> String {
    rows.node(DoeNodeKind::School, &s.id, &s.school.name);
    s.id.clone()
}
