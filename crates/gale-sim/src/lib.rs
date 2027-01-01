//! `gale-sim` — pure policy what-ifs over deferred acceptance.
//!
//! No IO, no clock, no OS randomness: anything random takes its seed as a
//! parameter. Depends on `gale-engine` only.
//!
//! # Pipeline
//!
//! A [`World`] (teachers, schools, seats, features) plus a [`Policy`] with a
//! [`PolicyDelta`] applied becomes an engine `Instance`:
//!
//! 1. [`Utilities::of`] scores every pair: `u_ij` (teacher `i` for school
//!    `j`) and `v_ji` (school `j` for teacher `i`).
//! 2. [`is_eligible`] is the hard filter: ineligible pairs are on neither list.
//! 3. [`build_instance`] ranks by utility and drops pairs below either
//!    side's outside option.
//!
//! [`Comparison::run`] runs deferred acceptance both ways on that instance,
//! solves for the welfare-max matching ([`WelfareObjective::solve`]: exact
//! min-cost flow over per-side normalised utilities, see [`welfare`]), and
//! reports [`Metrics`] for each of the three.
//!
//! # Estimation
//!
//! [`estimate`] recovers the preferences behind revealed choices:
//! [`ConditionalLogit`] over [`ChoiceSituation`]s, fitted by Newton–Raphson
//! into an [`Estimate`].
//!
//! [`observe`] builds those situations from dated hiring events: an
//! [`Observations`] at the fit time `(t, R_t)` rejects any row newer than
//! it, applies corrections, and builds each [`Evidence`] (offer responses,
//! applications, hires, transfers and exits) only from the event kinds it
//! needs, reporting the ones that are missing. Teacher coefficients come
//! from choices among offers, not all vacancies (see [`observe`]).
//!
//! # Survival
//!
//! [`survival`] is the churn baseline the structural model is judged
//! against: a [`DiscreteHazard`] (logit link, fitted by the same
//! Newton–Raphson as the conditional logit) and [`KaplanMeier`] by tenure,
//! over in-memory [`PersonPeriod`] rows, each scoring the probability that
//! a teacher leaves their school in the next period.
//!
//! # Monte Carlo
//!
//! [`MonteCarlo`] repeats that over many draws, each with Gumbel taste noise
//! on every `u_ij` and `v_ji` ([`World::taste_noise`] scales it). The noise
//! on a pair is a pure function of `(draw seed, i, j, side)`
//! ([`taste_noise`]), so a baseline and a what-if share it. Draws run in
//! parallel and are reduced in draw order: any number of threads gives
//! byte-identical results. A blocking pair in either deferred-acceptance
//! matching fails the run. Welfare-max can be skipped
//! ([`MonteCarlo::welfare_max`]), which leaves the deferred-acceptance
//! results unchanged. [`Run`] reports a [`MetricsSummary`] (mean and 95%
//! interval) per matching, keyed by [`RunKey`].
//!
//! [`MonteCarlo::sweep`] runs a [`Grid`] of [`PolicyDelta`]s (the cartesian
//! product of [`Axis`] ranges such as `hts_bonus=0:4:0.5`), every point on
//! the same draws.

pub mod estimate;
mod key;
mod metrics;
mod noise;
pub mod observe;
mod pipeline;
mod policy;
mod runner;
mod summary;
pub mod survival;
mod sweep;
pub mod welfare;
mod world;

pub use estimate::{ChoiceSituation, ConditionalLogit, Estimate, EstimateError};
pub use key::{world_hash, RunKey};
pub use metrics::{Comparison, Metrics, SimError};
pub use noise::{draw_seed, taste_noise, Side};
pub use observe::{
    Alternative, Built, Choices, Employment, Event, EventKind, Evidence, FeatureRow, Observations,
    ObserveError, Observed,
};
pub use pipeline::{build_instance, is_eligible, PairUtility, Utilities};
pub use policy::{
    CertRule, CertRuling, ExcessedPriority, Override, Policy, PolicyDelta, PolicyError,
};
pub use runner::{DrawMatchings, MonteCarlo, PolicyComparison, Run};
pub use summary::{ComparisonSummary, MeanInterval, MetricsSummary};
pub use survival::{DiscreteHazard, FittedHazard, KaplanMeier, PersonPeriod, SurvivalError};
pub use sweep::{Axis, Grid, GridPoint, Level, SweepError, MAX_POINTS};
pub use welfare::{WelfareError, WelfareMax, WelfareObjective, WelfareWeights};
pub use world::{
    Eligibility, Features, PairFeatures, SchoolFeatures, TeacherFeatures, World, WorldError,
};
