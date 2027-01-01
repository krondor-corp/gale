//! Integration tests for the public `gale_doe::data` API.

use gale_doe::data::{schools, titles, Borough, CertificateArea, SchoolBand};

#[test]
fn alice_matches_her_bilingual_math_certificates_to_bronx_high_schools() {
    // Alice holds NYSED Mathematics (grades 7-12) and a Bilingual Education Extension.
    let math_7_12 = titles()
        .iter()
        .find(|t| t.area == CertificateArea::Math && t.grade_span == "7-12")
        .expect("NYSED Mathematics 7-12 title is vendored");
    let bilingual_ext = titles()
        .iter()
        .find(|t| t.area == CertificateArea::BilingualExt)
        .expect("NYSED Bilingual Education Extension is vendored");

    assert_eq!(math_7_12.code, "5130");
    assert_eq!(bilingual_ext.code, "7093");

    // She looks for Bronx high schools in the vendored NYC DOE skeleton.
    let bronx_high_schools: Vec<_> = schools()
        .iter()
        .filter(|s| s.borough == Borough::Bronx && s.band == SchoolBand::High)
        .collect();

    assert!(
        bronx_high_schools.len() >= 50,
        "expected dozens of Bronx high schools, found {}",
        bronx_high_schools.len()
    );
}
