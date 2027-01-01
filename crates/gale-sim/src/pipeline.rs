//! From a [`World`] and a [`Policy`] to an engine [`Instance`]: score every
//! pair, filter by hard eligibility, rank by utility and drop pairs below the
//! outside option.

use std::cmp::Ordering;

use gale_engine::{ApplicantId, EmployerId, Instance};

use crate::policy::{CertRuling, ExcessedPriority, Policy};
use crate::world::{Eligibility, World, WorldError};

/// Utilities of every pair under a policy, eligible or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Utilities {
    /// `u[i][j]`: utility of school `j` to teacher `i`.
    pub u: Vec<Vec<f64>>,
    /// `v[j][i]`: utility of teacher `i` to school `j`.
    pub v: Vec<Vec<f64>>,
}

impl Utilities {
    /// Scores every pair: `u_ij` is the teacher's base value plus the HTS
    /// bonus if school `j` is hard-to-staff; `v_ji` is the school's base value.
    pub fn of(world: &World, policy: &Policy) -> Result<Self, WorldError> {
        world.validate()?;
        let pairs = &world.features.pairs;
        let u = pairs
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(j, pair)| {
                        let bonus = if world.is_hard_to_staff(j) {
                            policy.hts_bonus
                        } else {
                            0.0
                        };
                        pair.teacher_value + bonus
                    })
                    .collect()
            })
            .collect();
        let v = (0..world.schools.len())
            .map(|j| pairs.iter().map(|row| row[j].school_value).collect())
            .collect();
        Ok(Self { u, v })
    }
}

/// Whether teacher `i` may hold a seat at school `j` under `policy`.
pub fn is_eligible(world: &World, policy: &Policy, i: usize, j: usize) -> bool {
    match &world.features.pairs[i][j].eligibility {
        Eligibility::Eligible => true,
        Eligibility::Ineligible => false,
        Eligibility::ByExtension(rule) => policy.ruling(rule) == CertRuling::AllowExtension,
    }
}

/// Builds the engine [`Instance`] for `world` under `policy`.
///
/// A pair is on both lists only if it is eligible and each side values the
/// other at least at its outside option; otherwise it is on neither. Each
/// list is ordered by utility, highest first, ties broken by index so the
/// instance is deterministic. Under [`ExcessedPriority::First`] schools rank
/// every excessed teacher above every other one.
pub fn build_instance(world: &World, policy: &Policy) -> Result<Instance, WorldError> {
    let utilities = Utilities::of(world, policy)?;
    let (teachers, schools) = (world.teachers.len(), world.schools.len());
    let features = &world.features;

    let acceptable = |i: usize, j: usize| {
        is_eligible(world, policy, i, j)
            && utilities.u[i][j] >= features.teachers[i].outside_option
            && utilities.v[j][i] >= features.schools[j].outside_option
    };

    let applicant_prefs = (0..teachers)
        .map(|i| {
            let mut list: Vec<usize> = (0..schools).filter(|&j| acceptable(i, j)).collect();
            list.sort_by(|&a, &b| by_utility(utilities.u[i][a], utilities.u[i][b]).then(a.cmp(&b)));
            list.into_iter()
                .map(|j| EmployerId::new(j as u32))
                .collect()
        })
        .collect();

    let tier = |i: usize| match policy.excessed_priority {
        ExcessedPriority::First if features.teachers[i].excessed => 0,
        _ => 1,
    };
    let employer_prefs = (0..schools)
        .map(|j| {
            let mut list: Vec<usize> = (0..teachers).filter(|&i| acceptable(i, j)).collect();
            list.sort_by(|&a, &b| {
                tier(a)
                    .cmp(&tier(b))
                    .then(by_utility(utilities.v[j][a], utilities.v[j][b]))
                    .then(a.cmp(&b))
            });
            list.into_iter()
                .map(|i| ApplicantId::new(i as u32))
                .collect()
        })
        .collect();

    Ok(Instance {
        applicants: teachers,
        employers: schools,
        applicant_prefs,
        employer_prefs,
        capacity: world.seats.clone(),
    })
}

/// Highest utility first.
fn by_utility(a: f64, b: f64) -> Ordering {
    b.total_cmp(&a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{CertRule, Override, PolicyDelta};
    use crate::world::{Features, PairFeatures, SchoolFeatures, TeacherFeatures};

    const ALICE: usize = 0;
    const BOB: usize = 1;
    const PS_11: EmployerId = EmployerId::new(0);
    const PS_42: EmployerId = EmployerId::new(1);

    fn teacher(excessed: bool) -> TeacherFeatures {
        TeacherFeatures {
            excessed,
            outside_option: 0.0,
        }
    }

    fn school() -> SchoolFeatures {
        SchoolFeatures {
            hard_to_staff: false,
            outside_option: 0.0,
        }
    }

    fn pair(teacher_value: f64, school_value: f64) -> PairFeatures {
        PairFeatures {
            eligibility: Eligibility::Eligible,
            teacher_value,
            school_value,
        }
    }

    /// Alice and Bob (Bob excessed) both want P.S. 11 over P.S. 42; both
    /// schools value Alice above Bob.
    fn world() -> World {
        World {
            teachers: vec!["Alice".into(), "Bob".into()],
            schools: vec!["P.S. 11".into(), "P.S. 42".into()],
            seats: vec![1, 1],
            features: Features {
                teachers: vec![teacher(false), teacher(true)],
                schools: vec![school(), school()],
                pairs: vec![
                    vec![pair(2.0, 3.0), pair(1.0, 3.0)],
                    vec![pair(2.0, 1.0), pair(1.0, 1.0)],
                ],
            },
        }
    }

    fn a(i: usize) -> ApplicantId {
        ApplicantId::new(i as u32)
    }

    #[test]
    fn alice_and_bob_rank_by_utility_and_schools_rank_alice_first() {
        let instance = build_instance(&world(), &Policy::default()).unwrap();

        assert_eq!(instance.applicant_prefs[ALICE], vec![PS_11, PS_42]);
        assert_eq!(instance.applicant_prefs[BOB], vec![PS_11, PS_42]);
        assert_eq!(
            instance.employer_prefs[PS_11.index()],
            vec![a(ALICE), a(BOB)]
        );
        assert_eq!(instance.capacity, vec![1, 1]);
        assert_eq!(instance.validate(), Ok(()));
    }

    #[test]
    fn excessed_priority_first_puts_bob_ahead_of_alice_at_every_school() {
        let policy = Policy::default().with(&PolicyDelta(vec![Override::ExcessedPriority(
            ExcessedPriority::First,
        )]));
        let instance = build_instance(&world(), &policy).unwrap();

        assert_eq!(
            instance.employer_prefs[PS_11.index()],
            vec![a(BOB), a(ALICE)]
        );
        assert_eq!(
            instance.employer_prefs[PS_42.index()],
            vec![a(BOB), a(ALICE)]
        );
        // Teachers' own lists don't change.
        assert_eq!(instance.applicant_prefs[BOB], vec![PS_11, PS_42]);
    }

    #[test]
    fn bob_is_off_both_lists_at_ps_42_until_his_extension_is_allowed() {
        // Bob can teach at P.S. 42 only through an SWD 7-12 extension.
        let swd = CertRule::new("swd_7_12");
        let mut world = world();
        world.features.pairs[BOB][PS_42.index()].eligibility =
            Eligibility::ByExtension(swd.clone());

        let strict = build_instance(&world, &Policy::default()).unwrap();
        assert_eq!(strict.applicant_prefs[BOB], vec![PS_11]);
        assert_eq!(strict.employer_prefs[PS_42.index()], vec![a(ALICE)]);

        let allow = Policy::default().with(&PolicyDelta(vec![Override::CertRule(
            swd,
            CertRuling::AllowExtension,
        )]));
        let allowed = build_instance(&world, &allow).unwrap();
        assert_eq!(allowed.applicant_prefs[BOB], vec![PS_11, PS_42]);
        assert_eq!(
            allowed.employer_prefs[PS_42.index()],
            vec![a(ALICE), a(BOB)]
        );
    }

    #[test]
    fn a_school_below_alices_outside_option_is_off_both_lists() {
        // Alice would rather stay unplaced than take P.S. 42 (worth 1.0).
        let mut world = world();
        world.features.teachers[ALICE].outside_option = 1.5;

        let instance = build_instance(&world, &Policy::default()).unwrap();
        assert_eq!(instance.applicant_prefs[ALICE], vec![PS_11]);
        assert_eq!(instance.employer_prefs[PS_42.index()], vec![a(BOB)]);
    }

    #[test]
    fn a_teacher_below_ps_11s_outside_option_is_off_both_lists() {
        // P.S. 11 would rather leave its seat open than hire Bob (worth 1.0).
        let mut world = world();
        world.features.schools[PS_11.index()].outside_option = 2.0;

        let instance = build_instance(&world, &Policy::default()).unwrap();
        assert_eq!(instance.employer_prefs[PS_11.index()], vec![a(ALICE)]);
        assert_eq!(instance.applicant_prefs[BOB], vec![PS_42]);
    }

    #[test]
    fn a_malformed_world_is_an_error_not_a_panic() {
        let mut world = world();
        world.features.pairs.pop();
        assert!(build_instance(&world, &Policy::default()).is_err());
    }
}
