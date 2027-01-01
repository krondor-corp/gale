//! Choice situations: one chooser, the options it faced, and which it took.

use super::EstimateError;

/// One chooser facing a set of options, and the one it took.
///
/// The inside options each have a feature row `x_ij`; the outside option
/// (no move, or a seat left empty) is always there too, with utility
/// normalised to 0. Situations sharing a `cluster` (the same teacher, or the
/// same school) are correlated, which clustered standard errors allow for.
#[derive(Debug, Clone, PartialEq)]
pub struct ChoiceSituation {
    /// Feature rows of the inside options, row-major.
    features: Vec<f64>,
    /// Number of inside options.
    options: usize,
    /// Index of the inside option taken, or `None` for the outside option.
    chosen: Option<usize>,
    cluster: u32,
}

impl ChoiceSituation {
    /// A chooser in `cluster` facing `options` (one feature row each) and
    /// the outside option, taking option `chosen` (`None`: the outside one).
    pub fn new(
        options: &[Vec<f64>],
        chosen: Option<usize>,
        cluster: u32,
    ) -> Result<Self, EstimateError> {
        let k = options.first().map_or(0, Vec::len);
        if let Some(row) = options.iter().find(|row| row.len() != k) {
            return Err(EstimateError::RaggedOptions {
                expected: k,
                found: row.len(),
            });
        }
        if let Some(index) = chosen.filter(|&c| c >= options.len()) {
            return Err(EstimateError::ChosenOutOfRange {
                index,
                options: options.len(),
            });
        }
        Ok(Self {
            features: options.concat(),
            options: options.len(),
            chosen,
            cluster,
        })
    }

    /// The sequential picks of a chooser filling `seats` seats from
    /// `options` (exploded logit): the first pick is a choice among every
    /// option, each later one among those not yet picked.
    ///
    /// A school that hires fewer people than it has seats took the outside
    /// option after its last hire, so that ends the sequence; it stops
    /// there, leaving the rest of the seats empty.
    pub fn exploded(
        options: &[Vec<f64>],
        picks: &[usize],
        seats: usize,
        cluster: u32,
    ) -> Result<Vec<Self>, EstimateError> {
        if picks.len() > seats {
            return Err(EstimateError::MorePicksThanSeats {
                picks: picks.len(),
                seats,
            });
        }
        let mut remaining: Vec<usize> = (0..options.len()).collect();
        let mut stages = Vec::with_capacity(picks.len() + 1);
        for &pick in picks {
            let position = remaining.iter().position(|&o| o == pick).ok_or(
                EstimateError::PickUnavailable {
                    pick,
                    options: options.len(),
                },
            )?;
            stages.push(Self::among(options, &remaining, Some(position), cluster)?);
            remaining.remove(position);
        }
        if picks.len() < seats {
            stages.push(Self::among(options, &remaining, None, cluster)?);
        }
        Ok(stages)
    }

    fn among(
        options: &[Vec<f64>],
        subset: &[usize],
        chosen: Option<usize>,
        cluster: u32,
    ) -> Result<Self, EstimateError> {
        let rows: Vec<Vec<f64>> = subset.iter().map(|&o| options[o].clone()).collect();
        Self::new(&rows, chosen, cluster)
    }

    /* Getters */

    /// Feature row of inside option `option`, given `k` features per row.
    pub(crate) fn row(&self, option: usize, k: usize) -> &[f64] {
        &self.features[option * k..(option + 1) * k]
    }

    /// Features per option, when there is at least one inside option.
    pub(crate) fn width(&self) -> Option<usize> {
        (self.options > 0).then(|| self.features.len() / self.options)
    }

    pub fn options(&self) -> usize {
        self.options
    }

    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    pub fn cluster(&self) -> u32 {
        self.cluster
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alice_bob_carol() -> Vec<Vec<f64>> {
        vec![vec![1.0, 0.0], vec![0.0, 1.0], vec![1.0, 1.0]]
    }

    #[test]
    fn ps_11_hires_carol_then_alice_as_two_picks_each_without_the_one_before() {
        // Two seats, both filled: Carol (2) from all three, then Alice (0)
        // from Alice and Bob.
        let stages = ChoiceSituation::exploded(&alice_bob_carol(), &[2, 0], 2, 11).unwrap();

        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0].options(), 3);
        assert_eq!(stages[0].chosen(), Some(2));
        assert_eq!(stages[1].options(), 2);
        assert_eq!(stages[1].chosen(), Some(0));
        assert_eq!(stages[1].row(1, 2), &[0.0, 1.0]);
        assert!(stages.iter().all(|s| s.cluster() == 11));
    }

    #[test]
    fn ps_42_fills_one_of_two_seats_and_then_takes_the_outside_option() {
        let stages = ChoiceSituation::exploded(&alice_bob_carol(), &[1], 2, 42).unwrap();

        // Bob from all three, then nobody from Alice and Carol.
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0].chosen(), Some(1));
        assert_eq!(stages[1].options(), 2);
        assert_eq!(stages[1].chosen(), None);
        assert_eq!(stages[1].row(1, 2), &[1.0, 1.0]);
    }

    #[test]
    fn hiring_the_same_person_twice_or_beyond_the_seats_is_rejected() {
        let options = alice_bob_carol();

        assert_eq!(
            ChoiceSituation::exploded(&options, &[0, 0], 2, 0).unwrap_err(),
            EstimateError::PickUnavailable {
                pick: 0,
                options: 3
            }
        );
        assert_eq!(
            ChoiceSituation::exploded(&options, &[0, 1], 1, 0).unwrap_err(),
            EstimateError::MorePicksThanSeats { picks: 2, seats: 1 }
        );
    }

    #[test]
    fn a_situation_needs_even_rows_and_a_chosen_option_that_exists() {
        assert_eq!(
            ChoiceSituation::new(&[vec![1.0, 2.0], vec![3.0]], None, 0).unwrap_err(),
            EstimateError::RaggedOptions {
                expected: 2,
                found: 1
            }
        );
        assert_eq!(
            ChoiceSituation::new(&[vec![1.0]], Some(1), 0).unwrap_err(),
            EstimateError::ChosenOutOfRange {
                index: 1,
                options: 1
            }
        );
    }
}
