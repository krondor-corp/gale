//! `gale-match` — ties gale together: preferences built from the trait
//! graph, deferred acceptance runs pinned to a store revision, and the
//! explanations and diffs of those runs.
//!
//! - [`Pin`]: which revision (and valid time) a run reads, from `--as-of`.
//! - [`MatchPolicy`]: the TOML weights each side scores the other with; the
//!   DOE default is `policy/doe.toml`.
//! - [`Preferences`]: gale-doe hard eligibility, then a weighted sum of typed
//!   traits, ranked and truncated, for applicants and for vacancies.
//! - [`run_match`]: runs `gale-engine` and stores the run ([`RunRecord`],
//!   participants, lists, trace) in the store's SQLite file.
//! - [`compare`]: the same market filled by deferred acceptance and by a
//!   random draw among the qualified, each measured against the preferences.
//! - [`explain`] and [`diff_runs`]: why a participant got what it got, and
//!   who moved between two runs and which trait changes plausibly caused it.

mod build;
mod compare;
mod diff;
mod error;
mod explain;
#[cfg(test)]
mod fixtures;
mod pin;
mod policy;
mod run;
mod summary;

pub use build::{BuildOptions, Preferences, Ranked, Score, DEFAULT_LIST_LEN};
pub use compare::{
    compare, Choice, CompareRequest, ComparedApplicant, ComparedVacancy, Comparison, Hold, Outcome,
    Placement, Quality, Round,
};
pub use diff::{diff_runs, Cause, CauseLink, Move, MoveKind, RunDiff, TraitChange};
pub use error::MatchError;
pub use explain::{explain, Explanation, Ineligible, Proposal, ProposalOutcome};
pub use pin::{AsOf, Pin};
pub use policy::{ApplicantWeights, ExcessedPriority, MatchPolicy, SchoolWeights, Tiebreak};
pub use run::{
    migrate, proposer_str, run_match, BlockingPairRef, EventKind, ListEntry, MatchRequest,
    MatchRun, RunApplicant, RunEvent, RunId, RunRecord, RunVacancy, Side, Stability,
};
pub use summary::{OpenReason, OpenVacancy, RunSummary, UnfilledSeats};
