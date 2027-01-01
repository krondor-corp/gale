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
}

/// Everything a policy reads to score and filter pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct Features {
    /// One per teacher.
    pub teachers: Vec<TeacherFeatures>,
    /// One per school.
    pub schools: Vec<SchoolFeatures>,
    /// `pairs[i][j]`: teacher `i` with school `j`.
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

/// A [`World`] whose vectors disagree on how many teachers or schools there are.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorldError {
    #[error("{what} has {actual} entries, expected {expected}")]
    LengthMismatch {
        what: &'static str,
        expected: usize,
        actual: usize,
    },

    #[error("pair features of teacher {teacher} have {actual} schools, expected {expected}")]
    PairRowMismatch {
        teacher: usize,
        expected: usize,
        actual: usize,
    },
}

impl World {
    /* Getters */

    /// Checks that every per-teacher and per-school vector has one entry per
    /// participant, and the pair matrix is teachers × schools.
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
        for (teacher, row) in self.features.pairs.iter().enumerate() {
            if row.len() != m {
                return Err(WorldError::PairRowMismatch {
                    teacher,
                    expected: m,
                    actual: row.len(),
                });
            }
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
    fn alice_missing_her_pair_with_ps_11_is_rejected() {
        let mut world = alice_and_ps_11();
        world.features.pairs[0].clear();
        assert_eq!(
            world.validate(),
            Err(WorldError::PairRowMismatch {
                teacher: 0,
                expected: 1,
                actual: 0,
            })
        );
    }
}
