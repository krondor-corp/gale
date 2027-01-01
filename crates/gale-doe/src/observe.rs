//! Stored hiring history, read as of a fit, as `gale-sim` observation rows.
//!
//! The store reads (`HistEvent::list_known_at(t, R_t)`); this module gives
//! the events the NYC DOE meaning `gale-sim` needs, which is domain
//! knowledge: the hiring season an event counts towards, what an
//! `offer_response` outcome says, who initiated an exit (`payload.by`), how
//! many seats a vacancy posts (`payload.seats`), and which event a
//! correction replaces (`payload.supersedes`). `gale_sim::Observations`
//! then applies the leakage guard and the corrections, and builds the
//! choice sets.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Utc};
use gale_sim::{Built, Event, EventKind};
use gale_store::{ExternalId, HistEvent, HistKind};
use serde_json::Value;
use thiserror::Error;

use crate::history::{missing_means, HistoryGap};

/// Why a stored event has no `gale-sim` reading.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ObserveError {
    #[error("event `{0}` names no school")]
    NoSchool(ExternalId),

    #[error("offer response `{id}` has outcome {outcome:?}; expected `accepted` or `declined`")]
    UnknownResponse {
        id: ExternalId,
        outcome: Option<String>,
    },
}

/// Dense indices for the teachers and schools of a fit: `gale-sim` works on
/// `u32`s, which also cluster its standard errors. Indices are handed out in
/// the order nodes are first seen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roster {
    teachers: BTreeMap<ExternalId, u32>,
    schools: BTreeMap<ExternalId, u32>,
}

impl Roster {
    /* Getters */

    pub fn teacher(&self, id: &ExternalId) -> Option<u32> {
        self.teachers.get(id).copied()
    }

    pub fn school(&self, id: &ExternalId) -> Option<u32> {
        self.schools.get(id).copied()
    }

    /* Setters */

    /// The index of teacher `id`, handing out the next one if it is new.
    pub fn index_teacher(&mut self, id: &ExternalId) -> u32 {
        index(&mut self.teachers, id)
    }

    /// The index of school `id`, handing out the next one if it is new.
    pub fn index_school(&mut self, id: &ExternalId) -> u32 {
        index(&mut self.schools, id)
    }
}

fn index(ids: &mut BTreeMap<ExternalId, u32>, id: &ExternalId) -> u32 {
    let next = u32::try_from(ids.len()).expect("fewer than 2^32 nodes");
    *ids.entry(id.clone()).or_insert(next)
}

/// The hiring season `at` counts towards: the school year it staffs. NYC
/// hires in spring and summer for a September start, so a season runs from
/// September 1 to August 31 and is named for the year it ends; a mid-year
/// move (say in November 2024) folds into the next season (2025).
pub fn season_of(at: DateTime<Utc>) -> i32 {
    if at.month() >= 9 {
        at.year() + 1
    } else {
        at.year()
    }
}

/// The `gale-sim` rows of `events`, with teachers and schools indexed in
/// `roster`.
pub fn sim_events(events: &[HistEvent], roster: &mut Roster) -> Result<Vec<Event>, ObserveError> {
    events.iter().map(|e| sim_event(e, roster)).collect()
}

fn sim_event(e: &HistEvent, roster: &mut Roster) -> Result<Event, ObserveError> {
    let school = e
        .school
        .as_ref()
        .ok_or_else(|| ObserveError::NoSchool(e.external_id.clone()))?;
    let payload = |key: &str| e.payload.as_ref().and_then(|p| p.get(key));
    let accepted = match (e.kind, e.outcome.as_deref()) {
        (HistKind::OfferResponse, Some("accepted")) => Some(true),
        (HistKind::OfferResponse, Some("declined")) => Some(false),
        (HistKind::OfferResponse, _) => {
            return Err(ObserveError::UnknownResponse {
                id: e.external_id.clone(),
                outcome: e.outcome.clone(),
            })
        }
        _ => None,
    };
    Ok(Event {
        id: e.external_id.as_str().to_string(),
        kind: kind(e.kind),
        occurred_at: e.occurred_at.timestamp(),
        created_revision: u64::try_from(e.created_revision.as_i64()).unwrap_or(0),
        season: season_of(e.occurred_at),
        teacher: e.teacher.as_ref().map(|t| roster.index_teacher(t)),
        school: roster.index_school(school),
        vacancy: e.vacancy.clone(),
        accepted,
        by_school: e.kind == HistKind::Exit
            && payload("by").and_then(Value::as_str) == Some("school"),
        seats: payload("seats")
            .and_then(Value::as_u64)
            .and_then(|s| u32::try_from(s).ok()),
        supersedes: payload("supersedes")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

/// What an evidence that could not be built is missing, and what each
/// missing kind rules out; empty when it was built.
pub fn gaps_of(built: &Built) -> Vec<HistoryGap> {
    let Built::Missing { kinds, .. } = built else {
        return Vec::new();
    };
    kinds
        .iter()
        .map(|&k| {
            let kind = hist_kind(k);
            HistoryGap {
                kind,
                means: missing_means(kind),
            }
        })
        .collect()
}

fn kind(kind: HistKind) -> EventKind {
    match kind {
        HistKind::VacancyOpen => EventKind::VacancyOpen,
        HistKind::VacancyClose => EventKind::VacancyClose,
        HistKind::Application => EventKind::Application,
        HistKind::Offer => EventKind::Offer,
        HistKind::OfferResponse => EventKind::OfferResponse,
        HistKind::Hire => EventKind::Hire,
        HistKind::Transfer => EventKind::Transfer,
        HistKind::Exit => EventKind::Exit,
    }
}

fn hist_kind(kind: EventKind) -> HistKind {
    match kind {
        EventKind::VacancyOpen => HistKind::VacancyOpen,
        EventKind::VacancyClose => HistKind::VacancyClose,
        EventKind::Application => HistKind::Application,
        EventKind::Offer => HistKind::Offer,
        EventKind::OfferResponse => HistKind::OfferResponse,
        EventKind::Hire => HistKind::Hire,
        EventKind::Transfer => HistKind::Transfer,
        EventKind::Exit => HistKind::Exit,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use chrono::TimeZone;
    use gale_sim::{Alternative, Employment, Evidence, FeatureRow, Observations, Side};
    use gale_store::{
        ingest_history_reader, ingest_reader, Database, HistoryIngestOptions, IngestOptions,
        Revision,
    };

    use super::*;

    const NODES: &str = r#"
{"type": "node", "kind": "applicant", "external_id": "t-alice", "label": "Alice Rivera"}
{"type": "node", "kind": "applicant", "external_id": "t-bob", "label": "Bob Chen"}
{"type": "node", "kind": "school", "external_id": "01M011", "label": "P.S. 11"}
{"type": "node", "kind": "school", "external_id": "01M042", "label": "P.S. 42"}
"#;

    /// Nodes in revision 1, then each file of events in a revision of its
    /// own, learned on 1 June 2025.
    fn store_with(files: &[&str]) -> (Database, Vec<Revision>) {
        let mut db = Database::open_in_memory().unwrap();
        let learned = Utc.with_ymd_and_hms(2025, 6, 1, 0, 0, 0).unwrap();
        ingest_reader(
            &mut db,
            Cursor::new(NODES),
            &IngestOptions::new("seed", learned),
        )
        .unwrap();
        let revisions = files
            .iter()
            .map(|events| {
                ingest_history_reader(
                    &mut db,
                    Cursor::new(*events),
                    &HistoryIngestOptions::new("doe:history.jsonl", learned),
                )
                .unwrap()
                .revision
            })
            .collect();
        (db, revisions)
    }

    fn fit_at() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 6, 1, 0, 0, 0).unwrap()
    }

    #[test]
    fn a_november_move_folds_into_the_next_hiring_season() {
        let november = Utc.with_ymd_and_hms(2024, 11, 12, 0, 0, 0).unwrap();
        let spring = Utc.with_ymd_and_hms(2025, 4, 15, 0, 0, 0).unwrap();
        let august = Utc.with_ymd_and_hms(2025, 8, 31, 23, 0, 0).unwrap();

        assert_eq!(season_of(november), 2025);
        assert_eq!(season_of(spring), 2025);
        assert_eq!(season_of(august), 2025);
        assert_eq!(season_of(august + chrono::Duration::hours(2)), 2026);
    }

    #[test]
    fn alices_stored_offers_become_her_choice_among_offers_as_of_the_fit() {
        // Alice teaches at P.S. 11; P.S. 42 offers and she accepts. A later
        // file adds a back-dated decline she never sent: the fit as of the
        // first file's revision must not see it.
        let first = r#"
{"external_id":"ev-1","kind":"offer","at":"2025-04-01T00:00:00Z","teacher":"t-alice","school":"01M042","vacancy":"v-88"}
{"external_id":"ev-2","kind":"offer_response","at":"2025-04-15T00:00:00Z","teacher":"t-alice","school":"01M042","vacancy":"v-88","outcome":"accepted"}
"#;
        let second = r#"{"external_id":"ev-3","kind":"offer_response","at":"2025-04-10T00:00:00Z","teacher":"t-alice","school":"01M042","vacancy":"v-88","outcome":"declined"}"#;
        let (db, revisions) = store_with(&[first, second]);
        let as_of = revisions[0];

        let stored = HistEvent::list_known_at(fit_at(), as_of, &db).unwrap();
        let mut roster = Roster::default();
        let events = sim_events(&stored, &mut roster).unwrap();

        let alice = roster
            .teacher(&ExternalId::new("t-alice").unwrap())
            .unwrap();
        // P.S. 11 is in no event, only in her employment row.
        let ps_11 = roster.index_school(&ExternalId::new("01M011").unwrap());
        let ps_42 = roster.school(&ExternalId::new("01M042").unwrap()).unwrap();
        let row = |school, values: &[f64]| FeatureRow {
            side: Side::Teacher,
            teacher: alice,
            school,
            season: 2025,
            observed_at: fit_at().timestamp(),
            created_revision: 1,
            values: values.to_vec(),
        };
        let job = Employment {
            teacher: alice,
            school: ps_11,
            season: 2025,
            observed_at: fit_at().timestamp(),
            created_revision: 1,
        };
        let fit_revision = u64::try_from(as_of.as_i64()).unwrap();
        let obs = Observations::new(
            fit_at().timestamp(),
            fit_revision,
            events,
            vec![job],
            vec![row(ps_42, &[0.0]), row(ps_11, &[1.0])],
        )
        .unwrap();

        let Built::Choices(choices) = obs.build(Evidence::OfferResponse).unwrap() else {
            panic!("offers and responses are both stored")
        };
        assert_eq!(
            choices.observed[0].options,
            [Alternative::School(ps_42), Alternative::Stay(ps_11)]
        );
        assert_eq!(choices.observed[0].chosen, Some(0));

        // With the second file in view, the leakage guard rejects it for a
        // fit as of the first revision.
        let everything = HistEvent::list_known_at(fit_at(), revisions[1], &db).unwrap();
        let err = Observations::new(
            fit_at().timestamp(),
            fit_revision,
            sim_events(&everything, &mut roster).unwrap(),
            vec![],
            vec![],
        )
        .unwrap_err();
        assert!(matches!(err, gale_sim::ObserveError::FutureEvent { ref id, .. } if id == "ev-3"));
    }

    #[test]
    fn bobs_corrected_exit_reads_as_school_initiated_and_replaces_the_original() {
        let events = r#"
{"external_id":"ev-5","kind":"exit","at":"2025-05-01T00:00:00Z","teacher":"t-bob","school":"01M011","outcome":"left","payload":{"by":"teacher"}}
{"external_id":"ev-5b","kind":"exit","at":"2025-05-01T00:00:00Z","teacher":"t-bob","school":"01M011","outcome":"excessed","payload":{"by":"school","supersedes":"ev-5"}}
"#;
        let (db, revisions) = store_with(&[events]);
        let stored = HistEvent::list_known_at(fit_at(), revisions[0], &db).unwrap();
        let events = sim_events(&stored, &mut Roster::default()).unwrap();
        let fit_revision = u64::try_from(revisions[0].as_i64()).unwrap();

        let obs =
            Observations::new(fit_at().timestamp(), fit_revision, events, vec![], vec![]).unwrap();

        let [exit] = obs.events() else {
            panic!("the correction replaces the original")
        };
        assert_eq!(exit.id, "ev-5b");
        assert!(exit.by_school);
    }

    #[test]
    fn an_offer_response_with_no_readable_outcome_is_an_error() {
        let events = r#"{"external_id":"ev-2","kind":"offer_response","at":"2025-04-15T00:00:00Z","teacher":"t-alice","school":"01M042","outcome":"maybe"}"#;
        let (db, revisions) = store_with(&[events]);
        let stored = HistEvent::list_known_at(fit_at(), revisions[0], &db).unwrap();

        let err = sim_events(&stored, &mut Roster::default()).unwrap_err();

        assert!(matches!(err, ObserveError::UnknownResponse { .. }));
    }

    #[test]
    fn with_only_exits_stored_the_transfer_fit_reports_what_missing_transfers_rule_out() {
        let events = r#"{"external_id":"ev-5","kind":"exit","at":"2025-05-01T00:00:00Z","teacher":"t-bob","school":"01M011","outcome":"left"}"#;
        let (db, revisions) = store_with(&[events]);
        let stored = HistEvent::list_known_at(fit_at(), revisions[0], &db).unwrap();
        let events = sim_events(&stored, &mut Roster::default()).unwrap();
        let fit_revision = u64::try_from(revisions[0].as_i64()).unwrap();
        let obs =
            Observations::new(fit_at().timestamp(), fit_revision, events, vec![], vec![]).unwrap();

        let gaps = gaps_of(&obs.build(Evidence::TransferExit).unwrap());

        let [transfers] = gaps.as_slice() else {
            panic!("only transfers are missing")
        };
        assert_eq!(transfers.kind, HistKind::Transfer);
        assert!(transfers.means.contains("no transfer-based fit"));
    }
}
