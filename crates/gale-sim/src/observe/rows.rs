//! The in-memory rows observations are built from: dated hiring events,
//! employment going into a season, and feature rows.
//!
//! Every row carries both clocks: when it happened (or was observed) and the
//! store revision it was learned in, so [`super::Observations::new`] can
//! reject anything a fit at `(t, R_t)` could not have known.

use crate::noise::Side;

/// What happened in a hiring event. Mirrors the store's `hist_event.kind`
/// vocabulary; this crate does not depend on the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventKind {
    VacancyOpen,
    VacancyClose,
    Application,
    Offer,
    OfferResponse,
    Hire,
    Transfer,
    Exit,
}

impl EventKind {
    /// Every kind, in lifecycle order.
    pub const ALL: [Self; 8] = [
        Self::VacancyOpen,
        Self::VacancyClose,
        Self::Application,
        Self::Offer,
        Self::OfferResponse,
        Self::Hire,
        Self::Transfer,
        Self::Exit,
    ];
}

/// One dated hiring event about a school and (except for vacancy events) a
/// teacher.
///
/// Teachers and schools are dense indices chosen by the caller; they double
/// as the clusters of the situations built from them.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// The event's id (the store's `external_id`).
    pub id: String,
    pub kind: EventKind,
    /// When it happened, in Unix seconds.
    pub occurred_at: i64,
    /// The store revision it was learned in.
    pub created_revision: u64,
    /// The hiring season it counts towards. One period per year: the caller
    /// folds a mid-year move into the next season.
    pub season: i32,
    pub teacher: Option<u32>,
    pub school: u32,
    /// Which vacancy at `school`, when known.
    pub vacancy: Option<String>,
    /// For an `offer_response`: whether the teacher accepted.
    pub accepted: Option<bool>,
    /// For an `exit`: whether the school initiated it (excessing,
    /// non-renewal), so it was not the teacher's choice.
    pub by_school: bool,
    /// For a `vacancy_open`: how many seats it posts (one when unknown).
    pub seats: Option<u32>,
    /// The id of the event this one corrects.
    pub supersedes: Option<String>,
}

/// A teacher employed at a school going into a season: who has a "stay"
/// option, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Employment {
    pub teacher: u32,
    pub school: u32,
    pub season: i32,
    /// When the employment was observed (the graph read's valid time), in
    /// Unix seconds.
    pub observed_at: i64,
    pub created_revision: u64,
}

/// The features of one option: what `teacher` sees in `school` (teacher
/// side, `x_ij`) or what `school` sees in `teacher` (school side, `z_ji`) in
/// a season.
///
/// The teacher-side row of a teacher's own school is her stay option, so it
/// carries the incumbency indicator and tenure terms. The caller writes
/// teacher-side rows only for pairs where the teacher is eligible; a vacancy
/// without one is not in her application choice set.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureRow {
    pub side: Side,
    pub teacher: u32,
    pub school: u32,
    pub season: i32,
    /// When the features were read (the graph read's valid time), in Unix
    /// seconds. Of several rows for one option, the latest wins.
    pub observed_at: i64,
    pub created_revision: u64,
    pub values: Vec<f64>,
}
