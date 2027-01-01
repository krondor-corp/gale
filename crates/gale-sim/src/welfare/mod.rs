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
//! It is a transportation problem: source to each teacher (capacity 1), each
//! teacher to each school acceptable to both (capacity 1, cost `-w_ij`), each
//! teacher straight to the sink (capacity 1, cost 0: staying unplaced), and
//! each school to the sink (capacity = seats). Successive shortest paths
//! solve it exactly on integer costs `round(w_ij * COST_SCALE)`, so the
//! result is optimal for the rounded weights and within
//! `matched_pairs / COST_SCALE` of the real optimum. Nodes and arcs are
//! added in a fixed order (teachers, then schools, by index), so ties are
//! broken the same way on every run.
//!
//! Each teacher is one augmentation, a Dijkstra over the network:
//! `O(teachers * pairs * log(teachers + schools))` in all.

mod flow;

use gale_engine::{EmployerId, Instance, Matching};
use thiserror::Error;

use crate::metrics::SimError;
use crate::pipeline::Utilities;
use flow::Network;

/// Integer costs are weighted, normalised utilities times this: one
/// millionth of a standard deviation is the finest difference the solver
/// sees.
pub const COST_SCALE: f64 = 1_000_000.0;

/// Largest integer arc cost; with it, no path sum overflows `i64` below
/// about four million nodes.
const MAX_COST: f64 = (1u64 << 40) as f64;

/// How much each side's (normalised) utility counts in welfare.
#[derive(Debug, Clone, Copy, PartialEq)]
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

/// Why a welfare objective could not be set up.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WelfareError {
    #[error("welfare weights must be finite and non-negative")]
    Weights,

    #[error("utilities do not cover the instance's {teachers} teachers and {schools} schools")]
    UtilitiesShape { teachers: usize, schools: usize },

    #[error("teacher {teacher} and school {school} have a weighted utility that is not finite or too large to scale")]
    Cost { teacher: usize, school: usize },
}

/// The welfare of any matching of an [`Instance`] under given weights.
#[derive(Debug, Clone, PartialEq)]
pub struct WelfareObjective {
    instance: Instance,
    /// `w[i][j] = wa * u_ij / sd_u + ws * v_ji / sd_v`, for every pair.
    w: Vec<Vec<f64>>,
    /// Schools acceptable to each teacher and to which the teacher is
    /// acceptable, in index order.
    acceptable: Vec<Vec<usize>>,
}

/// A welfare-maximising matching and its welfare.
#[derive(Debug, Clone, PartialEq)]
pub struct WelfareMax {
    pub matching: Matching,
    /// Weighted, normalised welfare of `matching` (see [`WelfareObjective`]).
    pub welfare: f64,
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

    /// The feasible matching of highest welfare: every teacher at a school
    /// acceptable to both or unplaced, no school over its seats.
    pub fn solve(&self) -> Result<WelfareMax, SimError> {
        let (teachers, schools) = (self.instance.applicants, self.instance.employers);
        let source = 0;
        let teacher_node = |i: usize| 1 + i;
        let school_node = |j: usize| 1 + teachers + j;
        let sink = 1 + teachers + schools;

        let mut net = Network::new(sink + 1);
        let mut pair_arcs = Vec::with_capacity(teachers);
        for i in 0..teachers {
            net.add_arc(source, teacher_node(i), 1, 0);
            let arcs: Vec<(usize, usize)> = self.acceptable[i]
                .iter()
                .map(|&j| {
                    let cost = self.cost(i, j).expect("costs are checked in new");
                    (j, net.add_arc(teacher_node(i), school_node(j), 1, -cost))
                })
                .collect();
            net.add_arc(teacher_node(i), sink, 1, 0);
            pair_arcs.push(arcs);
        }
        for (j, &seats) in self.instance.capacity.iter().enumerate() {
            net.add_arc(school_node(j), sink, i64::from(seats), 0);
        }
        net.min_cost_max_flow(source, sink);

        let assignments = pair_arcs
            .iter()
            .map(|arcs| {
                arcs.iter()
                    .find(|&&(_, arc)| net.flow(arc) > 0)
                    .map(|&(j, _)| EmployerId::new(j as u32))
            })
            .collect();
        let matching = Matching::from_assignments(&self.instance, assignments)?;
        let welfare = self.welfare(&matching);
        Ok(WelfareMax { matching, welfare })
    }

    /// Integer cost of pair `(i, j)`: its weight times [`COST_SCALE`], rounded.
    fn cost(&self, i: usize, j: usize) -> Result<i64, WelfareError> {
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
