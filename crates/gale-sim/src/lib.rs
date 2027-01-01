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

pub mod estimate;
mod metrics;
mod pipeline;
mod policy;
pub mod welfare;
mod world;

pub use estimate::{ChoiceSituation, ConditionalLogit, Estimate, EstimateError};
pub use metrics::{Comparison, Metrics, SimError};
pub use pipeline::{build_instance, is_eligible, Utilities};
pub use policy::{
    CertRule, CertRuling, ExcessedPriority, Override, Policy, PolicyDelta, PolicyError,
};
pub use welfare::{WelfareError, WelfareMax, WelfareObjective, WelfareWeights};
pub use world::{
    Eligibility, Features, PairFeatures, SchoolFeatures, TeacherFeatures, World, WorldError,
};
