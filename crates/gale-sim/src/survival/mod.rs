//! A survival baseline for teacher churn: will a teacher leave their school
//! (move or leave the system) by next hiring season?
//!
//! The structural churn model (the choice model plus deferred acceptance
//! over parameter draws) is judged against this in the back-test. Input is
//! in-memory [`PersonPeriod`] rows, one per teacher per year at a school;
//! building them from the store is the back-test's job.
//!
//! Two predictors, both scoring the probability of leaving in the next
//! period, in `[0, 1]`:
//!
//! - [`DiscreteHazard`]: a discrete-time hazard, a logistic regression
//!   (logit link) of leaving on covariates, fitted into an [`Estimate`] by
//!   the same Newton–Raphson code as the conditional logit
//!   ([`crate::estimate::maximize`], through the shared fit that also gives
//!   the plain and teacher-clustered covariance). There is one Newton
//!   implementation in this crate; this is not a second one.
//! - [`KaplanMeier`]: the floor, the leaving rate by tenure alone.
//!
//! [`Estimate`]: crate::Estimate

mod hazard;
mod kaplan_meier;
mod period;

use thiserror::Error;

use crate::estimate::EstimateError;

pub use hazard::{DiscreteHazard, FittedHazard, INTERCEPT};
pub use kaplan_meier::{KaplanMeier, TenureRisk};
pub use period::PersonPeriod;

/// Why person-period rows could not be modelled or scored.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SurvivalError {
    #[error("a row has {found} covariates, expected {expected}")]
    RaggedCovariates { expected: usize, found: usize },

    #[error("a survival model needs at least one person-period row")]
    NoRows,

    #[error(transparent)]
    Estimate(#[from] EstimateError),
}
