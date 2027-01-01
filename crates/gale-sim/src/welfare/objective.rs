//! The welfare objective: each side's utilities normalised to unit variance
//! over the acceptable pairs, then weighted.

use gale_engine::{Instance, Matching};

use super::{WelfareError, WelfareWeights, COST_SCALE, MAX_COST};
use crate::metrics::SimError;
use crate::pipeline::Utilities;

/// The welfare of any matching of an [`Instance`] under given weights.
#[derive(Debug, Clone, PartialEq)]
pub struct WelfareObjective {
    pub(super) instance: Instance,
    /// `w[i][j] = wa * u_ij / sd_u + ws * v_ji / sd_v`, for every pair.
    w: Vec<Vec<f64>>,
    /// Schools acceptable to each teacher and to which the teacher is
    /// acceptable, in index order.
    pub(super) acceptable: Vec<Vec<usize>>,
}

impl WelfareObjective {
    /// Normalises each side's utilities over `instance`'s acceptable pairs
    /// and weights them.
    pub fn new(
        instance: &Instance,
        utilities: &Utilities,
        weights: WelfareWeights,
    ) -> Result<Self, SimError> {
        instance.validate()?;
        let (teachers, schools) = (instance.applicants, instance.employers);
        let valid = |x: f64| x.is_finite() && x >= 0.0;
        if !valid(weights.applicant) || !valid(weights.school) {
            return Err(WelfareError::Weights.into());
        }
        let (u, v) = (&utilities.u, &utilities.v);
        if u.len() != teachers
            || v.len() != schools
            || u.iter().any(|row| row.len() != schools)
            || v.iter().any(|row| row.len() != teachers)
        {
            return Err(WelfareError::UtilitiesShape { teachers, schools }.into());
        }

        // A pair is acceptable when it is on both lists.
        let mut listed_by_school = vec![vec![false; schools]; teachers];
        for (j, list) in instance.employer_prefs.iter().enumerate() {
            for i in list {
                listed_by_school[i.index()][j] = true;
            }
        }
        let acceptable: Vec<Vec<usize>> = instance
            .applicant_prefs
            .iter()
            .enumerate()
            .map(|(i, list)| {
                let mut js: Vec<usize> = list
                    .iter()
                    .map(|j| j.index())
                    .filter(|&j| listed_by_school[i][j])
                    .collect();
                js.sort_unstable();
                js
            })
            .collect();

        let pairs = || {
            acceptable
                .iter()
                .enumerate()
                .flat_map(|(i, js)| js.iter().map(move |&j| (i, j)))
        };
        let u_scale = unit_variance_scale(pairs().map(|(i, j)| u[i][j]));
        let v_scale = unit_variance_scale(pairs().map(|(i, j)| v[j][i]));
        let w = (0..teachers)
            .map(|i| {
                (0..schools)
                    .map(|j| {
                        weights.applicant * u[i][j] * u_scale + weights.school * v[j][i] * v_scale
                    })
                    .collect()
            })
            .collect();

        let objective = Self {
            instance: instance.clone(),
            w,
            acceptable,
        };
        for (i, js) in objective.acceptable.iter().enumerate() {
            for &j in js {
                objective.cost(i, j)?;
            }
        }
        Ok(objective)
    }

    /* Getters */

    /// Weighted, normalised utility of matching teacher `i` to school `j`.
    pub fn weight(&self, i: usize, j: usize) -> f64 {
        self.w[i][j]
    }

    /// Welfare of `matching`: the sum of [`WelfareObjective::weight`] over
    /// its matched pairs.
    pub fn welfare(&self, matching: &Matching) -> f64 {
        matching
            .applicant_assignments()
            .iter()
            .enumerate()
            .filter_map(|(i, school)| school.map(|j| self.w[i][j.index()]))
            .sum()
    }

    /// Integer cost of pair `(i, j)`: its weight times [`COST_SCALE`], rounded.
    pub(super) fn cost(&self, i: usize, j: usize) -> Result<i64, WelfareError> {
        let scaled = (self.w[i][j] * COST_SCALE).round();
        if scaled.is_finite() && scaled.abs() <= MAX_COST {
            Ok(scaled as i64)
        } else {
            Err(WelfareError::Cost {
                teacher: i,
                school: j,
            })
        }
    }
}

/// `1 / sd` of `values` (population standard deviation), or 1 when they are
/// empty, all equal, or not finite.
fn unit_variance_scale(values: impl Iterator<Item = f64> + Clone) -> f64 {
    let n = values.clone().count() as f64;
    if n == 0.0 {
        return 1.0;
    }
    let mean = values.clone().sum::<f64>() / n;
    let var = values.map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    let sd = var.sqrt();
    if sd.is_finite() && sd > 0.0 {
        1.0 / sd
    } else {
        1.0
    }
}
