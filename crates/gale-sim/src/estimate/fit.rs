//! Fitting a conditional logit: the estimate, its covariance (plain and
//! clustered), and what it was estimated on.

use std::collections::BTreeMap;

use nalgebra::{DMatrix, DVector};

use super::logit::ConditionalLogit;
use super::newton::{maximize, NewtonOptions, Objective};
use super::EstimateError;

/// A fitted conditional logit.
#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    /// Maximum-likelihood coefficients, one per feature.
    pub beta_hat: DVector<f64>,
    /// Their covariance: the inverse observed information `(-H)^-1`.
    pub sigma_hat: DMatrix<f64>,
    /// Their covariance clustered by the situations' clusters (sandwich,
    /// with the CR1 factor `G / (G - 1)`); `None` with fewer than two
    /// clusters.
    pub sigma_cluster: Option<DMatrix<f64>>,
    /// Log-likelihood at `beta_hat`.
    pub loglik: f64,
    /// Whether Newton converged.
    pub converged: bool,
    /// Newton steps taken.
    pub steps: usize,
    /// How the choice sets were drawn, as recorded by the caller.
    pub choice_set: String,
    /// What each coefficient is for.
    pub feature_names: Vec<String>,
    /// [`feature_hash`] of `feature_names`: estimates with equal hashes have
    /// coefficients in the same order and meaning.
    pub feature_hash: u64,
}

impl ConditionalLogit {
    /// Maximum-likelihood fit by Newton–Raphson from `beta = 0`.
    pub fn fit(&self, options: &NewtonOptions) -> Result<Estimate, EstimateError> {
        let newton = maximize(self, DVector::zeros(self.dim()), options)?;
        let sigma_hat = (-&newton.evaluation.hessian)
            .try_inverse()
            .ok_or(EstimateError::NotNegativeDefinite { step: newton.steps })?;
        let sigma_cluster = self.clustered(&newton.theta, &sigma_hat);
        Ok(Estimate {
            beta_hat: newton.theta,
            sigma_hat,
            sigma_cluster,
            loglik: newton.evaluation.value,
            converged: newton.converged,
            steps: newton.steps,
            choice_set: self.choice_set.clone(),
            feature_names: self.feature_names.clone(),
            feature_hash: feature_hash(&self.feature_names),
        })
    }

    /// The sandwich `Sigma (sum_g s_g s_g') Sigma * G / (G - 1)`, where `s_g`
    /// is cluster `g`'s summed score.
    fn clustered(&self, beta: &DVector<f64>, sigma: &DMatrix<f64>) -> Option<DMatrix<f64>> {
        let k = self.dim();
        let mut by_cluster: BTreeMap<u32, DVector<f64>> = BTreeMap::new();
        for (cluster, score) in self.scores(beta) {
            *by_cluster
                .entry(cluster)
                .or_insert_with(|| DVector::zeros(k)) += score;
        }
        let g = by_cluster.len() as f64;
        if g < 2.0 {
            return None;
        }
        let meat = by_cluster
            .values()
            .fold(DMatrix::zeros(k, k), |m, s| m + s * s.transpose());
        Some(sigma * meat * sigma * (g / (g - 1.0)))
    }
}

impl Estimate {
    /* Getters */

    /// Standard errors from `sigma_hat`.
    pub fn se(&self) -> DVector<f64> {
        self.sigma_hat.diagonal().map(f64::sqrt)
    }

    /// Clustered standard errors from `sigma_cluster`.
    pub fn se_cluster(&self) -> Option<DVector<f64>> {
        self.sigma_cluster
            .as_ref()
            .map(|s| s.diagonal().map(f64::sqrt))
    }
}

/// FNV-1a (64-bit) of the feature names in order, each ended by a NUL.
///
/// Stable across builds and platforms, unlike `std`'s hasher, so it can be
/// stored next to an estimate and compared later.
pub fn feature_hash(names: &[String]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in names.iter().flat_map(|n| n.bytes().chain([0])) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn the_feature_hash_changes_with_order_and_spelling_but_not_between_runs() {
        let teacher_side = feature_hash(&names(&["distance", "same_borough"]));

        assert_eq!(
            teacher_side,
            feature_hash(&names(&["distance", "same_borough"]))
        );
        assert_ne!(
            teacher_side,
            feature_hash(&names(&["same_borough", "distance"]))
        );
        assert_ne!(
            teacher_side,
            feature_hash(&names(&["distances", "ame_borough"]))
        );
        // Pinned: the hash is stored with estimates, so it must never drift.
        assert_eq!(feature_hash(&[]), 0xcbf2_9ce4_8422_2325);
    }
}
