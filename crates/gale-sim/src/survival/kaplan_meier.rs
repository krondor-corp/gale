//! Kaplan–Meier by tenure: the floor predictor.
//!
//! In person-period form, the teachers at risk at tenure `t` are the rows
//! with that tenure, and the hazard `h(t)` is the share of them that left.
//! The survivor function `S(t) = prod_{s <= t} (1 - h(s))` is the
//! Kaplan–Meier estimate, censoring included: a teacher still there when
//! the data end simply has no later rows.

use std::collections::BTreeMap;

use super::period::PersonPeriod;
use super::SurvivalError;

/// The risk set at one tenure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TenureRisk {
    /// Completed years at the school.
    pub tenure: u32,
    /// Teachers at risk: rows with this tenure.
    pub at_risk: usize,
    /// Of those, how many left.
    pub left: usize,
    /// `left / at_risk`.
    pub hazard: f64,
    /// Kaplan–Meier probability of staying through this tenure's period.
    pub survival: f64,
}

/// Kaplan–Meier by tenure, fitted on person-period rows.
#[derive(Debug, Clone, PartialEq)]
pub struct KaplanMeier {
    /// One entry per observed tenure, in increasing order.
    table: Vec<TenureRisk>,
}

impl KaplanMeier {
    /// The estimate from `rows`; covariates are ignored.
    pub fn new(rows: &[PersonPeriod]) -> Result<Self, SurvivalError> {
        if rows.is_empty() {
            return Err(SurvivalError::NoRows);
        }
        let mut counts: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
        for row in rows {
            let (at_risk, left) = counts.entry(row.tenure).or_default();
            *at_risk += 1;
            *left += usize::from(row.left);
        }
        let mut survival = 1.0;
        let table = counts
            .into_iter()
            .map(|(tenure, (at_risk, left))| {
                let hazard = left as f64 / at_risk as f64;
                survival *= 1.0 - hazard;
                TenureRisk {
                    tenure,
                    at_risk,
                    left,
                    hazard,
                    survival,
                }
            })
            .collect();
        Ok(Self { table })
    }

    /* Getters */

    /// The life table, one entry per observed tenure in increasing order.
    pub fn table(&self) -> &[TenureRisk] {
        &self.table
    }

    /// The probability that a teacher at `tenure` leaves the school in the
    /// next period, in `[0, 1]`: the hazard at `tenure`.
    ///
    /// A tenure with no rows takes the hazard of the nearest observed tenure
    /// below it (so tenures past the data take the last one), or, below
    /// every observed tenure, of the smallest.
    pub fn predict(&self, tenure: u32) -> f64 {
        self.at_or_below(tenure).unwrap_or(&self.table[0]).hazard
    }

    /// The Kaplan–Meier probability of staying through the period at
    /// `tenure`: 1 below every observed tenure, flat across gaps and past
    /// the data.
    pub fn survival(&self, tenure: u32) -> f64 {
        self.at_or_below(tenure).map_or(1.0, |r| r.survival)
    }

    fn at_or_below(&self, tenure: u32) -> Option<&TenureRisk> {
        let after = self.table.partition_point(|r| r.tenure <= tenure);
        after.checked_sub(1).map(|i| &self.table[i])
    }
}
