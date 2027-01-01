//! Person-period rows: one per teacher per year at a school.

/// One teacher's year at one school, from one hiring season to the next.
///
/// A teacher at a school for three years who then moves contributes three
/// rows, tenures 0, 1 and 2, the last with `left`; one still there when the
/// data end (censored) has no row with `left`.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonPeriod {
    /// Who: observations are clustered by teacher.
    pub teacher: u32,
    /// Completed years at this school at the start of the period.
    pub tenure: u32,
    /// The hazard's covariates, in the model's `feature_names` order (such
    /// as tenure, experience, school features, borough, prior transfers).
    /// The intercept is added by the model, not listed here.
    pub covariates: Vec<f64>,
    /// Whether the teacher left the school (moved or left) by the end of
    /// the period.
    pub left: bool,
}
