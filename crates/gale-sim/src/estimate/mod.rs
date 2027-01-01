//! Preference estimation from revealed choices: conditional logit
//! (McFadden) with an outside option, fitted by Newton–Raphson.
//!
//! The same core serves both sides of the market. On the teacher side a
//! [`ChoiceSituation`] is a teacher choosing among vacancies (or staying
//! put, the outside option) on features `x_ij`; on the school side it is a
//! school choosing among applicants on `z_ji`, where a multi-seat hire is an
//! exploded logit ([`ChoiceSituation::exploded`]): sequential picks, each
//! removing the person picked.
//!
//! [`ConditionalLogit::fit`] returns an [`Estimate`]: coefficients, their
//! covariance (inverse observed information, and clustered by teacher or
//! school), the log-likelihood, convergence, and what was estimated on.
//!
//! The optimiser, [`maximize`], only sees an [`Objective`]: any concave
//! log-likelihood with an analytic gradient and Hessian can reuse it. The
//! discrete-time hazard ([`crate::survival::DiscreteHazard`]) does: it is
//! fitted through the same path, so the crate has one Newton implementation.

mod fit;
mod logit;
mod newton;
mod situation;

use thiserror::Error;

pub(crate) use fit::fit_objective;
pub use fit::{feature_hash, Estimate};
pub use logit::ConditionalLogit;
pub use newton::{maximize, Evaluation, NewtonFit, NewtonOptions, Objective};
pub use situation::ChoiceSituation;

/// Why choices could not be set up or fitted.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EstimateError {
    #[error("options have {found} features, expected {expected}")]
    RaggedOptions { expected: usize, found: usize },

    #[error("chosen option {index} is out of range: there are {options} options")]
    ChosenOutOfRange { index: usize, options: usize },

    #[error("pick {pick} is not among the {options} options, or was already picked")]
    PickUnavailable { pick: usize, options: usize },

    #[error("{picks} picks for {seats} seats")]
    MorePicksThanSeats { picks: usize, seats: usize },

    #[error("a model needs at least one feature")]
    NoFeatures,

    #[error("a model needs at least one choice situation")]
    NoSituations,

    #[error(
        "the Hessian is not negative definite at step {step}: a coefficient is not identified"
    )]
    NotNegativeDefinite { step: usize },

    #[error("the objective is not finite")]
    NonFinite,
}
