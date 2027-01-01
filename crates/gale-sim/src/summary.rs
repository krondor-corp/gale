//! Metrics over many draws: a mean and a 95% interval per measure.
//!
//! Every sum runs over draws in draw-index order, one after another, so the
//! same draws give the same bits however many threads produced them.

use serde::Serialize;

use crate::metrics::{Comparison, Metrics};

/// The mean of a measure over draws, and a 95% confidence interval for it
/// (normal approximation: mean ± 1.96 standard errors; a single draw, or
/// draws that all agree, give a zero-width interval).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MeanInterval {
    pub mean: f64,
    pub lo: f64,
    pub hi: f64,
}

/// Each [`Metrics`] field as an [`MeanInterval`] over draws. For a delta, each is
/// the per-draw difference policy − baseline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricsSummary {
    pub placed_pct: MeanInterval,
    pub hts_fill_pct: MeanInterval,
    pub other_fill_pct: MeanInterval,
    pub welfare: MeanInterval,
    pub welfare_normalized: MeanInterval,
    pub blocking_pairs: MeanInterval,
    pub differ_from_applicant_opt: MeanInterval,
}

/// [`Comparison`] over draws: each matching's [`MetricsSummary`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComparisonSummary {
    pub applicant_opt: MetricsSummary,
    pub school_opt: MetricsSummary,
    /// Present only if every draw solved for welfare-max (see
    /// `MonteCarlo::welfare_max`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub welfare_max: Option<MetricsSummary>,
}

impl ComparisonSummary {
    /// Summarizes `draws`, in order; `None` for no draws.
    pub fn of(draws: &[Comparison]) -> Option<Self> {
        Self::combine(draws, draws, |_, m| MetricsSummary::of(m))
    }

    /// Summarizes `policy[d] − baseline[d]` for each draw `d`; `None` for
    /// no draws.
    pub fn of_deltas(baseline: &[Comparison], policy: &[Comparison]) -> Option<Self> {
        Self::combine(baseline, policy, MetricsSummary::of_deltas)
    }

    fn combine(
        baseline: &[Comparison],
        policy: &[Comparison],
        summarize: impl Fn(&[Metrics], &[Metrics]) -> Option<MetricsSummary>,
    ) -> Option<Self> {
        let pick = |draws: &[Comparison], f: fn(&Comparison) -> Option<&Metrics>| {
            draws
                .iter()
                .map(|c| f(c).cloned())
                .collect::<Option<Vec<_>>>()
        };
        let by = |f: fn(&Comparison) -> Option<&Metrics>| {
            summarize(&pick(baseline, f)?, &pick(policy, f)?)
        };
        Some(Self {
            applicant_opt: by(|c| Some(&c.applicant_opt))?,
            school_opt: by(|c| Some(&c.school_opt))?,
            welfare_max: by(|c| c.welfare_max.as_ref()),
        })
    }
}

impl MeanInterval {
    /// The estimate of `values`, summed in order; `None` for no values.
    pub fn of(values: &[f64]) -> Option<Self> {
        if values.is_empty() {
            return None;
        }
        let n = values.len() as f64;
        let mean = values.iter().fold(0.0, |sum, x| sum + x) / n;
        let half = if values.len() < 2 {
            0.0
        } else {
            let squares = values
                .iter()
                .fold(0.0, |sum, x| sum + (x - mean) * (x - mean));
            1.96 * (squares / (n - 1.0) / n).sqrt()
        };
        Some(Self {
            mean,
            lo: mean - half,
            hi: mean + half,
        })
    }
}

impl MetricsSummary {
    /// Summarizes `draws`, in order; `None` for no draws.
    pub fn of(draws: &[Metrics]) -> Option<Self> {
        Self::of_fields(draws.iter().map(fields))
    }

    /// Summarizes `policy[d] − baseline[d]` for each draw `d`; `None` for
    /// no draws.
    pub fn of_deltas(baseline: &[Metrics], policy: &[Metrics]) -> Option<Self> {
        Self::of_fields(
            baseline
                .iter()
                .zip(policy)
                .map(|(b, p)| std::array::from_fn(|k| fields(p)[k] - fields(b)[k])),
        )
    }

    fn of_fields(draws: impl Iterator<Item = [f64; 7]>) -> Option<Self> {
        let mut columns: [Vec<f64>; 7] = Default::default();
        for row in draws {
            for (column, value) in columns.iter_mut().zip(row) {
                column.push(value);
            }
        }
        let [placed, hts, other, welfare, normalized, blocking, differ] = columns;
        Some(Self {
            placed_pct: MeanInterval::of(&placed)?,
            hts_fill_pct: MeanInterval::of(&hts)?,
            other_fill_pct: MeanInterval::of(&other)?,
            welfare: MeanInterval::of(&welfare)?,
            welfare_normalized: MeanInterval::of(&normalized)?,
            blocking_pairs: MeanInterval::of(&blocking)?,
            differ_from_applicant_opt: MeanInterval::of(&differ)?,
        })
    }
}

/// A [`Metrics`] as numbers, in [`MetricsSummary`] field order.
fn fields(m: &Metrics) -> [f64; 7] {
    [
        m.placed_pct,
        m.hts_fill_pct,
        m.other_fill_pct,
        m.welfare,
        m.welfare_normalized,
        m.blocking_pairs,
        m.differ_from_applicant_opt as f64,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(pct: f64) -> Metrics {
        Metrics {
            placed_pct: pct,
            hts_fill_pct: 0.0,
            other_fill_pct: 0.0,
            welfare: 0.0,
            welfare_normalized: 0.0,
            blocking_pairs: 0.0,
            differ_from_applicant_opt: 0,
        }
    }

    #[test]
    fn one_draw_has_a_zero_width_interval_and_none_has_no_estimate() {
        assert_eq!(
            MeanInterval::of(&[3.0]),
            Some(MeanInterval {
                mean: 3.0,
                lo: 3.0,
                hi: 3.0
            })
        );
        assert_eq!(MeanInterval::of(&[]), None);
    }

    #[test]
    fn the_interval_is_the_mean_plus_or_minus_1_96_standard_errors() {
        // [1, 2, 3]: mean 2, sample standard deviation 1, standard error 1/√3.
        let e = MeanInterval::of(&[1.0, 2.0, 3.0]).unwrap();
        assert_eq!(e.mean, 2.0);
        let half = 1.96 / 3f64.sqrt();
        assert!((e.hi - 2.0 - half).abs() < 1e-12);
        assert!((2.0 - e.lo - half).abs() < 1e-12);
    }

    #[test]
    fn a_policy_that_places_alice_in_every_draw_shows_a_steady_delta() {
        // Baseline places 50% or 60% by draw; the policy adds 10 points to
        // each, so the delta has no spread even though the levels do.
        let baseline = [placed(50.0), placed(60.0)];
        let policy = [placed(60.0), placed(70.0)];

        let delta = MetricsSummary::of_deltas(&baseline, &policy).unwrap();

        assert_eq!(delta.placed_pct.mean, 10.0);
        assert_eq!(delta.placed_pct.lo, delta.placed_pct.hi);
        let level = MetricsSummary::of(&policy).unwrap();
        assert!(level.placed_pct.hi > level.placed_pct.lo);
    }
}
