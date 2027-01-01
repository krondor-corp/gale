//! One day of the feed: the graph rows and history events it writes, and
//! the changes to a teacher or posting that several steps share.

use chrono::{DateTime, NaiveDate, Utc};
use gale_doe::{ApplicantStatus, DoeRelation, SchoolDbn};
use gale_store::{HistKind, HistoryRecord};
use serde_json::{json, Value};

use super::state::State;
use crate::dist::Status;
use crate::rows::RowSet;

/// What one day writes.
pub struct Day {
    pub date: NaiveDate,
    pub at: DateTime<Utc>,
    pub rows: RowSet,
    pub events: Vec<HistoryRecord>,
}

/// Numbers every event `ev-<seed>-<n>` across the whole feed.
pub struct EventIds {
    seed: u64,
    next: u64,
    source: String,
}

impl EventIds {
    pub fn new(seed: u64, source: &str) -> Self {
        Self {
            seed,
            next: 1,
            source: source.to_string(),
        }
    }
}

/// An event to record: everything but its id, time and source.
pub struct Event<'a> {
    pub kind: HistKind,
    pub teacher: Option<&'a str>,
    pub school: &'a str,
    pub vacancy: Option<&'a str>,
    pub outcome: Option<&'a str>,
    pub payload: Option<Value>,
}

impl Day {
    pub fn new(date: NaiveDate, at: DateTime<Utc>) -> Self {
        Self {
            date,
            at,
            rows: RowSet::default(),
            events: Vec::new(),
        }
    }

    /* Setters */

    pub fn event(&mut self, ids: &mut EventIds, e: Event<'_>) {
        self.events.push(HistoryRecord {
            external_id: format!("ev-{}-{}", ids.seed, ids.next),
            kind: e.kind,
            at: self.at,
            teacher: e.teacher.map(str::to_string),
            school: Some(e.school.to_string()),
            vacancy: e.vacancy.map(str::to_string),
            outcome: e.outcome.map(str::to_string),
            payload: e.payload,
            source: Some(ids.source.clone()),
        });
        ids.next += 1;
    }

    /// Teacher `t` stops looking (hired, withdrawn, declined, resigned).
    pub fn stop_seeking(&mut self, state: &mut State<'_>, t: usize) {
        let teacher = &mut state.teachers[t];
        let id = teacher.seed.id.as_str();
        if teacher.seeking {
            self.rows.attr(id, "seeking", false);
            teacher.seeking = false;
        }
        if teacher.open_market {
            self.rows.unset_attr(id, "open_market");
            teacher.open_market = false;
        }
    }

    /// Teacher `t` leaves her school by `by` (`teacher` or `school`), with
    /// `outcome` (`left`, `excessed`): an `exit` event and the graph rows.
    pub fn exit(
        &mut self,
        state: &mut State<'_>,
        ids: &mut EventIds,
        t: usize,
        by: &str,
        outcome: &str,
    ) {
        let Some(s) = state.teachers[t].employer() else {
            return;
        };
        let school = &state.schools[s];
        let teacher = &mut state.teachers[t];
        let id = teacher.seed.id.clone();
        self.rows
            .unset_edge(&id, DoeRelation::EmployedAt, &school.id);
        self.rows.unset_attr(&id, "principal_release");
        self.event(
            ids,
            Event {
                kind: HistKind::Exit,
                teacher: Some(&id),
                school: &school.id,
                vacancy: None,
                outcome: Some(outcome),
                payload: Some(json!({ "by": by })),
            },
        );

        let status = if by == "school" {
            // Excessed: still in the system, looking again.
            teacher.seed.status = Status::ExcessedAtr;
            ApplicantStatus::ExcessedAtr {
                former_school: Some(dbn(&school.school.dbn)),
            }
        } else {
            teacher.left = true;
            ApplicantStatus::Returning {
                resigned_on: Some(self.date),
            }
        };
        self.rows.attr(&id, "status", status_value(&status));
        if by == "school" {
            if !teacher.seeking {
                self.rows.attr(&id, "seeking", true);
                teacher.seeking = true;
            }
        } else {
            self.stop_seeking(state, t);
        }
    }
}

/// An appointed teacher at `dbn`, without a principal release.
pub fn appointed_at(dbn_str: &str) -> Value {
    status_value(&ApplicantStatus::CurrentDoe {
        current_school: dbn(dbn_str),
        principal_release: false,
    })
}

fn status_value(status: &ApplicantStatus) -> Value {
    serde_json::to_value(status).expect("status serializes")
}

fn dbn(raw: &str) -> SchoolDbn {
    SchoolDbn::new(raw).expect("vendored DBNs are valid")
}
