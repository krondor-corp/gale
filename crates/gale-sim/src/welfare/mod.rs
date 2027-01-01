//! Welfare-max: the feasible matching with the highest weighted total
//! utility, `wa * sum u_ij + ws * sum v_ji` over matched pairs.
//!
//! It is not deferred acceptance, and not stable in general: a what-if sets
//! it beside the two stable matchings to show what stability costs. Its
//! blocking pairs are data (`is_stable` reports them), never errors.
//!
//! # Utilities are normalised per side
//!
//! Raw teacher and school utilities are on different scales, so before
//! weighting each side is divided by its standard deviation over the
//! acceptable pairs (those on both sides' lists in the [`Instance`]),
//! giving it unit variance there. Utilities are scaled, not centred: a
//! shift would change the value of matching one more pair. A side whose
//! acceptable utilities are all equal (or that has none) is left unscaled.
//!
//! # Solved exactly as min-cost flow
//!
//! It is a transportation problem: each teacher is a supply of one unit,
//! with an arc to each school acceptable to both (capacity 1, cost `-w_ij`)
//! and one straight to the sink (capacity 1, cost 0: staying unplaced); each
//! school has an arc to the sink (capacity = seats). Shortest augmenting
//! paths (the Hungarian algorithm's scheme, teacher by teacher in index
//! order) solve it exactly on integer costs `round(w_ij * COST_SCALE)`, so
//! the result is optimal for the rounded weights and within
//! `matched_pairs / COST_SCALE` of the real optimum. Nodes and arcs are
//! added in a fixed order (teachers, then schools, by index), so ties are
//! broken the same way on every run.
//!
//! Each teacher is one Dijkstra search that stops at the sink, so it costs
//! what it touches: short when the teacher finds a free seat, longer when it
//! has to displace others along a chain. The worst case is
//! `O(teachers * pairs * log(teachers + schools))`.

mod flow;
mod objective;
mod solve;

use std::str::FromStr;

use gale_engine::Matching;
use serde::Serialize;
use thiserror::Error;

pub use objective::WelfareObjective;

/// Integer costs are weighted, normalised utilities times this: one
/// millionth of a standard deviation is the finest difference the solver
/// sees.
pub const COST_SCALE: f64 = 1_000_000.0;

/// Largest integer arc cost; with it, no path sum overflows `i64` below
/// about four million nodes.
const MAX_COST: f64 = (1u64 << 40) as f64;

/// How much each side's (normalised) utility counts in welfare.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WelfareWeights {
    /// Weight of teachers' utility `u_ij` (`wa`).
    pub applicant: f64,
    /// Weight of schools' utility `v_ji` (`ws`).
    pub school: f64,
}

impl Default for WelfareWeights {
    /// Both sides count equally: `1,1`.
    fn default() -> Self {
        Self {
            applicant: 1.0,
            school: 1.0,
        }
    }
}

impl WelfareWeights {
    /// Whether both weights are finite and non-negative.
    pub fn is_valid(&self) -> bool {
        let valid = |w: f64| w.is_finite() && w >= 0.0;
        valid(self.applicant) && valid(self.school)
    }
}

/// Parses `a,s`: the applicant weight, then the school weight, such as
/// `1,1` or `2,0.5`.
impl FromStr for WelfareWeights {
    type Err = WelfareError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parse = |w: &str| w.trim().parse::<f64>().ok();
        let weights = match s.split_once(',') {
            Some((a, s)) => parse(a)
                .zip(parse(s))
                .map(|(applicant, school)| Self { applicant, school }),
            None => None,
        };
        weights
            .filter(Self::is_valid)
            .ok_or_else(|| WelfareError::ParseWeights(s.to_string()))
    }
}

/// Why a welfare objective could not be set up.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WelfareError {
    #[error("welfare weights must be finite and non-negative")]
    Weights,

    #[error("expected welfare weights `a,s` (two finite, non-negative numbers), got `{0}`")]
    ParseWeights(String),

    #[error("utilities score {utilities} teachers but the instance has {instance}")]
    Teachers { utilities: usize, instance: usize },

    #[error(
        "teacher {teacher} and school {school} are acceptable to each other but have no utility"
    )]
    MissingUtility { teacher: usize, school: usize },

    #[error("teacher {teacher} and school {school} have a weighted utility that is not finite or too large to scale")]
    Cost { teacher: usize, school: usize },
}

/// A welfare-maximising matching and its welfare.
#[derive(Debug, Clone, PartialEq)]
pub struct WelfareMax {
    pub matching: Matching,
    /// Weighted, normalised welfare of `matching` (see [`WelfareObjective`]).
    pub welfare: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_read_applicant_then_school() {
        assert_eq!(
            "2, 0.5".parse::<WelfareWeights>(),
            Ok(WelfareWeights {
                applicant: 2.0,
                school: 0.5,
            })
        );
        assert_eq!(
            "1,1".parse::<WelfareWeights>(),
            Ok(WelfareWeights::default())
        );
    }

    #[test]
    fn one_weight_a_negative_weight_or_a_word_is_an_error() {
        for bad in ["1", "1,-1", "one,1", "1,inf", ""] {
            assert_eq!(
                bad.parse::<WelfareWeights>(),
                Err(WelfareError::ParseWeights(bad.to_string())),
                "{bad}"
            );
        }
    }
}
