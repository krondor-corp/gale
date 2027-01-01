//! Shared vocabulary nodes: certificates, license areas, districts, boroughs,
//! languages, grade bands and subjects. Each helper declares the node (with
//! the same label in every file) and returns its external id.

use gale_doe::data::{titles, Borough, SchoolBand};
use gale_doe::{DoeNodeKind, Language, LicenseArea, Subject, BILINGUAL_EXTENSION_CODE};

use super::RowSet;
use crate::dist::Lang;

pub fn certificate(rows: &mut RowSet, code: &str) -> String {
    let id = format!("cert:{code}");
    let title = titles()
        .iter()
        .find(|t| t.code == code)
        .expect("certificate codes are checked against NYSED titles at load");
    rows.node(DoeNodeKind::Certificate, &id, &title.title);
    rows.attr(&id, "code", code);
    rows.attr(&id, "grade_span", title.grade_span.as_str());
    rows.attr(&id, "area", title.area.to_string());
    id
}

pub fn bilingual_extension(rows: &mut RowSet) -> String {
    let id = format!("ext:{BILINGUAL_EXTENSION_CODE}");
    rows.node(DoeNodeKind::Extension, &id, "Bilingual Education Extension");
    rows.attr(&id, "code", BILINGUAL_EXTENSION_CODE);
    rows.attr(&id, "kind", "bilingual");
    rows.attr(&id, "grade_span", "all");
    id
}

pub fn license(rows: &mut RowSet, license: LicenseArea) -> String {
    let id = format!("lic:{}", license.as_str());
    rows.node(DoeNodeKind::LicenseArea, &id, license.as_str());
    id
}

pub fn district(rows: &mut RowSet, number: u8) -> String {
    let id = format!("dist:{number:02}");
    rows.node(DoeNodeKind::District, &id, &format!("District {number}"));
    rows.attr(&id, "number", number);
    id
}

pub fn borough(rows: &mut RowSet, borough: Borough) -> String {
    let id = format!("boro:{borough}");
    rows.node(DoeNodeKind::Borough, &id, borough_name(borough));
    rows.attr(&id, "code", borough.to_string());
    id
}

pub fn language(rows: &mut RowSet, lang: Lang) -> String {
    let (iso, name) = match lang {
        Lang::Es => ("es", "Spanish"),
        Lang::Zh => ("zh", "Mandarin"),
    };
    let id = format!("lang:{iso}");
    rows.node(DoeNodeKind::Language, &id, name);
    rows.attr(&id, "iso_code", iso);
    id
}

pub fn grade_band(rows: &mut RowSet, band: SchoolBand) -> String {
    let id = format!("band:{band}");
    rows.node(DoeNodeKind::GradeBand, &id, &band.to_string());
    id
}

pub fn subject(rows: &mut RowSet, subject: Subject) -> String {
    let id = format!("subj:{}", subject.as_str());
    rows.node(DoeNodeKind::Subject, &id, subject.as_str());
    id
}

/// The `gale-doe` language a seeded language stands for.
pub fn doe_language(lang: Lang) -> Language {
    match lang {
        Lang::Es => Language::Spanish,
        Lang::Zh => Language::Mandarin,
    }
}

pub fn borough_name(borough: Borough) -> &'static str {
    match borough {
        Borough::Manhattan => "Manhattan",
        Borough::Bronx => "Bronx",
        Borough::Brooklyn => "Brooklyn",
        Borough::Queens => "Queens",
        Borough::StatenIsland => "Staten Island",
    }
}
