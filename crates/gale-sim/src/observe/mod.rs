//! Observations: dated hiring events (plus employment and feature rows as
//! of the fit time) turned into the [`ChoiceSituation`]s the conditional
//! logit is fitted on.
//!
//! The input is in-memory rows ([`Event`], [`Employment`], [`FeatureRow`]);
//! reading them from the store and computing features from the graph is the
//! caller's job. [`Observations::new`] takes the fit time `(t, R_t)` and
//! rejects any row that happened after `t` or was learned after revision
//! `R_t` (the leakage guard), and drops every event a correction
//! (`supersedes`) replaces.
//!
//! # Evidence
//!
//! Each [`Evidence`] is its own fit, built only from the event kinds it
//! needs; when one is missing [`Observations::build`] says which
//! ([`Built::Missing`]) instead of building from what is left.
//!
//! | Evidence | Side | Choice set |
//! |---|---|---|
//! | [`Evidence::OfferResponse`] | teacher | offers held at the decisive response, + stay if employed, + outside |
//! | [`Evidence::Application`] | teacher | each open vacancy she is eligible for, as a binary choice (robustness check, not pooled) |
//! | [`Evidence::Hire`] | school | the applicant pool at each hire; multi-seat hires are sequential (exploded logit) |
//! | [`Evidence::TransferExit`] | teacher | offers held + stay + outside, for every teacher employed going into a season |
//!
//! The outside option has utility 0: for a teacher, leaving the system
//! (moving to another NYC school is a move, not a leave); for a school,
//! leaving the seat open. One period per year: each teacher makes at most
//! one such choice per season.
//!
//! # Identification
//!
//! Observed choices are equilibrium outcomes: a teacher can only pick among
//! the offers schools made. Teacher coefficients therefore come from choices
//! among offers, not among all vacancies; taking every vacancy as the choice
//! set would read supply limits (no offer) as distaste. The choice-set
//! definition of each evidence ([`Evidence::choice_set`]) says this, and is
//! stored on every fit through [`Choices::logit`].

mod application;
#[cfg(test)]
mod fixtures;
mod observations;
mod rows;
mod school;
mod teacher;

use thiserror::Error;

use crate::estimate::{ChoiceSituation, ConditionalLogit, EstimateError};
use crate::noise::Side;

pub use observations::Observations;
pub use rows::{Employment, Event, EventKind, FeatureRow};

/// What kind of revealed choice a set of situations is built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Evidence {
    /// Teachers accepting or declining offers: the cleanest teacher-side
    /// evidence.
    OfferResponse,
    /// Teachers applying or not to open vacancies: weaker teacher-side
    /// evidence, a binary logit per (teacher, vacancy).
    Application,
    /// Schools hiring from their applicant pool: the school side.
    Hire,
    /// Teachers moving to a new school, staying, or leaving the system.
    TransferExit,
}

impl Evidence {
    /// Every evidence, teacher side first.
    pub const ALL: [Self; 4] = [
        Self::OfferResponse,
        Self::Application,
        Self::Hire,
        Self::TransferExit,
    ];

    /* Getters */

    /// The event kinds this evidence cannot be built without.
    pub fn requires(self) -> &'static [EventKind] {
        match self {
            Self::OfferResponse => &[EventKind::Offer, EventKind::OfferResponse],
            Self::Application => &[EventKind::VacancyOpen, EventKind::Application],
            Self::Hire => &[EventKind::Application, EventKind::Hire],
            Self::TransferExit => &[EventKind::Transfer, EventKind::Exit],
        }
    }

    /// Whose preferences it reveals.
    pub fn side(self) -> Side {
        match self {
            Self::Hire => Side::School,
            _ => Side::Teacher,
        }
    }

    /// How its choice sets are drawn, in words: recorded on every fit.
    pub fn choice_set(self) -> &'static str {
        match self {
            Self::OfferResponse => {
                "teacher offer responses: at the teacher's decisive response in a season (her first acceptance, else her last decline), the offers she held then (received and not yet declined), plus staying at her school if employed, plus the outside option (leave the system, utility 0); she chose the accepted offer, else staying, else the outside option. Identification: choices are equilibrium outcomes and a teacher picks only among offers schools made, so coefficients come from choices among offers, not all vacancies"
            }
            Self::Application => {
                "teacher applications (robustness check, not pooled): one binary choice per teacher and vacancy she was eligible for that was open while she was applying in a season, applied or not (outside option, utility 0). Identification: applying is not being offered; supply limits are not in this choice set, so it is weaker than offer-based evidence"
            }
            Self::Hire => {
                "school hires: at each hire, the applicants in the vacancy's pool then (applied by that time, not yet hired there or elsewhere), the hire chosen; multi-seat hires are sequential (exploded logit, each pick leaves the pool); a closed vacancy with seats left ends with the outside option (seat left open, utility 0)"
            }
            Self::TransferExit => {
                "teacher transfers and exits: every teacher employed going into a season chooses among the offers she held at her decision (received and not yet declined), the school she moved to, staying at her school, and the outside option (leave the system, utility 0); a move to another NYC school is a move, not a leave; school-initiated exits are left out. Identification: choices are equilibrium outcomes and a teacher picks only among offers schools made, so coefficients come from choices among offers, not all vacancies"
            }
        }
    }
}

/// One option in an observed choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Alternative {
    /// A school other than the teacher's own: an offer she held, the school
    /// she moved to, or a vacancy she could apply to.
    School(u32),
    /// Staying at her own school.
    Stay(u32),
    /// A teacher in a school's applicant pool.
    Teacher(u32),
}

/// One chooser's choice: who, when, among what, and what it took.
#[derive(Debug, Clone, PartialEq)]
pub struct Observed {
    /// The teacher or school choosing (also the situation's cluster).
    pub chooser: u32,
    pub season: i32,
    /// When the choice was made, in Unix seconds (`i64::MAX` for a teacher
    /// who stayed without answering any offer: she chose by the season's
    /// end).
    pub at: i64,
    /// The inside options, in the situation's row order.
    pub options: Vec<Alternative>,
    /// Index into `options` of the one taken; `None` is the outside option.
    pub chosen: Option<usize>,
    pub situation: ChoiceSituation,
}

/// The observed choices of one evidence, ready to fit.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices {
    pub evidence: Evidence,
    pub observed: Vec<Observed>,
    /// School-initiated exits left out of [`Evidence::TransferExit`]: not
    /// the teacher's choice.
    pub school_initiated: usize,
}

impl Choices {
    /* Getters */

    /// The conditional logit of these choices, with option rows holding
    /// `feature_names`, and the evidence's choice-set definition recorded.
    pub fn logit(&self, feature_names: Vec<String>) -> Result<ConditionalLogit, EstimateError> {
        ConditionalLogit::new(
            feature_names,
            self.evidence.choice_set(),
            self.observed.iter().map(|o| o.situation.clone()).collect(),
        )
    }
}

/// What [`Observations::build`] made of one evidence.
#[derive(Debug, Clone, PartialEq)]
pub enum Built {
    Choices(Choices),
    /// No fit: the history has no events of these required kinds.
    Missing {
        evidence: Evidence,
        kinds: Vec<EventKind>,
    },
}

/// Why observations could not be set up or built.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ObserveError {
    #[error(
        "event `{id}` happened at {occurred_at} in revision {created_revision}, after the fit at {fit_at} as of revision {fit_revision}"
    )]
    FutureEvent {
        id: String,
        occurred_at: i64,
        created_revision: u64,
        fit_at: i64,
        fit_revision: u64,
    },

    #[error(
        "{what} row for teacher {teacher} and school {school} was observed at {observed_at} in revision {created_revision}, after the fit at {fit_at} as of revision {fit_revision}"
    )]
    FutureRow {
        what: &'static str,
        teacher: u32,
        school: u32,
        observed_at: i64,
        created_revision: u64,
        fit_at: i64,
        fit_revision: u64,
    },

    #[error(
        "no {side:?}-side features for teacher {teacher} and school {school} in season {season}"
    )]
    MissingFeatures {
        side: Side,
        teacher: u32,
        school: u32,
        season: i32,
    },

    #[error(transparent)]
    Estimate(#[from] EstimateError),
}
