//! `gale_store::IngestValidator` implementation for [`DoeSchema`].

use std::str::FromStr;

use chrono::NaiveDate;
use gale_store::{AttrKey, ExternalId, IngestValidator, NodeKind, Relation};
use serde_json::Value;

use crate::applicant::{ClearanceStatus, Language};
use crate::credentials::{LicenseArea, Subject};
use crate::data::{Borough, CertificateArea, SchoolBand};
use crate::employer::{InstructionalSetting, SchoolType};
use crate::grade::GradeSpan;
use crate::ids::{CertificateCode, DistrictNumber, SchoolDbn};

use super::{DoeAttrKey, DoeNodeKind, DoeRelation};

/// NYC DOE schema validator for `gale-store` JSONL ingest (`--schema doe`).
#[derive(Debug, Default, Clone, Copy)]
pub struct DoeSchema;

impl IngestValidator for DoeSchema {
    fn validate_node(&self, kind: &NodeKind, _external_id: &ExternalId) -> Result<(), String> {
        kind.as_str().parse::<DoeNodeKind>().map_err(|bad| {
            let allowed = DoeNodeKind::ALL
                .iter()
                .map(|k| k.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("DOE schema: unknown node kind `{bad}` (allowed: {allowed})")
        })?;
        Ok(())
    }

    fn validate_edge(
        &self,
        src_kind: &NodeKind,
        rel: &Relation,
        dst_kind: &NodeKind,
    ) -> Result<(), String> {
        let src = src_kind
            .as_str()
            .parse::<DoeNodeKind>()
            .map_err(|bad| format!("DOE schema: unknown src node kind `{bad}`"))?;
        let dst = dst_kind
            .as_str()
            .parse::<DoeNodeKind>()
            .map_err(|bad| format!("DOE schema: unknown dst node kind `{bad}`"))?;
        let doe_rel = rel
            .as_str()
            .parse::<DoeRelation>()
            .map_err(|bad| format!("DOE schema: unknown relation `{bad}`"))?;

        if !doe_rel.allows_endpoints(src, dst) {
            return Err(format!(
                "DOE schema: relation `{doe_rel}` is not allowed from `{src}` to `{dst}`"
            ));
        }
        Ok(())
    }

    fn validate_attr(
        &self,
        node_kind: &NodeKind,
        key: &AttrKey,
        value: Option<&Value>,
    ) -> Result<(), String> {
        let kind = node_kind
            .as_str()
            .parse::<DoeNodeKind>()
            .map_err(|bad| format!("DOE schema: unknown node kind `{bad}`"))?;
        let attr_key = key
            .as_str()
            .parse::<DoeAttrKey>()
            .map_err(|bad| format!("DOE schema: unknown attribute key `{bad}`"))?;

        if !attr_key.allows_node_kind(kind) {
            return Err(format!(
                "DOE schema: attribute `{}` is not allowed on node kind `{kind}`",
                key.as_str()
            ));
        }

        if let Some(val) = value {
            validate_attr_value(kind, attr_key, val)?;
        }
        Ok(())
    }
}

fn validate_attr_value(kind: DoeNodeKind, key: DoeAttrKey, value: &Value) -> Result<(), String> {
    match key {
        DoeAttrKey::Status => {
            let tag = value
                .as_str()
                .or_else(|| value.get("kind").and_then(Value::as_str));
            match tag {
                Some("new_hire" | "current_doe" | "excessed_atr" | "returning") => Ok(()),
                _ => Err(
                    "DOE schema: `status` must be `new_hire`, `current_doe`, `excessed_atr`, or `returning`".to_string(),
                ),
            }
        }
        DoeAttrKey::Clearance => require_parsed::<ClearanceStatus>(value, "clearance"),
        DoeAttrKey::YearsExperience
        | DoeAttrKey::SeniorityYears
        | DoeAttrKey::MaxCommuteMinutes
        | DoeAttrKey::Seats
        | DoeAttrKey::Enrolment => {
            if value.as_u64().is_some() {
                Ok(())
            } else {
                Err(format!(
                    "DOE schema: `{key:?}` must be a non-negative integer"
                ))
            }
        }
        DoeAttrKey::Tenured
        | DoeAttrKey::PrincipalRelease
        | DoeAttrKey::Seeking
        | DoeAttrKey::OpenMarket
        | DoeAttrKey::HardToStaff
        | DoeAttrKey::ShortageArea => {
            if value.is_boolean() {
                Ok(())
            } else {
                Err(format!("DOE schema: `{key:?}` must be a boolean"))
            }
        }
        DoeAttrKey::ResignedOn
        | DoeAttrKey::PostingStart
        | DoeAttrKey::PostingEnd
        | DoeAttrKey::OpenMarketStart
        | DoeAttrKey::OpenMarketEnd => require_date(value),
        DoeAttrKey::Statement => {
            if value.is_string() || value.is_object() {
                Ok(())
            } else {
                Err("DOE schema: `statement` must be a string or object".to_string())
            }
        }
        DoeAttrKey::Dbn => {
            let s = value
                .as_str()
                .ok_or_else(|| "DOE schema: `dbn` must be a string".to_string())?;
            SchoolDbn::new(s)
                .map(|_| ())
                .map_err(|e| format!("DOE schema: {e}"))
        }
        DoeAttrKey::District | DoeAttrKey::Number | DoeAttrKey::HomeDistrict => {
            let raw = value
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .ok_or_else(|| {
                    "DOE schema: district must be a valid district integer".to_string()
                })?;
            DistrictNumber::new(raw)
                .map(|_| ())
                .map_err(|e| format!("DOE schema: {e}"))
        }
        DoeAttrKey::Borough | DoeAttrKey::HomeBorough => {
            require_parsed::<Borough>(value, "borough")
        }
        DoeAttrKey::NeedIndex => require_number_in(value, "need_index", 0.0, 1.0),
        DoeAttrKey::Lat => require_number_in(value, "lat", -90.0, 90.0),
        DoeAttrKey::Lon => require_number_in(value, "lon", -180.0, 180.0),
        DoeAttrKey::GradeBand => require_parsed::<SchoolBand>(value, "grade_band"),
        DoeAttrKey::SchoolType => require_parsed::<SchoolType>(value, "school_type"),
        DoeAttrKey::ShortageAreas => {
            let arr = value
                .as_array()
                .ok_or_else(|| "DOE schema: `shortage_areas` must be an array".to_string())?;
            for item in arr {
                require_parsed::<LicenseArea>(item, "shortage_areas item")?;
            }
            Ok(())
        }
        DoeAttrKey::LicenseArea => require_parsed::<LicenseArea>(value, "license_area"),
        DoeAttrKey::Setting => require_parsed::<InstructionalSetting>(value, "setting"),
        DoeAttrKey::Subject => require_parsed::<Subject>(value, "subject"),
        DoeAttrKey::GradeSpan => {
            let s = value
                .as_str()
                .ok_or_else(|| "DOE schema: `grade_span` must be a string".to_string())?;
            s.parse::<GradeSpan>()
                .map(|_| ())
                .map_err(|e| format!("DOE schema: {e}"))
        }
        DoeAttrKey::BilingualLanguage => require_parsed::<Language>(value, "bilingual_language"),
        DoeAttrKey::Description
        | DoeAttrKey::IsoCode
        | DoeAttrKey::ApplicantStatement
        | DoeAttrKey::SchoolNeed
        | DoeAttrKey::VacancyDescription => {
            if value.as_str().is_some_and(|s| !s.trim().is_empty()) {
                Ok(())
            } else {
                Err("DOE schema: expected a non-empty string".to_string())
            }
        }
        DoeAttrKey::Code => {
            let s = value
                .as_str()
                .ok_or_else(|| "DOE schema: `code` must be a string".to_string())?;
            match kind {
                DoeNodeKind::Borough => s
                    .parse::<Borough>()
                    .map(|_| ())
                    .map_err(|bad| format!("DOE schema: invalid borough code `{bad}`")),
                _ => CertificateCode::new(s)
                    .map(|_| ())
                    .map_err(|e| format!("DOE schema: {e}")),
            }
        }
        DoeAttrKey::Area => require_parsed::<CertificateArea>(value, "area"),
        DoeAttrKey::Kind => match value.as_str() {
            Some("bilingual" | "gifted" | "subject_content" | "grade_level" | "other") => Ok(()),
            _ => Err(
                "DOE schema: extension `kind` must be `bilingual`, `gifted`, `subject_content`, `grade_level`, or `other`"
                    .to_string(),
            ),
        },
    }
}

fn require_parsed<T>(value: &Value, field: &str) -> Result<(), String>
where
    T: FromStr<Err = String>,
{
    let s = value
        .as_str()
        .ok_or_else(|| format!("DOE schema: `{field}` must be a string"))?;
    s.parse::<T>()
        .map(|_| ())
        .map_err(|bad| format!("DOE schema: invalid value `{bad}` for `{field}`"))
}

fn require_number_in(value: &Value, field: &str, min: f64, max: f64) -> Result<(), String> {
    match value.as_f64() {
        Some(n) if (min..=max).contains(&n) => Ok(()),
        _ => Err(format!(
            "DOE schema: `{field}` must be a number in {min}..={max}"
        )),
    }
}

fn require_date(value: &Value) -> Result<(), String> {
    let s = value
        .as_str()
        .ok_or_else(|| "DOE schema: expected a YYYY-MM-DD date string".to_string())?;
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(|_| ())
        .map_err(|_| format!("DOE schema: invalid date `{s}` (expected YYYY-MM-DD)"))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use gale_store::{ingest_reader_with_validator, Database, IngestOptions, StoreError};

    use super::*;

    fn temp_db() -> (Database, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("gale.db")).unwrap();
        (db, dir)
    }

    #[test]
    fn valid_doe_jsonl_feed_ingests_cleanly_under_doe_schema() {
        let (mut db, _dir) = temp_db();
        let feed = r#"
{"type": "node", "kind": "borough", "external_id": "boro-x", "label": "Bronx"}
{"type": "node", "kind": "district", "external_id": "d10", "label": "District 10"}
{"type": "node", "kind": "school", "external_id": "10X440", "label": "DeWitt Clinton High School"}
{"type": "node", "kind": "license_area", "external_id": "lic-swd-7-12", "label": "SWD 7-12"}
{"type": "node", "kind": "certificate", "external_id": "cert-0086", "label": "Students with Disabilities (grades 7-12)"}
{"type": "node", "kind": "extension", "external_id": "ext-7093", "label": "Bilingual Education Extension"}
{"type": "node", "kind": "language", "external_id": "lang-es", "label": "Spanish"}
{"type": "node", "kind": "vacancy", "external_id": "vac-10x440-ict", "label": "Math 7-12 ICT"}
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}

{"type": "edge", "src": "10X440", "rel": "located_in", "dst": "d10"}
{"type": "edge", "src": "10X440", "rel": "has_vacancy", "dst": "vac-10x440-ict"}
{"type": "edge", "src": "vac-10x440-ict", "rel": "requires_license", "dst": "lic-swd-7-12"}
{"type": "edge", "src": "vac-10x440-ict", "rel": "prefers", "dst": "ext-7093", "weight": 0.9}
{"type": "edge", "src": "alice", "rel": "holds_certificate", "dst": "cert-0086", "value": {"cert_type": "initial", "issued_on": "2024-09-01", "expires_on": "2029-08-31"}}
{"type": "edge", "src": "alice", "rel": "holds_extension", "dst": "ext-7093"}
{"type": "edge", "src": "alice", "rel": "speaks", "dst": "lang-es"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "boro-x", "weight": 0.8}

{"type": "attr", "node": "alice", "key": "status", "value": "new_hire"}
{"type": "attr", "node": "alice", "key": "clearance", "value": "cleared"}
{"type": "attr", "node": "10X440", "key": "dbn", "value": "10X440"}
{"type": "attr", "node": "10X440", "key": "hard_to_staff", "value": true}
{"type": "attr", "node": "vac-10x440-ict", "key": "setting", "value": "ict"}
{"type": "attr", "node": "vac-10x440-ict", "key": "seats", "value": 2}
"#;

        let opts = IngestOptions::new("doe-test", Utc::now());
        let report =
            ingest_reader_with_validator(&mut db, feed.as_bytes(), &opts, &DoeSchema).unwrap();
        assert!(report.changed);
        assert_eq!(report.nodes_created, 9);
        assert_eq!(report.edges_created, 8);
        assert_eq!(report.attrs_created, 6);
    }

    #[test]
    fn seeded_text_traits_and_location_features_pass_the_doe_schema() {
        let (mut db, _dir) = temp_db();
        // Alice lives in District 10 and writes a statement; P.S. 11 states its
        // need and where it is; its math vacancy carries a description.
        let feed = r#"
{"type": "node", "kind": "applicant", "external_id": "alice"}
{"type": "node", "kind": "school", "external_id": "02M011"}
{"type": "node", "kind": "vacancy", "external_id": "vac-02m011-math"}
{"type": "attr", "node": "alice", "key": "applicant_statement", "value": "I teach algebra through puzzles."}
{"type": "attr", "node": "alice", "key": "home_district", "value": 10}
{"type": "attr", "node": "alice", "key": "home_borough", "value": "X"}
{"type": "attr", "node": "alice", "key": "lat", "value": 40.87}
{"type": "attr", "node": "alice", "key": "lon", "value": -73.89}
{"type": "attr", "node": "02M011", "key": "school_need", "value": "We need a math teacher."}
{"type": "attr", "node": "02M011", "key": "enrolment", "value": 612}
{"type": "attr", "node": "02M011", "key": "need_index", "value": 0.42}
{"type": "attr", "node": "vac-02m011-math", "key": "vacancy_description", "value": "Grade 7 math."}
"#;
        let opts = IngestOptions::new("doe-test", Utc::now());
        let report =
            ingest_reader_with_validator(&mut db, feed.as_bytes(), &opts, &DoeSchema).unwrap();
        assert_eq!(report.attrs_created, 9);

        // A need index above 1 and a school with a home district are both rejected.
        let bad_need = r#"
{"type": "node", "kind": "school", "external_id": "02M012"}
{"type": "attr", "node": "02M012", "key": "need_index", "value": 1.4}
"#;
        let err = ingest_reader_with_validator(&mut db, bad_need.as_bytes(), &opts, &DoeSchema)
            .unwrap_err();
        assert!(matches!(err, StoreError::IngestLine { line: 3, .. }));

        let home_on_school =
            r#"{"type": "attr", "node": "02M011", "key": "home_district", "value": 2}"#;
        let err =
            ingest_reader_with_validator(&mut db, home_on_school.as_bytes(), &opts, &DoeSchema)
                .unwrap_err();
        assert!(matches!(err, StoreError::IngestLine { line: 1, .. }));
    }

    #[test]
    fn doe_schema_rejects_unknown_kinds_bad_endpoint_pairs_and_invalid_attrs_and_rolls_back() {
        let (mut db, _dir) = temp_db();
        let opts = IngestOptions::new("doe-test", Utc::now());

        // 1. Unknown node kind fails on line 1.
        let bad_kind = r#"{"type": "node", "kind": "employer", "external_id": "ps-11"}"#;
        let err = ingest_reader_with_validator(&mut db, bad_kind.as_bytes(), &opts, &DoeSchema)
            .unwrap_err();
        assert!(matches!(err, StoreError::IngestLine { line: 1, .. }));

        // 2. Wrong endpoint kinds for a valid relation (`school --holds_certificate--> certificate`)
        //    fails and rolls back earlier lines in the batch.
        let bad_edge = r#"
{"type": "node", "kind": "school", "external_id": "01M015"}
{"type": "node", "kind": "certificate", "external_id": "cert-5130"}
{"type": "edge", "src": "01M015", "rel": "holds_certificate", "dst": "cert-5130"}
"#;
        let err = ingest_reader_with_validator(&mut db, bad_edge.as_bytes(), &opts, &DoeSchema)
            .unwrap_err();
        assert!(matches!(err, StoreError::IngestLine { line: 4, .. }));
        assert!(
            gale_store::Node::by_external_id(&ExternalId::new("01M015").unwrap(), &db)
                .unwrap()
                .is_none()
        );

        // 3. Invalid attribute value (`clearance: "mostly_ok"`) fails cleanly.
        let bad_attr = r#"
{"type": "node", "kind": "applicant", "external_id": "bob"}
{"type": "attr", "node": "bob", "key": "clearance", "value": "mostly_ok"}
"#;
        let err = ingest_reader_with_validator(&mut db, bad_attr.as_bytes(), &opts, &DoeSchema)
            .unwrap_err();
        assert!(matches!(err, StoreError::IngestLine { line: 3, .. }));
    }
}
