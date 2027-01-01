//! A parameter sweep: a grid of [`PolicyDelta`]s, each run on the same draws.
//!
//! An [`Axis`] is one policy key and the values it takes, parsed from
//! `hts_bonus=0:4:0.5` (start, stop, step; both ends included) or
//! `excessed_priority=none,first` (a list). A [`Grid`] is the cartesian
//! product of its axes, the first axis varying slowest. Every point is run
//! with the same [`MonteCarlo`] seed, so the draws' taste noise is common
//! to all points and the differences between points come from the policy
//! alone.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::metrics::SimError;
use crate::policy::{Override, Policy, PolicyDelta, PolicyError};
use crate::runner::{MonteCarlo, Run};
use crate::world::World;

/// The most points a grid may have.
pub const MAX_POINTS: usize = 1_000;

/// One value an axis takes: a number for a numeric knob, else text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Level {
    Number(f64),
    Text(String),
}

/// One swept key and the overrides it takes, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    /// The policy key, such as `hts_bonus`.
    pub name: String,
    /// The text it was parsed from, such as `hts_bonus=0:4:0.5`.
    pub spec: String,
    pub levels: Vec<(Level, Override)>,
}

/// The cartesian product of some axes.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    axes: Vec<Axis>,
}

/// One point of a grid: a level of every axis, and the delta they make.
#[derive(Debug, Clone, PartialEq)]
pub struct GridPoint {
    /// One level per axis, in the grid's axis order.
    pub levels: Vec<Level>,
    pub delta: PolicyDelta,
}

/// A sweep axis or grid that cannot be built.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum SweepError {
    #[error("expected `name=start:stop:step` or `name=a,b,…`, got `{0}`")]
    Syntax(String),

    #[error("invalid range in `{spec}`: {reason}")]
    Range { spec: String, reason: &'static str },

    #[error(transparent)]
    Policy(#[from] PolicyError),

    #[error("`{0}` is swept twice")]
    Duplicate(String),

    #[error("a sweep needs at least one `--param`")]
    Empty,

    #[error("the grid has {0} points; at most {MAX_POINTS} are allowed")]
    TooLarge(usize),
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // `{:?}` keeps a decimal point: 0.0, 0.5, 4.0.
            Level::Number(x) => write!(f, "{x:?}"),
            Level::Text(s) => f.write_str(s),
        }
    }
}

impl FromStr for Axis {
    type Err = SweepError;

    fn from_str(spec: &str) -> Result<Self, Self::Err> {
        let (name, values) = spec
            .split_once('=')
            .map(|(n, v)| (n.trim(), v.trim()))
            .filter(|(n, v)| !n.is_empty() && !v.is_empty())
            .ok_or_else(|| SweepError::Syntax(spec.to_string()))?;
        let levels = if values.contains(':') {
            range(spec, values)?
                .into_iter()
                .map(Level::Number)
                .collect()
        } else {
            values
                .split(',')
                .map(|v| {
                    let v = v.trim().trim_matches('"');
                    match v.parse::<f64>() {
                        Ok(x) => Level::Number(x),
                        Err(_) => Level::Text(v.to_string()),
                    }
                })
                .collect::<Vec<_>>()
        };
        let levels = levels
            .into_iter()
            .map(|level| {
                let o: Override = format!("{name} = {level}").parse()?;
                Ok((level, o))
            })
            .collect::<Result<_, SweepError>>()?;
        Ok(Self {
            name: name.to_string(),
            spec: spec.to_string(),
            levels,
        })
    }
}

/// `start:stop:step`, both ends included, each value rounded to 1e-9 so
/// `0:1:0.1` gives 0.3, not 0.30000000000000004.
fn range(spec: &str, values: &str) -> Result<Vec<f64>, SweepError> {
    let bad = |reason| SweepError::Range {
        spec: spec.to_string(),
        reason,
    };
    let parts: Vec<f64> = values
        .split(':')
        .map(|p| p.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|_| bad("expected three numbers"))?;
    let [start, stop, step] = parts[..] else {
        return Err(bad("expected three numbers"));
    };
    if !(start.is_finite() && stop.is_finite() && step.is_finite()) {
        return Err(bad("numbers must be finite"));
    }
    if step <= 0.0 {
        return Err(bad("step must be positive"));
    }
    if stop < start {
        return Err(bad("stop must not be below start"));
    }
    let steps = ((stop - start) / step + 1e-9).floor();
    if steps >= MAX_POINTS as f64 {
        return Err(bad("too many steps"));
    }
    Ok((0..=steps as usize)
        .map(|k| ((start + k as f64 * step) * 1e9).round() / 1e9)
        .collect())
}

impl Grid {
    /// The grid over `axes`; a key may be swept once.
    pub fn new(axes: Vec<Axis>) -> Result<Self, SweepError> {
        if axes.is_empty() {
            return Err(SweepError::Empty);
        }
        for (i, axis) in axes.iter().enumerate() {
            if axes[..i].iter().any(|a| a.name == axis.name) {
                return Err(SweepError::Duplicate(axis.name.clone()));
            }
        }
        let points = axes
            .iter()
            .try_fold(1usize, |n, a| n.checked_mul(a.levels.len()))
            .unwrap_or(usize::MAX);
        if points > MAX_POINTS {
            return Err(SweepError::TooLarge(points));
        }
        Ok(Self { axes })
    }

    /* Getters */

    pub fn axes(&self) -> &[Axis] {
        &self.axes
    }

    /// Every point, the first axis varying slowest.
    pub fn points(&self) -> Vec<GridPoint> {
        self.axes.iter().fold(
            vec![GridPoint {
                levels: Vec::new(),
                delta: PolicyDelta::default(),
            }],
            |points, axis| {
                points
                    .iter()
                    .flat_map(|p| {
                        axis.levels.iter().map(move |(level, o)| {
                            let mut next = p.clone();
                            next.levels.push(level.clone());
                            next.delta.0.push(o.clone());
                            next
                        })
                    })
                    .collect()
            },
        )
    }
}

impl MonteCarlo {
    /// Runs `world` under `base` with each point's delta applied, every
    /// point on the same draws. One run per point, in [`Grid::points`] order.
    pub fn sweep(&self, world: &World, base: &Policy, grid: &Grid) -> Result<Vec<Run>, SimError> {
        grid.points()
            .iter()
            .map(|p| self.run(world, &base.with(&p.delta)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::ExcessedPriority;

    fn axis(s: &str) -> Result<Axis, SweepError> {
        s.parse()
    }

    fn numbers(a: &Axis) -> Vec<f64> {
        a.levels
            .iter()
            .map(|(l, _)| match l {
                Level::Number(x) => *x,
                Level::Text(t) => panic!("not a number: {t}"),
            })
            .collect()
    }

    #[test]
    fn the_issue_range_gives_nine_bonuses_from_zero_to_four() {
        let a = axis("hts_bonus=0:4:0.5").unwrap();
        assert_eq!(a.name, "hts_bonus");
        assert_eq!(numbers(&a), [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0]);
        assert_eq!(a.levels[3].1, Override::HtsBonus(1.5));
        assert_eq!(a.levels[0].0.to_string(), "0.0");
    }

    #[test]
    fn a_tenth_step_lands_on_round_numbers_and_a_short_last_step_is_dropped() {
        assert_eq!(
            numbers(&axis("hts_bonus=0:0.3:0.1").unwrap()),
            [0.0, 0.1, 0.2, 0.3]
        );
        assert_eq!(
            numbers(&axis("hts_bonus=0:1:0.4").unwrap()),
            [0.0, 0.4, 0.8]
        );
    }

    #[test]
    fn a_list_sweeps_a_text_knob() {
        let a = axis("excessed_priority=none,first").unwrap();
        assert_eq!(
            a.levels,
            [
                (
                    Level::Text("none".into()),
                    Override::ExcessedPriority(ExcessedPriority::None)
                ),
                (
                    Level::Text("first".into()),
                    Override::ExcessedPriority(ExcessedPriority::First)
                ),
            ]
        );
    }

    #[test]
    fn bad_axes_are_errors() {
        assert!(matches!(axis("hts_bonus"), Err(SweepError::Syntax(_))));
        assert!(matches!(
            axis("hts_bonus=0:4"),
            Err(SweepError::Range { .. })
        ));
        assert!(matches!(
            axis("hts_bonus=0:4:0"),
            Err(SweepError::Range { .. })
        ));
        assert!(matches!(
            axis("hts_bonus=4:0:1"),
            Err(SweepError::Range { .. })
        ));
        assert!(matches!(
            axis("hts_bonsu=0:4:1"),
            Err(SweepError::Policy(PolicyError::UnknownKey(_)))
        ));
        assert!(matches!(
            axis("excessed_priority=last"),
            Err(SweepError::Policy(PolicyError::InvalidValue { .. }))
        ));
    }

    #[test]
    fn a_two_axis_grid_is_the_cartesian_product_first_axis_slowest() {
        let grid = Grid::new(vec![
            axis("hts_bonus=0:1:1").unwrap(),
            axis("excessed_priority=none,first").unwrap(),
        ])
        .unwrap();
        let points = grid.points();

        let labels: Vec<String> = points
            .iter()
            .map(|p| {
                p.levels
                    .iter()
                    .map(Level::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert_eq!(labels, ["0.0 none", "0.0 first", "1.0 none", "1.0 first"]);
        let last = Policy::default().with(&points[3].delta);
        assert_eq!(last.hts_bonus, 1.0);
        assert_eq!(last.excessed_priority, ExcessedPriority::First);
    }

    #[test]
    fn a_key_swept_twice_an_empty_grid_and_a_huge_grid_are_refused() {
        let twice = Grid::new(vec![
            axis("hts_bonus=0:1:1").unwrap(),
            axis("hts_bonus=2,3").unwrap(),
        ]);
        assert_eq!(twice, Err(SweepError::Duplicate("hts_bonus".into())));
        assert_eq!(Grid::new(Vec::new()), Err(SweepError::Empty));
        let huge = Grid::new(vec![
            axis("hts_bonus=0:199:1").unwrap(),
            axis("cert_rule.a=strict,allow-extension").unwrap(),
            axis("cert_rule.b=strict,allow-extension").unwrap(),
            axis("cert_rule.c=strict,allow-extension").unwrap(),
        ]);
        assert_eq!(huge, Err(SweepError::TooLarge(1_600)));
    }
}
