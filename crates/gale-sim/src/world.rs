//! The [`World`]: teachers, schools, seats, and the features a policy turns
//! into preferences.

use thiserror::Error;

use crate::policy::CertRule;

/// A hiring market to simulate: teachers (applicants) and schools
/// (employers), seats per school, and per-participant / per-pair features.
///
/// Teachers are indexed `0..teachers.len()` and schools `0..schools.len()`,
/// the same dense indices the engine's `ApplicantId` and `EmployerId` use.
#[derive(Debug, Clone, PartialEq)]
pub struct World {
    /// Teacher labels, by teacher index.
    pub teachers: Vec<String>,
    /// School labels, by school index.
    pub schools: Vec<String>,
    /// Open seats, by school index.
    pub seats: Vec<u32>,
    pub features: Features,
    /// Scale of the Gumbel taste noise a Monte Carlo draw adds to every
    /// `u_ij` and `v_ji`; 0 means draws are all alike. Finite, not negative.
    pub taste_noise: f64,
}

/// Everything a policy reads to score and filter pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct Features {
    /// One per teacher.
    pub teachers: Vec<TeacherFeatures>,
    /// One per school.
    pub schools: Vec<SchoolFeatures>,
    /// `pairs[i]`: the schools teacher `i` could work at, in any order, each
    /// at most once. A school missing from the list is ineligible, so a
    /// market of 70k teachers with ~20 schools each stays small.
    pub pairs: Vec<Vec<PairFeatures>>,
}

/// What a policy knows about one teacher.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TeacherFeatures {
    /// Excessed from a closing or shrinking program (ATR); policy may give
    /// priority placement.
    pub excessed: bool,
    /// Utility of staying unplaced: schools worth less are dropped.
    pub outside_option: f64,
}

/// What a policy knows about one school.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SchoolFeatures {
    /// Hard-to-staff (HTS): policy may pay a bonus to teachers who go there.
    pub hard_to_staff: bool,
    /// Utility of leaving a seat open: teachers worth less are dropped.
    pub outside_option: f64,
}

/// What a policy knows about one teacher–school pair.
#[derive(Debug, Clone, PartialEq)]
pub struct PairFeatures {
    /// The school's index.
    pub school: usize,
    /// Whether the teacher may hold a seat at the school at all.
    pub eligibility: Eligibility,
    /// Base utility of the school to the teacher, before policy.
    pub teacher_value: f64,
    /// Base utility of the teacher to the school, before policy.
    pub school_value: f64,
}

/// Hard eligibility of a pair. Ineligible pairs are absent from both lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Eligibility {
    Eligible,
    Ineligible,
    /// Eligible only if the policy allows this certification rule's extension.
    ByExtension(CertRule),
}

/// A [`World`] whose vectors disagree on how many teachers or schools there
/// are, whose pairs name a school twice or one that doesn't exist, or whose
/// taste noise is not a scale.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorldError {
    #[error("{what} has {actual} entries, expected {expected}")]
    LengthMismatch {
        what: &'static str,
        expected: usize,
        actual: usize,
    },

    #[error("teacher {teacher} lists school {school}, but there are only {schools}")]
    SchoolOutOfRange {
        teacher: usize,
        school: usize,
        schools: usize,
    },

    #[error("teacher {teacher} lists school {school} twice")]
    DuplicatePair { teacher: usize, school: usize },

    #[error("taste noise must be finite and not negative")]
    InvalidTasteNoise,
}

impl World {
    /* Getters */

    /// Checks that every per-teacher and per-school vector has one entry per
    /// participant, every pair names an existing school once, and the taste
    /// noise is a scale.
    pub fn validate(&self) -> Result<(), WorldError> {
        let (n, m) = (self.teachers.len(), self.schools.len());
        let lengths = [
            ("seats", m, self.seats.len()),
            ("teacher features", n, self.features.teachers.len()),
            ("school features", m, self.features.schools.len()),
            ("pair features", n, self.features.pairs.len()),
        ];
        for (what, expected, actual) in lengths {
            if expected != actual {
                return Err(WorldError::LengthMismatch {
                    what,
                    expected,
                    actual,
                });
            }
        }
        let mut listed_by = vec![usize::MAX; m];
        for (teacher, row) in self.features.pairs.iter().enumerate() {
            for &PairFeatures { school, .. } in row {
                if school >= m {
                    return Err(WorldError::SchoolOutOfRange {
                        teacher,
                        school,
                        schools: m,
                    });
                }
                if listed_by[school] == teacher {
                    return Err(WorldError::DuplicatePair { teacher, school });
                }
                listed_by[school] = teacher;
            }
        }
        if !(self.taste_noise.is_finite() && self.taste_noise >= 0.0) {
            return Err(WorldError::InvalidTasteNoise);
        }
        Ok(())
    }

    /// Whether school `j` is hard-to-staff.
    pub fn is_hard_to_staff(&self, j: usize) -> bool {
        self.features.schools[j].hard_to_staff
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> PairFeatures {
        PairFeatures {
            school: 0,
            eligibility: Eligibility::Eligible,
            teacher_value: 1.0,
            school_value: 1.0,
        }
    }

    fn alice_and_ps_11() -> World {
        World {
            teachers: vec!["Alice".into()],
            schools: vec!["P.S. 11".into()],
            seats: vec![1],
            features: Features {
                teachers: vec![TeacherFeatures {
                    excessed: false,
                    outside_option: 0.0,
                }],
                schools: vec![SchoolFeatures {
                    hard_to_staff: true,
                    outside_option: 0.0,
                }],
                pairs: vec![vec![pair()]],
            },
            taste_noise: 1.0,
        }
    }

    #[test]
    fn alice_and_ps_11_make_a_valid_world() {
        assert_eq!(alice_and_ps_11().validate(), Ok(()));
    }

    #[test]
    fn ps_11_without_a_seat_count_is_rejected() {
        let mut world = alice_and_ps_11();
        world.seats.clear();
        assert_eq!(
            world.validate(),
            Err(WorldError::LengthMismatch {
                what: "seats",
                expected: 1,
                actual: 0,
            })
        );
    }

    #[test]
    fn alice_with_no_schools_at_all_is_still_a_valid_world() {
        let mut world = alice_and_ps_11();
        world.features.pairs[0].clear();
        assert_eq!(world.validate(), Ok(()));
    }

    #[test]
    fn alice_listing_a_school_that_does_not_exist_is_rejected() {
        let mut world = alice_and_ps_11();
        world.features.pairs[0][0].school = 1;
        assert_eq!(
            world.validate(),
            Err(WorldError::SchoolOutOfRange {
                teacher: 0,
                school: 1,
                schools: 1,
            })
        );
    }

    #[test]
    fn alice_listing_ps_11_twice_is_rejected() {
        let mut world = alice_and_ps_11();
        world.features.pairs[0].push(pair());
        assert_eq!(
            world.validate(),
            Err(WorldError::DuplicatePair {
                teacher: 0,
                school: 0,
            })
        );
    }

    #[test]
    fn negative_or_nan_taste_noise_is_rejected() {
        for noise in [-1.0, f64::NAN, f64::INFINITY] {
            let mut world = alice_and_ps_11();
            world.taste_noise = noise;
            assert_eq!(world.validate(), Err(WorldError::InvalidTasteNoise));
        }
    }
}
