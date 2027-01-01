//! From a [`World`] and a [`Policy`] to an engine [`Instance`]: score every
//! pair, filter by hard eligibility, rank by utility and drop pairs below the
//! outside option.

use std::cmp::Ordering;

use gale_engine::{ApplicantId, EmployerId, Instance};

use crate::noise::{taste_noise, Side};
use crate::policy::{CertRuling, ExcessedPriority, Policy};
use crate::world::{Eligibility, PairFeatures, World, WorldError};

/// Utilities of every listed pair under a policy, eligible or not.
///
/// `pairs[i][k]` scores the `k`-th entry of `world.features.pairs[i]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Utilities {
    pub pairs: Vec<Vec<PairUtility>>,
}

/// Both sides' utility of one teacher–school pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairUtility {
    /// The school's index.
    pub school: usize,
    /// `u_ij`: utility of the school to the teacher.
    pub u: f64,
    /// `v_ji`: utility of the teacher to the school.
    pub v: f64,
}

impl Utilities {
    /// Scores every pair without noise: `u_ij` is the teacher's base value
    /// plus the HTS bonus if school `j` is hard-to-staff; `v_ji` is the
    /// school's base value.
    pub fn of(world: &World, policy: &Policy) -> Result<Self, WorldError> {
        Self::scored(world, policy, |_, _, _| 0.0)
    }

    /// Scores every pair as [`Utilities::of`] does, plus
    /// `world.taste_noise` times a standard Gumbel draw on each side,
    /// keyed by `(draw_seed, i, j, side)`.
    pub fn drawn(world: &World, policy: &Policy, draw_seed: u64) -> Result<Self, WorldError> {
        let scale = world.taste_noise;
        Self::scored(world, policy, |i, j, side| {
            scale * taste_noise(draw_seed, i, j, side)
        })
    }

    fn scored(
        world: &World,
        policy: &Policy,
        noise: impl Fn(usize, usize, Side) -> f64,
    ) -> Result<Self, WorldError> {
        world.validate()?;
        let pairs = world
            .features
            .pairs
            .iter()
            .enumerate()
            .map(|(i, row)| {
                row.iter()
                    .map(|pair| {
                        let j = pair.school;
                        let bonus = if world.is_hard_to_staff(j) {
                            policy.hts_bonus
                        } else {
                            0.0
                        };
                        PairUtility {
                            school: j,
                            u: pair.teacher_value + bonus + noise(i, j, Side::Teacher),
                            v: pair.school_value + noise(i, j, Side::School),
                        }
                    })
                    .collect()
            })
            .collect();
        Ok(Self { pairs })
    }

    /* Getters */

    /// Teacher `i`'s pair with school `j`, if `i` lists `j`.
    pub fn get(&self, i: usize, j: usize) -> Option<&PairUtility> {
        self.pairs[i].iter().find(|p| p.school == j)
    }
}

/// Whether `pair` may be matched under `policy`.
pub fn is_eligible(policy: &Policy, pair: &PairFeatures) -> bool {
    match &pair.eligibility {
        Eligibility::Eligible => true,
        Eligibility::Ineligible => false,
        Eligibility::ByExtension(rule) => policy.ruling(rule) == CertRuling::AllowExtension,
    }
}

/// Builds the engine [`Instance`] for `world` under `policy`, from
/// `utilities` of that world (from [`Utilities::of`] or
/// [`Utilities::drawn`], which validate it).
///
/// A pair is on both lists only if it is eligible and each side values the
/// other at least at its outside option; otherwise it is on neither. Each
/// list is ordered by utility, highest first, ties broken by index so the
/// instance is deterministic. Under [`ExcessedPriority::First`] schools rank
/// every excessed teacher above every other one.
pub fn build_instance(world: &World, policy: &Policy, utilities: &Utilities) -> Instance {
    let features = &world.features;
    let tier = |i: usize| match policy.excessed_priority {
        ExcessedPriority::First if features.teachers[i].excessed => 0u8,
        _ => 1,
    };

    let mut applicant_prefs = Vec::with_capacity(world.teachers.len());
    let mut candidates: Vec<Vec<(u8, f64, usize)>> = vec![Vec::new(); world.schools.len()];
    for (i, (row, scores)) in features.pairs.iter().zip(&utilities.pairs).enumerate() {
        let mut list: Vec<(f64, usize)> = Vec::with_capacity(row.len());
        for (pair, &PairUtility { school: j, u, v }) in row.iter().zip(scores) {
            if is_eligible(policy, pair)
                && u >= features.teachers[i].outside_option
                && v >= features.schools[j].outside_option
            {
                list.push((u, j));
                candidates[j].push((tier(i), v, i));
            }
        }
        list.sort_by(|a, b| by_utility(a.0, b.0).then(a.1.cmp(&b.1)));
        applicant_prefs.push(
            list.into_iter()
                .map(|(_, j)| EmployerId::new(j as u32))
                .collect(),
        );
    }

    let employer_prefs = candidates
        .into_iter()
        .map(|mut list| {
            list.sort_by(|a, b| a.0.cmp(&b.0).then(by_utility(a.1, b.1)).then(a.2.cmp(&b.2)));
            list.into_iter()
                .map(|(_, _, i)| ApplicantId::new(i as u32))
                .collect()
        })
        .collect();

    Instance {
        applicants: world.teachers.len(),
        employers: world.schools.len(),
        applicant_prefs,
        employer_prefs,
        capacity: world.seats.clone(),
    }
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

    fn pair(school: EmployerId, teacher_value: f64, school_value: f64) -> PairFeatures {
        PairFeatures {
            school: school.index(),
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
                    vec![pair(PS_11, 2.0, 3.0), pair(PS_42, 1.0, 3.0)],
                    vec![pair(PS_11, 2.0, 1.0), pair(PS_42, 1.0, 1.0)],
                ],
            },
            taste_noise: 0.0,
        }
    }

    fn a(i: usize) -> ApplicantId {
        ApplicantId::new(i as u32)
    }

    fn instance(world: &World, policy: &Policy) -> Instance {
        build_instance(world, policy, &Utilities::of(world, policy).unwrap())
    }

    #[test]
    fn alice_and_bob_rank_by_utility_and_schools_rank_alice_first() {
        let instance = instance(&world(), &Policy::default());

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
        let instance = instance(&world(), &policy);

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

        let strict = instance(&world, &Policy::default());
        assert_eq!(strict.applicant_prefs[BOB], vec![PS_11]);
        assert_eq!(strict.employer_prefs[PS_42.index()], vec![a(ALICE)]);

        let allow = Policy::default().with(&PolicyDelta(vec![Override::CertRule(
            swd,
            CertRuling::AllowExtension,
        )]));
        let allowed = instance(&world, &allow);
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

        let instance = instance(&world, &Policy::default());
        assert_eq!(instance.applicant_prefs[ALICE], vec![PS_11]);
        assert_eq!(instance.employer_prefs[PS_42.index()], vec![a(BOB)]);
    }

    #[test]
    fn a_teacher_below_ps_11s_outside_option_is_off_both_lists() {
        // P.S. 11 would rather leave its seat open than hire Bob (worth 1.0).
        let mut world = world();
        world.features.schools[PS_11.index()].outside_option = 2.0;

        let instance = instance(&world, &Policy::default());
        assert_eq!(instance.employer_prefs[PS_11.index()], vec![a(ALICE)]);
        assert_eq!(instance.applicant_prefs[BOB], vec![PS_42]);
    }

    #[test]
    fn a_malformed_world_is_an_error_not_a_panic() {
        let mut world = world();
        world.features.pairs.pop();
        assert!(Utilities::of(&world, &Policy::default()).is_err());
    }
}
