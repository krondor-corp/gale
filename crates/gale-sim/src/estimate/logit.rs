//! The conditional logit log-likelihood (McFadden) with an outside option.
//!
//! Chooser `i` values option `j` at `u_ij = x_ij' beta + eps_ij`, `eps`
//! Gumbel, and the outside option at `eps_i0` (utility normalised to 0). The
//! chosen option's probability is the softmax of `x_ij' beta` over the
//! choice set, the outside option's term being `exp(0)`. Summed over
//! situations, the log of it is globally concave in `beta`.

use nalgebra::{DMatrix, DVector};

use super::newton::{Evaluation, Objective};
use super::situation::ChoiceSituation;
use super::EstimateError;

/// Conditional logit over a set of choice situations, all with the same
/// named features.
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionalLogit {
    pub(crate) feature_names: Vec<String>,
    pub(crate) choice_set: String,
    pub(crate) situations: Vec<ChoiceSituation>,
}

impl ConditionalLogit {
    /// The model of `situations`, whose option rows hold `feature_names` in
    /// that order; `choice_set` records, in words, how the choice sets were
    /// drawn (who was considered, what the outside option means).
    pub fn new(
        feature_names: Vec<String>,
        choice_set: impl Into<String>,
        situations: Vec<ChoiceSituation>,
    ) -> Result<Self, EstimateError> {
        let k = feature_names.len();
        if k == 0 {
            return Err(EstimateError::NoFeatures);
        }
        if situations.is_empty() {
            return Err(EstimateError::NoSituations);
        }
        if let Some(found) = situations
            .iter()
            .filter_map(|s| s.width())
            .find(|&w| w != k)
        {
            return Err(EstimateError::RaggedOptions { expected: k, found });
        }
        Ok(Self {
            feature_names,
            choice_set: choice_set.into(),
            situations,
        })
    }

    /* Getters */

    /// Each situation's cluster and score (gradient of its log-likelihood
    /// term) at `beta`.
    pub(crate) fn scores(&self, beta: &DVector<f64>) -> Vec<(u32, DVector<f64>)> {
        let k = self.dim();
        let mut probabilities = Vec::new();
        self.situations
            .iter()
            .map(|s| {
                softmax(s, beta, &mut probabilities);
                let mut score = vec![0.0; k];
                if let Some(c) = s.chosen() {
                    score.copy_from_slice(s.row(c, k));
                }
                for (a, &p) in probabilities.iter().enumerate() {
                    for (g, x) in score.iter_mut().zip(s.row(a, k)) {
                        *g -= p * x;
                    }
                }
                (s.cluster(), DVector::from_vec(score))
            })
            .collect()
    }
}

impl Objective for ConditionalLogit {
    fn dim(&self) -> usize {
        self.feature_names.len()
    }

    fn evaluate(&self, beta: &DVector<f64>) -> Evaluation {
        // Plain slices, not nalgebra, in the loop over situations: this is
        // the hot path, and it must be quick in unoptimised test builds too.
        let k = self.dim();
        let mut value = 0.0;
        let mut gradient = vec![0.0; k];
        let mut hessian = vec![0.0; k * k];
        let mut probabilities = Vec::new();
        let mut mean = vec![0.0; k];
        for s in &self.situations {
            value += softmax(s, beta, &mut probabilities);
            // Score: chosen row minus the probability-weighted mean row;
            // Hessian: minus the probability-weighted covariance of rows
            // (the outside option's row being zero). Lower triangle only.
            mean.fill(0.0);
            for (a, &p) in probabilities.iter().enumerate() {
                let x = s.row(a, k);
                for r in 0..k {
                    let px = p * x[r];
                    mean[r] += px;
                    for c in 0..=r {
                        hessian[r * k + c] -= px * x[c];
                    }
                }
            }
            for r in 0..k {
                for c in 0..=r {
                    hessian[r * k + c] += mean[r] * mean[c];
                }
                gradient[r] -= mean[r];
            }
            if let Some(c) = s.chosen() {
                for (g, x) in gradient.iter_mut().zip(s.row(c, k)) {
                    *g += x;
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
        let mut probabilities = Vec::new();
        self.situations
            .iter()
            .map(|s| softmax(s, beta, &mut probabilities))
            .sum()
    }
}

/// Fills `probabilities` with the choice probability of each inside option
/// of `s` at `beta`, and returns the log-probability of the option chosen.
fn softmax(s: &ChoiceSituation, beta: &DVector<f64>, probabilities: &mut Vec<f64>) -> f64 {
    let beta = beta.as_slice();
    let k = beta.len();
    probabilities.clear();
    probabilities.extend((0..s.options()).map(|a| {
        s.row(a, k)
            .iter()
            .zip(beta)
            .map(|(x, b)| x * b)
            .sum::<f64>()
    }));
    // Log-sum-exp over the inside utilities and the outside option's 0.
    let top = probabilities.iter().copied().fold(0.0, f64::max);
    let chosen = s.chosen().map_or(0.0, |c| probabilities[c]);
    let mut total = (-top).exp();
    for v in probabilities.iter_mut() {
        *v = (*v - top).exp();
        total += *v;
    }
    for p in probabilities.iter_mut() {
        *p /= total;
    }
    chosen - top - total.ln()
}

#[cfg(test)]
mod tests {
    use rand::{RngExt, SeedableRng};
    use rand_chacha::ChaCha8Rng;

    use super::*;

    const K: usize = 4;

    /// Teachers each choosing among 1-6 random vacancies or staying put,
    /// with random (not model-drawn) choices: concavity holds for any data.
    fn random_teachers(seed: u64, situations: usize) -> ConditionalLogit {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let situations = (0..situations)
            .map(|i| {
                let n = rng.random_range(1..=6);
                let options: Vec<Vec<f64>> = (0..n)
                    .map(|_| (0..K).map(|_| rng.random_range(-2.0..2.0)).collect())
                    .collect();
                let chosen = rng.random_range(0..=n);
                ChoiceSituation::new(&options, (chosen < n).then_some(chosen), i as u32).unwrap()
            })
            .collect();
        let names = (0..K).map(|f| format!("x{f}")).collect();
        ConditionalLogit::new(names, "random", situations).unwrap()
    }

    fn random_beta(seed: u64) -> DVector<f64> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        DVector::from_fn(K, |_, _| rng.random_range(-1.5..1.5))
    }

    #[test]
    fn the_gradient_matches_central_finite_differences_of_the_log_likelihood() {
        for seed in 0..10 {
            let model = random_teachers(seed, 40);
            let beta = random_beta(100 + seed);
            let analytic = model.evaluate(&beta).gradient;

            for f in 0..K {
                let h = 1e-5;
                let mut up = beta.clone();
                let mut down = beta.clone();
                up[f] += h;
                down[f] -= h;
                let numeric = (model.value(&up) - model.value(&down)) / (2.0 * h);
                assert!(
                    (numeric - analytic[f]).abs() < 1e-6 * (1.0 + analytic[f].abs()),
                    "seed {seed}, feature {f}: {numeric} vs {}",
                    analytic[f]
                );
            }
        }
    }

    #[test]
    fn the_hessian_matches_finite_differences_of_the_gradient() {
        for seed in 0..10 {
            let model = random_teachers(seed, 40);
            let beta = random_beta(100 + seed);
            let analytic = model.evaluate(&beta).hessian;

            for f in 0..K {
                let h = 1e-5;
                let mut up = beta.clone();
                let mut down = beta.clone();
                up[f] += h;
                down[f] -= h;
                let column =
                    (model.evaluate(&up).gradient - model.evaluate(&down).gradient) / (2.0 * h);
                for r in 0..K {
                    assert!(
                        (column[r] - analytic[(r, f)]).abs()
                            < 1e-6 * (1.0 + analytic[(r, f)].abs()),
                        "seed {seed}, entry ({r}, {f})"
                    );
                }
            }
        }
    }

    #[test]
    fn the_hessian_is_negative_definite_on_random_data_so_the_likelihood_is_concave() {
        for seed in 0..50 {
            let model = random_teachers(seed, 30);
            let hessian = model.evaluate(&random_beta(1000 + seed)).hessian;

            let eigenvalues = hessian.symmetric_eigenvalues();
            assert!(
                eigenvalues.iter().all(|&e| e < 0.0),
                "seed {seed}: eigenvalues {eigenvalues}"
            );
        }
    }

    #[test]
    fn the_value_shortcut_agrees_with_the_full_evaluation() {
        let model = random_teachers(7, 25);
        let beta = random_beta(8);

        assert!((model.value(&beta) - model.evaluate(&beta).value).abs() < 1e-12);
    }

    #[test]
    fn staying_put_among_two_equal_vacancies_has_probability_one_third() {
        // Alice sees P.S. 11 and P.S. 42, both valued at 0 like staying put.
        let alice = ChoiceSituation::new(&[vec![1.0], vec![-1.0]], None, 0).unwrap();
        let model = ConditionalLogit::new(vec!["x".into()], "toy", vec![alice]).unwrap();

        let value = model.value(&DVector::from_element(1, 0.0));

        assert!((value - (1.0f64 / 3.0).ln()).abs() < 1e-15);
    }
}
