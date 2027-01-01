//! `gale-engine` — pure Gale–Shapley (deferred acceptance) matching.
//!
//! No IO, no SQLite, no clock, no OS randomness: the engine takes a ranked
//! [`Instance`] and returns a deterministic, stable [`Matching`]. Storage
//! lives in `gale-store`, the domain in `gale-doe`.
//!
//! # Capabilities
//!
//! - [`deferred_acceptance`] / [`deferred_acceptance_with_trace`]: many-to-one
//!   (hospitals/residents) deferred acceptance with either
//!   [`Proposer::Applicants`] or [`Proposer::Employers`] proposing, in
//!   `O(applicants + employers + total_list_length)` time.
//! - [`is_stable`]: verifies individual rationality, employer capacities, and
//!   absence of blocking pairs in `O(applicants + employers + total_list_length)`.
//! - [`diff`]: compares two matchings to report who moved, gained, or lost a
//!   match.
//!
//! # Strict Rankings & Future Tie-Breaking
//!
//! Preference lists are currently strict (no ties) and may be incomplete
//! (omitted counterparts are unacceptable). See [`Instance`] for the planned
//! seeded tie-breaking design.

mod diff;
mod engine;
mod error;
mod instance;
mod matching;
mod rank;
mod stability;

pub use diff::{diff, ChangedMatch, MatchingDiff, MovedMatch};
pub use engine::{deferred_acceptance, deferred_acceptance_with_trace};
pub use error::EngineError;
pub use instance::{ApplicantId, EmployerId, Instance};
pub use matching::{Matching, Proposer, RejectionReason, RoundStats, TraceEvent};
pub use stability::{is_stable, BlockingPair, BlockingReason};

/// This engine's crate version, so stored results say which engine made them.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
