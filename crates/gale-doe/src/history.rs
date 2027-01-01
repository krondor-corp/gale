//! What gaps in NYC DOE hiring history mean for fitting preferences.
//!
//! The store counts events per kind (`gale_store::HistCoverage`); this module
//! says what a missing kind rules out, so `gale history check` can warn that,
//! say, no `offer` events means no offer-based fit.

use gale_store::{HistCoverage, HistKind};
use serde::Serialize;

/// A kind with no events, and what its absence rules out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryGap {
    pub kind: HistKind,
    pub means: &'static str,
}

/// Every kind `coverage` has no events for, in lifecycle order.
pub fn gaps(coverage: &HistCoverage) -> Vec<HistoryGap> {
    coverage
        .missing()
        .map(|kind| HistoryGap {
            kind,
            means: missing_means(kind),
        })
        .collect()
}

/// What having no events of `kind` rules out.
pub fn missing_means(kind: HistKind) -> &'static str {
    match kind {
        HistKind::VacancyOpen => {
            "no vacancy openings: choice sets (which vacancies were open when a teacher applied) cannot be rebuilt"
        }
        HistKind::VacancyClose => {
            "no vacancy closings: vacancies count as open until filled, and time to fill cannot be measured"
        }
        HistKind::Application => {
            "no applications: teachers' choices are unobserved, so no application-based (teacher-side) fit"
        }
        HistKind::Offer => {
            "no offers: schools' choices among applicants are unobserved, so no offer-based (school-side) fit"
        }
        HistKind::OfferResponse => {
            "no offer responses: accepts and declines are unobserved, so no fit of teachers' responses to offers"
        }
        HistKind::Hire => {
            "no hires: realized matches are unknown, so matchings cannot be back-tested against outcomes"
        }
        HistKind::Transfer => {
            "no transfers: moves between schools are unobserved, so no transfer-based fit"
        }
        HistKind::Exit => "no exits: attrition is unobserved, so no retention fit",
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use chrono::{TimeZone, Utc};
    use gale_store::{
        ingest_history_reader, ingest_reader, Database, HistoryIngestOptions, IngestOptions,
    };

    use super::*;

    #[test]
    fn alices_application_alone_leaves_a_gap_for_every_other_kind() {
        // Alice applies to P.S. 15, and that is all the history there is.
        let mut db = Database::open_in_memory().unwrap();
        let at = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap();
        let nodes = r#"
{"type": "node", "kind": "applicant", "external_id": "t-00412", "label": "Alice Rivera"}
{"type": "node", "kind": "school", "external_id": "01M015", "label": "P.S. 15"}
"#;
        ingest_reader(&mut db, Cursor::new(nodes), &IngestOptions::new("seed", at)).unwrap();
        let events = r#"{"external_id":"ev-2","kind":"application","at":"2024-03-09T00:00:00Z","teacher":"t-00412","school":"01M015"}"#;
        ingest_history_reader(
            &mut db,
            Cursor::new(events),
            &HistoryIngestOptions::new("doe:apps.jsonl", at),
        )
        .unwrap();

        let gaps = gaps(&HistCoverage::read(&db).unwrap());

        // Seven kinds are missing; applications are not.
        assert_eq!(gaps.len(), 7);
        assert!(gaps.iter().all(|g| g.kind != HistKind::Application));

        // The missing offers say there is no offer-based fit.
        let offers = gaps.iter().find(|g| g.kind == HistKind::Offer).unwrap();
        assert!(offers.means.contains("no offer-based"));
    }
}
