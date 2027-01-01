//! Newton–Raphson maximisation of a smooth concave objective, with an
//! analytic gradient and Hessian and a backtracking line search.
//!
//! Nothing here knows about choices: any log-likelihood that implements
//! [`Objective`] can be maximised, so the discrete-time hazard (logit link)
//! reuses it as-is.

use nalgebra::{DMatrix, DVector};

use super::EstimateError;

/// A twice-differentiable objective to maximise, such as a log-likelihood.
pub trait Objective {
    /// Number of parameters.
    fn dim(&self) -> usize;

    /// Value, gradient and Hessian at `theta`.
    fn evaluate(&self, theta: &DVector<f64>) -> Evaluation;

    /// Value alone at `theta`: the line search calls this many times, so an
    /// objective can override it with something cheaper than [`evaluate`].
    ///
    /// [`evaluate`]: Objective::evaluate
    fn value(&self, theta: &DVector<f64>) -> f64 {
        self.evaluate(theta).value
    }
}

/// An objective's value, gradient and Hessian at one point.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    pub value: f64,
    pub gradient: DVector<f64>,
    pub hessian: DMatrix<f64>,
}

/// When Newton stops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewtonOptions {
    /// Give up (unconverged) after this many Newton steps.
    pub max_steps: usize,
    /// Converged once half the Newton decrement, `g' (-H)^-1 g / 2` (the
    /// predicted gain of one more step), is at most this.
    pub tolerance: f64,
    /// Halvings of the step the line search tries before giving up.
    pub max_halvings: usize,
}

impl Default for NewtonOptions {
    fn default() -> Self {
        Self {
            max_steps: 100,
            tolerance: 1e-20,
            max_halvings: 60,
        }
    }
}

/// Where Newton stopped.
#[derive(Debug, Clone, PartialEq)]
pub struct NewtonFit {
    /// The maximiser (or the last iterate, when not converged).
    pub theta: DVector<f64>,
    /// The objective at `theta`.
    pub evaluation: Evaluation,
    /// Whether the decrement fell below tolerance.
    pub converged: bool,
    /// Newton steps taken.
    pub steps: usize,
}

/// Maximises `objective` from `start` by damped Newton–Raphson.
///
/// Each step solves `(-H) d = g` by Cholesky, so the Hessian must be
/// negative definite along the way (true everywhere for a concave
/// log-likelihood with identified parameters); when it is not, the
/// parameters are not identified and this fails with
/// [`EstimateError::NotNegativeDefinite`].
pub fn maximize(
    objective: &impl Objective,
    start: DVector<f64>,
    options: &NewtonOptions,
) -> Result<NewtonFit, EstimateError> {
    let mut theta = start;
    let mut evaluation = checked(objective.evaluate(&theta))?;
    let mut steps = 0;
    loop {
        let cholesky = (-&evaluation.hessian)
            .cholesky()
            .ok_or(EstimateError::NotNegativeDefinite { step: steps })?;
        let direction = cholesky.solve(&evaluation.gradient);
        let decrement = evaluation.gradient.dot(&direction);
        let converged = decrement / 2.0 <= options.tolerance;
        let next = if converged || steps == options.max_steps {
            None
        } else {
            line_search(
                objective,
                &theta,
                &direction,
                &evaluation,
                decrement,
                options,
            )
        };
        match next {
            Some(next) => {
                theta = next;
                evaluation = checked(objective.evaluate(&theta))?;
                steps += 1;
            }
            // Converged, out of steps, or no step gains anything.
            None => {
                return Ok(NewtonFit {
                    theta,
                    evaluation,
                    converged,
                    steps,
                })
            }
        }
    }
}

/// The next iterate along `direction` from `theta`, or `None` when no step
/// gains anything.
///
/// Backtracks until the Armijo condition holds. Once the predicted gain is
/// down at the rounding of the value itself, the quadratic model is a better
/// guide than comparing values: the full step is taken.
fn line_search(
    objective: &impl Objective,
    theta: &DVector<f64>,
    direction: &DVector<f64>,
    at: &Evaluation,
    decrement: f64,
    options: &NewtonOptions,
) -> Option<DVector<f64>> {
    if decrement / 2.0 <= 1e-10 * (1.0 + at.value.abs()) {
        return Some(theta + direction);
    }
    let mut t = 1.0;
    for _ in 0..=options.max_halvings {
        let candidate = theta + direction * t;
        let value = objective.value(&candidate);
        if value.is_finite() && value >= at.value + 1e-4 * t * decrement {
            return Some(candidate);
        }
        t /= 2.0;
    }
    None
}

fn checked(evaluation: Evaluation) -> Result<Evaluation, EstimateError> {
    let finite = evaluation.value.is_finite()
        && evaluation.gradient.iter().all(|g| g.is_finite())
        && evaluation.hessian.iter().all(|h| h.is_finite());
    if finite {
        Ok(evaluation)
    } else {
        Err(EstimateError::NonFinite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `-(x - 3)^2 - 2 (y + 1)^2 - x^4`: smooth, strictly concave, not
    /// quadratic, so Newton needs a few damped steps.
    struct Bowl;

    impl Objective for Bowl {
        fn dim(&self) -> usize {
            2
        }

        fn evaluate(&self, theta: &DVector<f64>) -> Evaluation {
            let (x, y) = (theta[0], theta[1]);
            Evaluation {
                value: -(x - 3.0).powi(2) - 2.0 * (y + 1.0).powi(2) - x.powi(4),
                gradient: DVector::from_vec(vec![
                    -2.0 * (x - 3.0) - 4.0 * x.powi(3),
                    -4.0 * (y + 1.0),
                ]),
                hessian: DMatrix::from_row_slice(2, 2, &[-2.0 - 12.0 * x * x, 0.0, 0.0, -4.0]),
            }
        }
    }

    /// Flat in its second parameter: nothing identifies it.
    struct Ridge;

    impl Objective for Ridge {
        fn dim(&self) -> usize {
            2
        }

        fn evaluate(&self, theta: &DVector<f64>) -> Evaluation {
            Evaluation {
                value: -theta[0] * theta[0],
                gradient: DVector::from_vec(vec![-2.0 * theta[0], 0.0]),
                hessian: DMatrix::from_row_slice(2, 2, &[-2.0, 0.0, 0.0, 0.0]),
            }
        }
    }

    #[test]
    fn newton_climbs_a_concave_bowl_from_far_away_to_its_top() {
        let fit = maximize(
            &Bowl,
            DVector::from_vec(vec![40.0, 40.0]),
            &Default::default(),
        )
        .unwrap();

        // At the top the gradient vanishes: x solves 2(x - 3) + 4x^3 = 0.
        assert!(fit.converged);
        assert!(fit.steps > 1 && fit.steps < 50);
        assert!(fit.evaluation.gradient.amax() < 1e-10);
        assert!((fit.theta[1] + 1.0).abs() < 1e-12);
        let x = fit.theta[0];
        assert!((2.0 * (x - 3.0) + 4.0 * x.powi(3)).abs() < 1e-10);
    }

    #[test]
    fn a_flat_direction_is_reported_rather_than_wandered_along() {
        let err = maximize(
            &Ridge,
            DVector::from_vec(vec![1.0, 0.0]),
            &Default::default(),
        )
        .unwrap_err();

        assert_eq!(err, EstimateError::NotNegativeDefinite { step: 0 });
    }

    #[test]
    fn running_out_of_steps_is_flagged_as_unconverged() {
        let options = NewtonOptions {
            max_steps: 1,
            ..Default::default()
        };

        let fit = maximize(&Bowl, DVector::from_vec(vec![40.0, 40.0]), &options).unwrap();

        assert!(!fit.converged);
        assert_eq!(fit.steps, 1);
    }
}
