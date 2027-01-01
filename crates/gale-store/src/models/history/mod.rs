//! Hiring history: dated, immutable events (vacancies, applications, offers,
//! hires, transfers, exits) about teachers and schools in the graph.
//!
//! The store checks only what the table itself promises: the closed kind
//! vocabulary, that teachers and schools are existing nodes, and that an event
//! never changes once stored. What a kind means for a fit is the domain's job.

pub mod coverage;
pub mod event;
pub mod kind;

pub use coverage::{HistCoverage, HistKindCoverage};
pub(crate) use event::NewHistEvent;
pub use event::{HistEvent, HistWriteOutcome};
pub use kind::HistKind;
