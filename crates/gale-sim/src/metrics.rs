//! What a what-if reports for each matching: who is placed, which seats
//! fill, total welfare, instability, and churn against applicant-optimal.

use gale_engine::{
    deferred_acceptance, diff, is_stable, EmployerId, EngineError, Instance, Matching, Proposer,
};
use thiserror::Error;

use crate::pipeline::{build_instance, Utilities};
use crate::policy::Policy;
use crate::welfare::{WelfareError, WelfareObjective, WelfareWeights};
use crate::world::{World, WorldError};

/// Outcome measures of one matching of a [`World`].
///
/// Each is for a single run; a Monte Carlo runner averages them, which is
/// why the blocking-pair count is a mean (`f64`).
#[derive(Debug, Clone, PartialEq)]
pub struct Metrics {
    /// Share of teachers placed, in percent.
    pub placed_pct: f64,
    /// Share of hard-to-staff seats filled, in percent (0 with no such seats).
    pub hts_fill_pct: f64,
    /// Share of other seats filled, in percent (0 with no such seats).
    pub other_fill_pct: f64,
    /// Sum of raw `u_ij + v_ji` over matched pairs (not the normalised,
    /// weighted welfare that welfare-max maximises).
    pub welfare: f64,
    /// Blocking pairs of the matching (mean over runs).
    pub blocking_pairs: f64,
    /// Teachers whose school (or lack of one) differs from the
    /// applicant-optimal stable matching.
    pub differ_from_applicant_opt: usize,
}

/// The three matchings a what-if sets side by side.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// Teacher-proposing deferred acceptance.
    pub applicant_opt: Metrics,
    /// School-proposing deferred acceptance.
    pub school_opt: Metrics,
    /// The welfare-maximizing matching (default weights `1,1`).
    pub welfare_max: Metrics,
}

/// Why a world could not be simulated.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SimError {
    #[error("invalid world: {0}")]
    World(#[from] WorldError),

    #[error("engine error: {0}")]
    Engine(#[from] EngineError),

    #[error("welfare-max: {0}")]
    Welfare(#[from] WelfareError),
}

impl Metrics {
    /// Measures `matching` of `world`'s `instance`, against the
    /// applicant-optimal matching `applicant_opt`.
    pub fn measure(
        world: &World,
        utilities: &Utilities,
        instance: &Instance,
        matching: &Matching,
        applicant_opt: &Matching,
    ) -> Result<Self, SimError> {
        let teachers = world.teachers.len();
        let (mut hts_seats, mut hts_filled, mut other_seats, mut other_filled) = (0, 0, 0, 0);
        for (j, &seats) in world.seats.iter().enumerate() {
            let filled = matching.applicants_of(EmployerId::new(j as u32)).len();
            if world.is_hard_to_staff(j) {
                hts_seats += seats as usize;
                hts_filled += filled;
            } else {
                other_seats += seats as usize;
                other_filled += filled;
            }
        }
        let welfare = matching
            .applicant_assignments()
            .iter()
            .enumerate()
            .filter_map(|(i, school)| school.map(|j| (i, j.index())))
            .map(|(i, j)| utilities.u[i][j] + utilities.v[j][i])
            .sum();
        let blocking_pairs = is_stable(instance, matching).err().map_or(0, |b| b.len());
        let changes = diff(applicant_opt, matching)?;

        Ok(Self {
            placed_pct: pct(matching.matched_count(), teachers),
            hts_fill_pct: pct(hts_filled, hts_seats),
            other_fill_pct: pct(other_filled, other_seats),
            welfare,
            blocking_pairs: blocking_pairs as f64,
            differ_from_applicant_opt: teachers - changes.unchanged,
        })
    }
}

impl Comparison {
    /// Builds `world`'s instance under `policy`, runs deferred acceptance
    /// with each side proposing and the welfare-max solver, and measures all
    /// three.
    pub fn run(world: &World, policy: &Policy) -> Result<Self, SimError> {
        let utilities = Utilities::of(world, policy)?;
        let instance = build_instance(world, policy)?;
        let applicant_opt = deferred_acceptance(&instance, Proposer::Applicants)?;
        let school_opt = deferred_acceptance(&instance, Proposer::Employers)?;
        let welfare_max =
            WelfareObjective::new(&instance, &utilities, WelfareWeights::default())?.solve()?;
        let measure = |m| Metrics::measure(world, &utilities, &instance, m, &applicant_opt);

        Ok(Self {
            applicant_opt: measure(&applicant_opt)?,
            school_opt: measure(&school_opt)?,
            welfare_max: measure(&welfare_max.matching)?,
        })
    }
}

/// `part` of `whole` in percent; 0 when `whole` is 0.
fn pct(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gale_engine::ApplicantId;

    use crate::world::{Eligibility, Features, PairFeatures, SchoolFeatures, TeacherFeatures};

    const PS_11: EmployerId = EmployerId::new(0);
    const PS_42: EmployerId = EmployerId::new(1);

    /// Alice and Bob; P.S. 11 (hard-to-staff) and P.S. 42, one seat each.
    /// Alice and Bob prefer opposite schools, and each school prefers the
    /// teacher who does not want it most.
    fn world() -> World {
        let pair = |teacher_value, school_value| PairFeatures {
            eligibility: Eligibility::Eligible,
            teacher_value,
            school_value,
        };
        let teacher = TeacherFeatures {
            excessed: false,
            outside_option: 0.0,
        };
        let school = |hard_to_staff| SchoolFeatures {
            hard_to_staff,
            outside_option: 0.0,
        };
        World {
            teachers: vec!["Alice".into(), "Bob".into()],
            schools: vec!["P.S. 11".into(), "P.S. 42".into()],
            seats: vec![1, 1],
            features: Features {
                teachers: vec![teacher, teacher],
                schools: vec![school(true), school(false)],
                pairs: vec![
                    vec![pair(2.0, 1.0), pair(1.0, 2.0)],
                    vec![pair(1.0, 2.0), pair(2.0, 1.0)],
                ],
            },
        }
    }

    #[test]
    fn the_two_stable_matchings_flip_alice_and_bob_and_both_fill_every_seat() {
        let comparison = Comparison::run(&world(), &Policy::default()).unwrap();
        let (a, s) = (&comparison.applicant_opt, &comparison.school_opt);

        // Teacher-proposing: each gets their first choice (2.0 + 1.0 apiece).
        assert_eq!(a.placed_pct, 100.0);
        assert_eq!((a.hts_fill_pct, a.other_fill_pct), (100.0, 100.0));
        assert_eq!(a.welfare, 6.0);
        assert_eq!(a.blocking_pairs, 0.0);
        assert_eq!(a.differ_from_applicant_opt, 0);

        // School-proposing: each school gets its first choice; both teachers move.
        assert_eq!(s.placed_pct, 100.0);
        assert_eq!(s.welfare, 6.0);
        assert_eq!(s.blocking_pairs, 0.0);
        assert_eq!(s.differ_from_applicant_opt, 2);

        // Both stable matchings already fill every seat at the highest
        // welfare there is, so welfare-max ties with them and is stable too.
        let w = &comparison.welfare_max;
        assert_eq!(w.placed_pct, 100.0);
        assert_eq!(w.welfare, 6.0);
        assert_eq!(w.blocking_pairs, 0.0);
    }

    #[test]
    fn leaving_ps_11_empty_shows_in_hts_fill_and_blocking_pairs() {
        // Only Alice is placed, at P.S. 42: P.S. 11 sits empty while Bob
        // and Alice would both take it.
        let world = world();
        let policy = Policy::default();
        let utilities = Utilities::of(&world, &policy).unwrap();
        let instance = build_instance(&world, &policy).unwrap();
        let applicant_opt = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
        let unstable = Matching::from_assignments(&instance, vec![Some(PS_42), None]).unwrap();

        let m = Metrics::measure(&world, &utilities, &instance, &unstable, &applicant_opt).unwrap();

        assert_eq!(m.placed_pct, 50.0);
        assert_eq!((m.hts_fill_pct, m.other_fill_pct), (0.0, 100.0));
        assert_eq!(m.welfare, 3.0);
        assert!(m.blocking_pairs >= 2.0);
        assert_eq!(m.differ_from_applicant_opt, 2);
        assert_eq!(applicant_opt.employer_of(ApplicantId::new(0)), Some(PS_11));
    }
}
