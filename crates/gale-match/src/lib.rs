//! `gale-match` — ties gale together: preferences built from the trait
//! graph, deferred acceptance runs pinned to a store revision, and the
//! explanations and diffs of those runs.
//!
//! - [`Pin`]: which revision (and valid time) a run reads, from `--as-of`.
//! - [`MatchPolicy`]: the TOML weights each side scores the other with; the
//!   DOE default is `policy/doe.toml`.
//! - [`Preferences`]: gale-doe hard eligibility, then a weighted sum of typed
//!   traits, graph features and similarity ([`Signals`]), ranked and
//!   truncated, for applicants and for vacancies.
//! - [`run_match`]: runs `gale-engine` and stores the run ([`RunRecord`],
//!   participants, lists, trace) in the store's SQLite file.
//! - [`dry_run`] and [`Scratch`]: the same matching, storing nothing; a
//!   scratch matcher keeps its own in-memory graph (the mock feed's).
//! - [`explain`] and [`diff_runs`]: why a participant got what it got, and
//!   who moved between two runs and which trait changes plausibly caused it.

mod build;
mod diff;
mod error;
mod explain;
#[cfg(test)]
mod fixtures;
mod pin;
mod policy;
mod run;
mod scratch;
mod signals;
pub mod sim;
mod summary;

pub use build::{BuildOptions, Preferences, Ranked, Score, DEFAULT_LIST_LEN};
pub use diff::{diff_runs, Cause, CauseLink, Move, MoveKind, RunDiff, TraitChange};
pub use error::MatchError;
pub use explain::{explain, Explanation, Ineligible, Proposal, ProposalOutcome};
pub use pin::{AsOf, Pin};
pub use policy::{ApplicantWeights, ExcessedPriority, MatchPolicy, SchoolWeights, Tiebreak};
pub use run::{
    dry_run, migrate, proposer_str, run_match, BlockingPairRef, DryRun, EventKind, ListEntry,
    MatchRequest, MatchRun, RunApplicant, RunEvent, RunId, RunRecord, RunVacancy, Side, Stability,
};
pub use scratch::{Scratch, ScratchError};
pub use signals::Signals;
pub use sim::{
    compare_sims, replay_sim, run_sim, run_sweep, show_saved, show_sim, ApplicantDiff,
    BaselineReport, ComparedRun, DiffTotals, PolicyRef, ReplayCheck, SavedSim, SimComparison,
    SimOutcome, SimPolicyFile, SimReport, SimRequest, SweepOutcome, SweepParam, SweepPoint,
    SweepReport, SweepRequest, VacancyDiff,
};
pub use summary::{OpenReason, OpenVacancy, RunSummary, UnfilledSeats};
