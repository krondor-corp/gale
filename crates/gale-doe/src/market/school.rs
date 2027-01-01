//! Reading typed [`MarketSchool`]s and [`MarketVacancy`]s out of school and
//! vacancy nodes.

use std::collections::HashMap;

use chrono::NaiveDate;
use gale_store::{Node, NodeId, SnapshotIndex};

use super::applicant::district;
use super::{dbn_of, vocab, Issues, MarketSchool, MarketVacancy, NodeRef, Reader};
use crate::applicant::Language;
use crate::credentials::{LicenseArea, Subject, BILINGUAL_EXTENSION_CODE, GIFTED_EXTENSION_CODE};
use crate::data::{Borough, SchoolBand};
use crate::employer::{DateWindow, InstructionalSetting, SchoolProfile, SchoolType, Vacancy};
use crate::grade::GradeSpan;
use crate::ids::{CertificateCode, VacancyId};
use crate::preferences::{SchoolPreference, WeightedTrait};

pub(super) fn school(
    index: &SnapshotIndex<'_>,
    node: &Node,
    issues: &mut Issues,
) -> Option<MarketSchool> {
    let r = Reader::new(index, node);
    let Some(dbn) = dbn_of(index, node) else {
        issues.push(node, "left out: no DBN (`dbn` attribute or `sch:<dbn>` id)");
        return None;
    };
    let located = index.outgoing(node.id, "located_in");
    let borough = r
        .parse::<Borough>("borough", issues)
        .or_else(|| {
            located
                .iter()
                .filter(|(_, n)| n.kind.as_str() == "borough")
                .find_map(|(_, n)| vocab(index, n, "code"))
        })
        .unwrap_or_else(|| dbn.borough());
    let district_number = r
        .district("district", issues)
        .or_else(|| {
            located
                .iter()
                .filter(|(_, n)| n.kind.as_str() == "district")
                .find_map(|(_, n)| district(index, n))
        })
        .unwrap_or_else(|| dbn.district());
    let band = r.parse::<SchoolBand>("grade_band", issues).or_else(|| {
        index
            .outgoing(node.id, "serves_grade_band")
            .into_iter()
            .find_map(|(_, n)| vocab(index, n, "band"))
    });
    let Some(band) = band else {
        issues.push(node, "left out: no grade band");
        return None;
    };
    let school_type = r
        .parse::<SchoolType>("school_type", issues)
        .or_else(|| {
            index
                .outgoing(node.id, "has_school_type")
                .into_iter()
                .find_map(|(_, n)| vocab(index, n, "school_type"))
        })
        .unwrap_or(if district_number.is_district_75() {
            SchoolType::District75
        } else {
            SchoolType::Traditional
        });
    let mut shortage_areas: Vec<LicenseArea> = index
        .outgoing(node.id, "has_shortage_area")
        .into_iter()
        .filter_map(|(_, n)| vocab(index, n, "area"))
        .collect();
    let listed: Vec<String> = r.get("shortage_areas", issues).unwrap_or_default();
    shortage_areas.extend(listed.iter().filter_map(|s| s.parse::<LicenseArea>().ok()));
    shortage_areas.sort();
    shortage_areas.dedup();

    let profile = SchoolProfile {
        dbn,
        name: node.label.clone(),
        district: district_number,
        borough,
        band,
        school_type,
        hard_to_staff: r.get("hard_to_staff", issues).unwrap_or(false),
        shortage_areas,
    };
    Some(MarketSchool {
        node: NodeRef::of(node),
        profile,
        location: r.location(issues),
        enrolment: r.get("enrolment", issues),
        need_index: r.get("need_index", issues),
    })
}

pub(super) fn vacancy(
    index: &SnapshotIndex<'_>,
    node: &Node,
    schools: &[MarketSchool],
    school_at: &HashMap<NodeId, usize>,
    issues: &mut Issues,
) -> Option<MarketVacancy> {
    let r = Reader::new(index, node);
    let poster = index
        .incoming(node.id, "has_vacancy")
        .into_iter()
        .find_map(|(_, s)| school_at.get(&s.id).copied());
    let Some(school) = poster else {
        return left_out(issues, node, "no school in the market `has_vacancy` it");
    };
    let Ok(id) = VacancyId::new(node.external_id.as_str()) else {
        return left_out(issues, node, "invalid vacancy id");
    };
    let license = r.parse::<LicenseArea>("license_area", issues).or_else(|| {
        index
            .outgoing(node.id, "requires_license")
            .into_iter()
            .find_map(|(_, n)| vocab(index, n, "area"))
    });
    let Some(license) = license else {
        return left_out(issues, node, "no license area");
    };
    let subject = r.parse::<Subject>("subject", issues).or_else(|| {
        index
            .outgoing(node.id, "for_subject")
            .into_iter()
            .find_map(|(_, n)| vocab(index, n, "subject"))
    });
    let Some(subject) = subject else {
        return left_out(issues, node, "no subject");
    };
    let Some(grades) = r.parse::<GradeSpan>("grade_span", issues) else {
        return left_out(issues, node, "no grade span");
    };
    let window = |start: &str, end: &str, issues: &mut Issues| -> Option<DateWindow> {
        let s: NaiveDate = r.parse(start, issues)?;
        let e: NaiveDate = r.parse(end, issues)?;
        DateWindow::new(s, e).ok()
    };
    let Some(posting) = window("posting_start", "posting_end", issues) else {
        return left_out(issues, node, "no posting window");
    };

    let seats: u16 = r.get("seats", issues).unwrap_or(1);
    let mut v = Vacancy::new(
        id,
        schools[school].profile.dbn.clone(),
        license,
        subject,
        grades,
        seats,
        posting,
    )
    .with_setting(
        r.parse::<InstructionalSetting>("setting", issues)
            .unwrap_or(InstructionalSetting::GeneralEd),
    );
    let bilingual = r
        .parse::<Language>("bilingual_language", issues)
        .or_else(|| {
            let needs_ext = index
                .outgoing(node.id, "requires_extension")
                .into_iter()
                .any(|(_, n)| {
                    vocab::<CertificateCode>(index, n, "code")
                        .is_some_and(|c| c.as_str() == BILINGUAL_EXTENSION_CODE)
                });
            needs_ext
                .then(|| {
                    index
                        .outgoing(node.id, "requires_language")
                        .into_iter()
                        .find_map(|(_, n)| vocab(index, n, "iso_code"))
                })
                .flatten()
        });
    if let Some(lang) = bilingual {
        v = v.with_bilingual(lang);
    }
    if let Some(w) = window("open_market_start", "open_market_end", issues) {
        v = v.with_open_market_window(w);
    }
    let description = r
        .get::<String>("vacancy_description", issues)
        .or_else(|| r.get("description", issues));
    if let Some(text) = description {
        v = v.with_description(text);
    }

    // Stated preferences: the vacancy's own `prefers` edges, then its school's.
    let school_node = schools[school].node.id;
    for owner in [node.id, school_node] {
        for (edge, target) in index.outgoing(owner, "prefers") {
            let Some(pref) = school_preference(index, target) else {
                continue;
            };
            match WeightedTrait::new(pref, edge.weight.unwrap_or(1.0)) {
                Ok(w) => v = v.with_preferred_trait(w),
                Err(e) => issues.push(node, format!("ignored preference: {e}")),
            }
        }
    }

    Some(MarketVacancy {
        node: NodeRef::of(node),
        vacancy: v,
        school,
    })
}

/// The typed preference a school's or vacancy's `prefers` edge to `target`
/// stands for; `None` for targets with no typed preference (a subject or a
/// certificate).
fn school_preference(index: &SnapshotIndex<'_>, target: &Node) -> Option<SchoolPreference> {
    Some(match target.kind.as_str() {
        "extension" => {
            let code = vocab::<CertificateCode>(index, target, "code")?;
            match code.as_str() {
                BILINGUAL_EXTENSION_CODE => SchoolPreference::BilingualExtension { language: None },
                GIFTED_EXTENSION_CODE => SchoolPreference::GiftedExtension,
                _ => return None,
            }
        }
        "license_area" => SchoolPreference::ShortageArea {
            area: vocab(index, target, "area")?,
        },
        "language" => SchoolPreference::LanguageFluency {
            language: vocab(index, target, "iso_code")?,
        },
        "grade_band" => SchoolPreference::GradeBandExperience {
            band: vocab(index, target, "band")?,
            min_years: None,
        },
        _ => return None,
    })
}

/// Report `node` as left out of the market.
fn left_out<T>(issues: &mut Issues, node: &Node, why: &str) -> Option<T> {
    issues.push(node, format!("left out: {why}"));
    None
}
