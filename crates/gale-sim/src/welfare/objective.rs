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
    /// Per teacher, each school acceptable to both sides with the pair's
    /// weight `wa * u_ij / sd_u + ws * v_ji / sd_v`, by school index.
    pub(super) acceptable: Vec<Vec<(usize, f64)>>,
}

impl WelfareObjective {
    /// Normalises each side's utilities over `instance`'s acceptable pairs
    /// and weights them. `utilities` must score every acceptable pair (the
    /// ones `instance` was built from do).
    pub fn new(
        instance: &Instance,
        utilities: &Utilities,
        weights: WelfareWeights,
    ) -> Result<Self, SimError> {
        instance.validate()?;
        let valid = |x: f64| x.is_finite() && x >= 0.0;
        if !valid(weights.applicant) || !valid(weights.school) {
            return Err(WelfareError::Weights.into());
        }
        if utilities.pairs.len() != instance.applicants {
            return Err(WelfareError::Teachers {
                utilities: utilities.pairs.len(),
                instance: instance.applicants,
            }
            .into());
        }

        // A pair is acceptable when it is on both lists.
        let listed_by: Vec<Vec<usize>> = instance
            .employer_prefs
            .iter()
            .map(|list| {
                let mut is: Vec<usize> = list.iter().map(|i| i.index()).collect();
                is.sort_unstable();
                is
            })
            .collect();
        let mut raw: Vec<Vec<(usize, f64, f64)>> = Vec::with_capacity(instance.applicants);
        for (i, list) in instance.applicant_prefs.iter().enumerate() {
            let mut row = Vec::with_capacity(list.len());
            for j in list.iter().map(|j| j.index()) {
                if listed_by[j].binary_search(&i).is_err() {
                    continue;
                }
                let pair = utilities.get(i, j).ok_or(WelfareError::MissingUtility {
                    teacher: i,
                    school: j,
                })?;
                row.push((j, pair.u, pair.v));
            }
            row.sort_unstable_by_key(|&(j, _, _)| j);
            raw.push(row);
        }

        let pairs = || raw.iter().flatten();
        let u_scale = unit_variance_scale(pairs().map(|&(_, u, _)| u));
        let v_scale = unit_variance_scale(pairs().map(|&(_, _, v)| v));
        let mut acceptable = Vec::with_capacity(raw.len());
        for (i, row) in raw.iter().enumerate() {
            let mut weighted = Vec::with_capacity(row.len());
            for &(j, u, v) in row {
                let w = weights.applicant * u * u_scale + weights.school * v * v_scale;
                cost(w).ok_or(WelfareError::Cost {
                    teacher: i,
                    school: j,
                })?;
                weighted.push((j, w));
            }
            acceptable.push(weighted);
        }
        Ok(Self {
            instance: instance.clone(),
            acceptable,
        })
    }

    /* Getters */

    /// Weighted, normalised utility of matching teacher `i` to school `j`,
    /// if the pair is acceptable to both.
    pub fn weight(&self, i: usize, j: usize) -> Option<f64> {
        let row = self.acceptable.get(i)?;
        let k = row.binary_search_by_key(&j, |&(school, _)| school).ok()?;
        Some(row[k].1)
    }

    /// Welfare of `matching`: the sum of [`WelfareObjective::weight`] over
    /// its matched pairs (a pair that is not acceptable adds nothing).
    pub fn welfare(&self, matching: &Matching) -> f64 {
        matching
            .applicant_assignments()
            .iter()
            .enumerate()
            .filter_map(|(i, school)| school.and_then(|j| self.weight(i, j.index())))
            .sum()
    }
}

/// Integer cost of a pair of weight `w`: `w` times [`COST_SCALE`], rounded;
/// `None` if that is not finite or exceeds the largest safe cost.
pub(super) fn cost(w: f64) -> Option<i64> {
    let scaled = (w * COST_SCALE).round();
    (scaled.is_finite() && scaled.abs() <= MAX_COST).then_some(scaled as i64)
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
