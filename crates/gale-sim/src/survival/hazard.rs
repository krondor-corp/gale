//! The discrete-time hazard: logistic regression of leaving on covariates,
//! over person-period rows.
//!
//! Teacher `i` at risk in period `t` leaves with probability
//! `h_it = 1 / (1 + exp(-(b0 + x_it' beta)))`. The log-likelihood
//! `sum y log h + (1 - y) log(1 - h)` is globally concave, and is maximised
//! by the conditional logit's Newton–Raphson ([`maximize`]) through the
//! shared fit: there is one Newton implementation.
//!
//! [`maximize`]: crate::estimate::maximize

use nalgebra::{DMatrix, DVector};

use super::period::PersonPeriod;
use super::SurvivalError;
use crate::estimate::{fit_objective, Estimate, Evaluation, NewtonOptions, Objective};

/// The name of the intercept, the hazard's first coefficient.
pub const INTERCEPT: &str = "intercept";

/// A discrete-time hazard model over person-period rows, all with the same
/// named covariates.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscreteHazard {
    /// `INTERCEPT` then the covariates' names.
    feature_names: Vec<String>,
    risk_set: String,
    /// Row-major design matrix: each row a leading 1 then the covariates.
    design: Vec<f64>,
    left: Vec<bool>,
    teachers: Vec<u32>,
}

/// A fitted [`DiscreteHazard`]: predicts leaving from covariates.
#[derive(Debug, Clone, PartialEq)]
pub struct FittedHazard {
    /// Coefficients (intercept first), their covariance, and the fit.
    pub estimate: Estimate,
}

impl DiscreteHazard {
    /// The model of `rows`, whose covariates are `covariate_names` in that
    /// order; an intercept is added in front. `risk_set` records, in words,
    /// who was at risk (which teachers, which seasons, what counts as
    /// leaving).
    pub fn new(
        covariate_names: Vec<String>,
        risk_set: impl Into<String>,
        rows: &[PersonPeriod],
    ) -> Result<Self, SurvivalError> {
        if rows.is_empty() {
            return Err(SurvivalError::NoRows);
        }
        let expected = covariate_names.len();
        if let Some(row) = rows.iter().find(|r| r.covariates.len() != expected) {
            return Err(SurvivalError::RaggedCovariates {
                expected,
                found: row.covariates.len(),
            });
        }
        let feature_names = std::iter::once(INTERCEPT.to_string())
            .chain(covariate_names)
            .collect();
        let design = rows
            .iter()
            .flat_map(|r| std::iter::once(1.0).chain(r.covariates.iter().copied()))
            .collect();
        Ok(Self {
            feature_names,
            risk_set: risk_set.into(),
            design,
            left: rows.iter().map(|r| r.left).collect(),
            teachers: rows.iter().map(|r| r.teacher).collect(),
        })
    }

    /// Maximum-likelihood fit by Newton–Raphson from zero, with the plain
    /// and teacher-clustered covariance.
    pub fn fit(&self, options: &NewtonOptions) -> Result<FittedHazard, SurvivalError> {
        let estimate = fit_objective(
            self,
            |beta| self.scores(beta),
            self.feature_names.clone(),
            self.risk_set.clone(),
            options,
        )?;
        Ok(FittedHazard { estimate })
    }

    /* Getters */

    fn rows(&self) -> impl Iterator<Item = (&[f64], bool)> {
        self.design
            .chunks_exact(self.dim())
            .zip(self.left.iter().copied())
    }

    /// Each row's teacher and score `(y - h) x` at `beta`.
    fn scores(&self, beta: &DVector<f64>) -> Vec<(u32, DVector<f64>)> {
        self.rows()
            .zip(&self.teachers)
            .map(|((x, y), &teacher)| {
                let residual = f64::from(u8::from(y)) - logistic(linear(x, beta));
                (
                    teacher,
                    DVector::from_iterator(x.len(), x.iter().map(|v| residual * v)),
                )
            })
            .collect()
    }
}

impl Objective for DiscreteHazard {
    fn dim(&self) -> usize {
        self.feature_names.len()
    }

    fn evaluate(&self, beta: &DVector<f64>) -> Evaluation {
        // Plain slices in the loop over rows, as in the conditional logit.
        let k = self.dim();
        let mut value = 0.0;
        let mut gradient = vec![0.0; k];
        let mut hessian = vec![0.0; k * k];
        for (x, y) in self.rows() {
            let eta = linear(x, beta);
            let h = logistic(eta);
            value += log_likelihood(eta, y);
            // Score `(y - h) x`; Hessian `-h (1 - h) x x'`, lower triangle.
            let residual = f64::from(u8::from(y)) - h;
            let weight = h * (1.0 - h);
            for r in 0..k {
                gradient[r] += residual * x[r];
                let wx = weight * x[r];
                for c in 0..=r {
                    hessian[r * k + c] -= wx * x[c];
                }
            }
        }
        let mut hessian = DMatrix::from_row_slice(k, k, &hessian);
        hessian.fill_upper_triangle_with_lower_triangle();
        Evaluation {
            value,
            gradient: DVector::from_vec(gradient),
            hessian,
        }
    }

    fn value(&self, beta: &DVector<f64>) -> f64 {
        self.rows()
            .map(|(x, y)| log_likelihood(linear(x, beta), y))
            .sum()
    }
}

impl FittedHazard {
    /* Getters */

    /// The probability that a teacher with `covariates` (in the model's
    /// order, without the intercept) leaves the school in the next period,
    /// in `[0, 1]`.
    pub fn predict(&self, covariates: &[f64]) -> Result<f64, SurvivalError> {
        let beta = &self.estimate.beta_hat;
        let expected = beta.len() - 1;
        if covariates.len() != expected {
            return Err(SurvivalError::RaggedCovariates {
                expected,
                found: covariates.len(),
            });
        }
        let eta = beta[0]
            + covariates
                .iter()
                .zip(beta.iter().skip(1))
                .map(|(x, b)| x * b)
                .sum::<f64>();
        Ok(logistic(eta))
    }
}

fn linear(x: &[f64], beta: &DVector<f64>) -> f64 {
    x.iter().zip(beta.iter()).map(|(x, b)| x * b).sum()
}

fn logistic(eta: f64) -> f64 {
    if eta >= 0.0 {
        1.0 / (1.0 + (-eta).exp())
    } else {
        let e = eta.exp();
        e / (1.0 + e)
    }
}

/// `y eta - log(1 + exp(eta))`, without overflow.
fn log_likelihood(eta: f64, left: bool) -> f64 {
    let softplus = eta.max(0.0) + (-eta.abs()).exp().ln_1p();
    if left {
        eta - softplus
    } else {
        -softplus
    }
}

#[cfg(test)]
mod tests {
    use rand::{RngExt, SeedableRng};
    use rand_chacha::ChaCha8Rng;

    use super::*;

    /// Random rows with random (not model-drawn) outcomes: concavity and
    /// the derivatives hold for any data.
    fn random_rows(seed: u64, n: usize) -> DiscreteHazard {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let rows: Vec<PersonPeriod> = (0..n)
            .map(|i| PersonPeriod {
                teacher: (i / 3) as u32,
                tenure: (i % 3) as u32,
                covariates: (0..3).map(|_| rng.random_range(-2.0..2.0)).collect(),
                left: rng.random_bool(0.3),
            })
            .collect();
        let names = vec!["a".into(), "b".into(), "c".into()];
        DiscreteHazard::new(names, "random", &rows).unwrap()
    }

    fn random_beta(seed: u64) -> DVector<f64> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        DVector::from_fn(4, |_, _| rng.random_range(-1.5..1.5))
    }

    #[test]
    fn the_gradient_and_hessian_match_central_finite_differences() {
        for seed in 0..10 {
            let model = random_rows(seed, 60);
            let beta = random_beta(100 + seed);
            let at = model.evaluate(&beta);

            for f in 0..4 {
                let h = 1e-5;
                let mut up = beta.clone();
                let mut down = beta.clone();
                up[f] += h;
                down[f] -= h;
                let slope = (model.value(&up) - model.value(&down)) / (2.0 * h);
                assert!(
                    (slope - at.gradient[f]).abs() < 1e-6 * (1.0 + at.gradient[f].abs()),
                    "seed {seed}, feature {f}"
                );
                let column =
                    (model.evaluate(&up).gradient - model.evaluate(&down).gradient) / (2.0 * h);
                for r in 0..4 {
                    assert!(
                        (column[r] - at.hessian[(r, f)]).abs()
                            < 1e-6 * (1.0 + at.hessian[(r, f)].abs()),
                        "seed {seed}, entry ({r}, {f})"
                    );
                }
            }
        }
    }

    #[test]
    fn the_hessian_is_negative_definite_on_random_data_so_the_likelihood_is_concave() {
        for seed in 0..30 {
            let hessian = random_rows(seed, 40)
                .evaluate(&random_beta(1000 + seed))
                .hessian;

            assert!(hessian.symmetric_eigenvalues().iter().all(|&e| e < 0.0));
        }
    }

    #[test]
    fn with_only_an_intercept_the_fit_is_the_leaving_rate() {
        // Alice, Bob, Carol and Dan at P.S. 11 for one year: one leaves.
        let rows: Vec<PersonPeriod> = (0..4)
            .map(|teacher| PersonPeriod {
                teacher,
                tenure: 0,
                covariates: vec![],
                left: teacher == 1,
            })
            .collect();

        let fit = DiscreteHazard::new(vec![], "P.S. 11", &rows)
            .unwrap()
            .fit(&NewtonOptions::default())
            .unwrap();

        assert!(fit.estimate.converged);
        assert_eq!(fit.estimate.feature_names, [INTERCEPT]);
        assert!((fit.predict(&[]).unwrap() - 0.25).abs() < 1e-12);
        // The logit's variance at a rate p over n rows is 1 / (n p (1 - p)).
        assert!((fit.estimate.sigma_hat[(0, 0)] - 1.0 / (4.0 * 0.25 * 0.75)).abs() < 1e-9);
    }

    #[test]
    fn extreme_linear_predictors_stay_finite_and_inside_zero_one() {
        assert_eq!(logistic(800.0), 1.0);
        assert_eq!(logistic(-800.0), 0.0);
        assert!(log_likelihood(800.0, false).is_finite());
        assert!(log_likelihood(-800.0, true).is_finite());
        assert!((log_likelihood(0.0, true) - 0.5f64.ln()).abs() < 1e-15);
    }

    #[test]
    fn a_row_with_the_wrong_number_of_covariates_is_rejected() {
        let row = PersonPeriod {
            teacher: 0,
            tenure: 0,
            covariates: vec![1.0],
            left: false,
        };

        let err = DiscreteHazard::new(vec!["a".into(), "b".into()], "x", &[row]).unwrap_err();

        assert_eq!(
            err,
            SurvivalError::RaggedCovariates {
                expected: 2,
                found: 1
            }
        );
    }
}
