//! Reading a typed [`MarketApplicant`] out of an applicant node.

use chrono::NaiveDate;
use gale_store::{Edge, Node, SnapshotIndex};
use serde::Deserialize;

use super::{vocab, Issues, MarketApplicant, NodeRef, Reader};
use crate::applicant::{Applicant, ApplicantStatus, ClearanceStatus, Language, Seniority};
use crate::credentials::{
    Certificate, CertificateType, DoeLicense, Extension, ExtensionKind, LicenseArea, TenureArea,
};
use crate::data::{Borough, SchoolBand};
use crate::employer::SchoolType;
use crate::ids::{ApplicantId, CertificateCode, DistrictNumber};
use crate::preferences::{ApplicantPreference, WeightedTrait};
use crate::StatementKind;

/// The `value` payload of a `holds_certificate` or `holds_extension` edge.
#[derive(Debug, Default, Deserialize)]
struct CredentialValue {
    cert_type: Option<CertificateType>,
    issued_on: Option<NaiveDate>,
    expires_on: Option<NaiveDate>,
    active: Option<bool>,
    language: Option<Language>,
}

/// The `value` payload of a `holds_license` edge.
#[derive(Debug, Default, Deserialize)]
struct LicenseValue {
    appointed: Option<bool>,
    appointed_on: Option<NaiveDate>,
}

/// A credential with no `issued_on` is never valid.
const NEVER: NaiveDate = NaiveDate::MAX;

pub(super) fn applicant(
    index: &SnapshotIndex<'_>,
    node: &Node,
    issues: &mut Issues,
) -> Option<MarketApplicant> {
    let r = Reader::new(index, node);
    let id = match ApplicantId::new(node.external_id.as_str()) {
        Ok(id) => id,
        Err(e) => {
            issues.push(node, format!("left out: {e}"));
            return None;
        }
    };
    // An applicant who is not looking (hired, withdrawn, resigned) is not in
    // the market; one who never said is.
    if r.get::<bool>("seeking", issues) == Some(false) {
        return None;
    }
    let status: ApplicantStatus = r.get("status", issues).unwrap_or(ApplicantStatus::NewHire);
    let clearance = r
        .parse::<ClearanceStatus>("clearance", issues)
        .unwrap_or(ClearanceStatus::NotStarted);
    let mut a = Applicant::new(id, node.label.clone(), status, clearance);

    for (edge, cert) in index.outgoing(node.id, "holds_certificate") {
        let Some(code) = vocab::<CertificateCode>(index, cert, "code") else {
            issues.push(node, format!("ignored certificate {}", cert.external_id));
            continue;
        };
        let v: CredentialValue = payload(edge, node, issues);
        let c = Certificate::new(
            code,
            cert.label.clone(),
            v.cert_type.unwrap_or(CertificateType::Initial),
            v.issued_on.unwrap_or(NEVER),
            v.expires_on,
        )
        .with_active(v.active.unwrap_or(true));
        a = a.with_certificate(c);
    }

    for (edge, ext) in index.outgoing(node.id, "holds_extension") {
        let Some(code) = vocab::<CertificateCode>(index, ext, "code") else {
            issues.push(node, format!("ignored extension {}", ext.external_id));
            continue;
        };
        let kind = index
            .attr(ext.id, "kind")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or(ExtensionKind::Other);
        let v: CredentialValue = payload(edge, node, issues);
        let mut e = Extension::new(
            code,
            kind,
            ext.label.clone(),
            v.issued_on.unwrap_or(NEVER),
            v.expires_on,
        )
        .with_active(v.active.unwrap_or(true));
        if let Some(lang) = v.language {
            e = e.with_language(lang);
        }
        a = a.with_extension(e);
    }

    for (edge, lic) in index.outgoing(node.id, "holds_license") {
        let Some(area) = vocab::<LicenseArea>(index, lic, "area") else {
            issues.push(node, format!("ignored license {}", lic.external_id));
            continue;
        };
        let v: LicenseValue = payload(edge, node, issues);
        a = a.with_license(DoeLicense {
            area,
            appointed: v.appointed.unwrap_or(false),
            appointed_on: v.appointed_on,
        });
    }

    for (_, lang) in index.outgoing(node.id, "speaks") {
        match vocab::<Language>(index, lang, "iso_code") {
            Some(l) => a = a.with_language(l),
            None => issues.push(node, format!("ignored language {}", lang.external_id)),
        }
    }

    let mut boroughs = Vec::new();
    let mut districts = Vec::new();
    for (_, place) in index.outgoing(node.id, "willing_in") {
        match place.kind.as_str() {
            "borough" => boroughs.extend(vocab::<Borough>(index, place, "code")),
            "district" => districts.extend(district(index, place)),
            _ => {}
        }
    }
    a = a
        .with_willing_boroughs(boroughs)
        .with_willing_districts(districts);

    let years: u16 = r.get("years_experience", issues).unwrap_or(0);
    let bands: Vec<SchoolBand> = index
        .outgoing(node.id, "experienced_in")
        .into_iter()
        .filter(|(_, n)| n.kind.as_str() == "grade_band")
        .filter_map(|(_, n)| vocab(index, n, "band"))
        .collect();
    a = a.with_experience(years, bands);

    let tenure = index
        .outgoing(node.id, "in_tenure_area")
        .into_iter()
        .find_map(|(_, n)| vocab::<LicenseArea>(index, n, "area"));
    let seniority_area = tenure.or_else(|| a.licenses.first().map(|l| l.area));
    if let (Some(years), Some(area)) = (r.get::<u16>("seniority_years", issues), seniority_area) {
        a.seniority = Some(Seniority {
            license_area: area,
            years_of_service: years,
            service_start_date: None,
        });
    }
    a.tenure_area = tenure.map(TenureArea);
    a.tenured = r.get("tenured", issues).unwrap_or(false);

    for (edge, target) in index.outgoing(node.id, "prefers") {
        let Some(pref) = applicant_preference(index, target) else {
            continue;
        };
        match WeightedTrait::new(pref, edge.weight.unwrap_or(1.0)) {
            Ok(w) => a = a.with_preference(w),
            Err(e) => issues.push(node, format!("ignored preference: {e}")),
        }
    }
    if let Some(minutes) = r.get::<u16>("max_commute_minutes", issues) {
        let pref = ApplicantPreference::MaxCommuteMinutes { minutes };
        a = a.with_preference(WeightedTrait::new(pref, 1.0).expect("1.0 is a valid weight"));
    }

    if let Some(text) = r.get::<String>("applicant_statement", issues) {
        a = a.with_statement(StatementKind::Other, text);
    }

    Some(MarketApplicant {
        node: NodeRef::of(node),
        applicant: a,
        home: r.location(issues),
        home_borough: r.parse("home_borough", issues),
        home_district: r.district("home_district", issues),
        employed_at: index
            .outgoing(node.id, "employed_at")
            .first()
            .map(|(_, s)| s.external_id.clone()),
    })
}

/// The typed preference an applicant's `prefers` edge to `target` stands for;
/// `None` for targets with no typed preference (such as a single school).
fn applicant_preference(index: &SnapshotIndex<'_>, target: &Node) -> Option<ApplicantPreference> {
    Some(match target.kind.as_str() {
        "borough" => ApplicantPreference::Borough {
            borough: vocab(index, target, "code")?,
        },
        "district" => ApplicantPreference::District {
            district: district(index, target)?,
        },
        "grade_band" => ApplicantPreference::GradeBand {
            band: vocab(index, target, "band")?,
        },
        "school_type" => ApplicantPreference::SchoolType {
            school_type: vocab::<SchoolType>(index, target, "school_type")?,
        },
        _ => return None,
    })
}

/// The district a `district` vocabulary node stands for.
pub(super) fn district(index: &SnapshotIndex<'_>, node: &Node) -> Option<DistrictNumber> {
    vocab::<u8>(index, node, "number").and_then(|n| DistrictNumber::new(n).ok())
}

/// An edge's JSON payload as `T`, defaulting (with an issue) when it does not parse.
fn payload<T: Default + serde::de::DeserializeOwned>(
    edge: &Edge,
    node: &Node,
    issues: &mut Issues,
) -> T {
    match &edge.value {
        None => T::default(),
        Some(v) => serde_json::from_value(v.clone()).unwrap_or_else(|e| {
            issues.push(node, format!("ignored `{}` payload {v}: {e}", edge.rel));
            T::default()
        }),
    }
}
