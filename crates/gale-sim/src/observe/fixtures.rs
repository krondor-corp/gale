//! Shared actors and row helpers for the observation stories.
//!
//! The 2025 hiring season: Alice, Bob and Carol are teachers; P.S. 11,
//! P.S. 42 and P.S. 7 hire. The fit is at 1 June 2025 as of revision 3.

use super::rows::{Employment, Event, EventKind, FeatureRow};
use crate::noise::Side;

pub const ALICE: u32 = 0;
pub const BOB: u32 = 1;
pub const CAROL: u32 = 2;

pub const PS_11: u32 = 11;
pub const PS_42: u32 = 42;
pub const PS_7: u32 = 7;

pub const SEASON: i32 = 2025;

pub const MAR_1: i64 = 1_740_787_200;
pub const MAR_15: i64 = 1_741_996_800;
pub const APR_1: i64 = 1_743_465_600;
pub const APR_15: i64 = 1_744_675_200;
pub const MAY_1: i64 = 1_746_057_600;
pub const MAY_15: i64 = 1_747_267_200;
pub const JUN_1: i64 = 1_748_736_000;
pub const JUL_1: i64 = 1_751_328_000;

/// An event of the 2025 season learned in revision 2.
pub fn event(id: &str, kind: EventKind, at: i64, teacher: Option<u32>, school: u32) -> Event {
    Event {
        id: id.into(),
        kind,
        occurred_at: at,
        created_revision: 2,
        season: SEASON,
        teacher,
        school,
        vacancy: None,
        accepted: None,
        by_school: false,
        seats: None,
        supersedes: None,
    }
}

pub fn offer(id: &str, at: i64, revision: u64, teacher: u32, school: u32) -> Event {
    Event {
        created_revision: revision,
        ..event(id, EventKind::Offer, at, Some(teacher), school)
    }
}

pub fn response(id: &str, at: i64, teacher: u32, school: u32, accepted: bool) -> Event {
    Event {
        accepted: Some(accepted),
        ..event(id, EventKind::OfferResponse, at, Some(teacher), school)
    }
}

pub fn exit(id: &str, at: i64, teacher: u32, school: u32, by_school: bool) -> Event {
    Event {
        by_school,
        ..event(id, EventKind::Exit, at, Some(teacher), school)
    }
}

pub fn opening(id: &str, at: i64, school: u32, vacancy: &str, seats: u32) -> Event {
    Event {
        vacancy: Some(vacancy.into()),
        seats: Some(seats),
        ..event(id, EventKind::VacancyOpen, at, None, school)
    }
}

/// An event about `teacher` and a named vacancy at `school`.
pub fn at_vacancy(
    id: &str,
    kind: EventKind,
    at: i64,
    teacher: Option<u32>,
    school: u32,
    vacancy: &str,
) -> Event {
    Event {
        vacancy: Some(vacancy.into()),
        ..event(id, kind, at, teacher, school)
    }
}

/// `teacher` works at `school` going into the 2025 season.
pub fn employed(teacher: u32, school: u32) -> Employment {
    Employment {
        teacher,
        school,
        season: SEASON,
        observed_at: MAR_1,
        created_revision: 1,
    }
}

/// What `teacher` sees in `school` in the 2025 season.
pub fn teacher_row(teacher: u32, school: u32, values: &[f64]) -> FeatureRow {
    FeatureRow {
        side: Side::Teacher,
        teacher,
        school,
        season: SEASON,
        observed_at: MAR_1,
        created_revision: 1,
        values: values.to_vec(),
    }
}

/// What `school` sees in `teacher` in the 2025 season.
pub fn school_row(teacher: u32, school: u32, values: &[f64]) -> FeatureRow {
    FeatureRow {
        side: Side::School,
        ..teacher_row(teacher, school, values)
    }
}

/// Teacher-side rows for every teacher and school above: feature 0 is the
/// school's number, feature 1 the incumbency flag (1 for `incumbents`).
pub fn every_teacher_row(incumbents: &[(u32, u32)]) -> Vec<FeatureRow> {
    let mut rows = Vec::new();
    for t in [ALICE, BOB, CAROL] {
        for s in [PS_11, PS_42, PS_7] {
            let stay = f64::from(u8::from(incumbents.contains(&(t, s))));
            rows.push(teacher_row(t, s, &[f64::from(s), stay]));
        }
    }
    rows
}

/// School-side rows for every pair: the teacher's number as the one feature.
pub fn every_school_row() -> Vec<FeatureRow> {
    let mut rows = Vec::new();
    for t in [ALICE, BOB, CAROL] {
        for s in [PS_11, PS_42, PS_7] {
            rows.push(school_row(t, s, &[f64::from(t)]));
        }
    }
    rows
}
