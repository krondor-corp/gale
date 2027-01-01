//! Comparing two matchings: who moved, who gained a match, and who lost one.

use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::instance::{ApplicantId, EmployerId};
use crate::matching::Matching;

/// An applicant who was matched in both runs but assigned to a different employer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedMatch {
    pub applicant: ApplicantId,
    pub from: EmployerId,
    pub to: EmployerId,
}

/// An applicant who either gained or lost a match between two runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedMatch {
    pub applicant: ApplicantId,
    pub employer: EmployerId,
}

/// Structural difference between two [`Matching`]s (`before` -> `after`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchingDiff {
    /// Applicants matched to different employers in `before` vs `after`.
    pub moved: Vec<MovedMatch>,
    /// Applicants unmatched in `before` who became matched in `after`.
    pub gained: Vec<ChangedMatch>,
    /// Applicants matched in `before` who became unmatched in `after`.
    pub lost: Vec<ChangedMatch>,
    /// Number of applicants whose assignment (or unmatched state) did not change.
    pub unchanged: usize,
}

impl MatchingDiff {
    /* Getters */

    /// Returns `true` when no applicant moved, gained, or lost a match.
    pub fn is_empty(&self) -> bool {
        self.moved.is_empty() && self.gained.is_empty() && self.lost.is_empty()
    }
}

/// Computes the applicant-level diff from `before` to `after`.
///
/// Both matchings must cover the same number of applicants; otherwise returns
/// [`EngineError::AssignmentLengthMismatch`]. Output vectors are ordered by
/// ascending [`ApplicantId`].
pub fn diff(before: &Matching, after: &Matching) -> Result<MatchingDiff, EngineError> {
    let a = before.applicant_assignments();
    let b = after.applicant_assignments();
    if a.len() != b.len() {
        return Err(EngineError::AssignmentLengthMismatch {
            expected: a.len(),
            actual: b.len(),
        });
    }

    let mut moved = Vec::new();
    let mut gained = Vec::new();
    let mut lost = Vec::new();
    let mut unchanged = 0usize;

    for (idx, (&old, &new)) in a.iter().zip(b.iter()).enumerate() {
        let applicant = ApplicantId::new(idx as u32);
        match (old, new) {
            (None, None) => unchanged += 1,
            (Some(e1), Some(e2)) if e1 == e2 => unchanged += 1,
            (Some(from), Some(to)) => moved.push(MovedMatch {
                applicant,
                from,
                to,
            }),
            (None, Some(employer)) => gained.push(ChangedMatch {
                applicant,
                employer,
            }),
            (Some(employer), None) => lost.push(ChangedMatch {
                applicant,
                employer,
            }),
        }
    }

    Ok(MatchingDiff {
        moved,
        gained,
        lost,
        unchanged,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::Instance;

    const ALICE: ApplicantId = ApplicantId::new(0);
    const BOB: ApplicantId = ApplicantId::new(1);
    const CAROL: ApplicantId = ApplicantId::new(2);
    const DAVE: ApplicantId = ApplicantId::new(3);
    const PS_11: EmployerId = EmployerId::new(0);
    const PS_42: EmployerId = EmployerId::new(1);

    #[test]
    fn diff_classifies_unchanged_moved_gained_and_lost() {
        let instance = Instance {
            applicants: 4,
            employers: 2,
            applicant_prefs: vec![vec![PS_11, PS_42]; 4],
            employer_prefs: vec![vec![ALICE, BOB, CAROL, DAVE]; 2],
            capacity: vec![2, 2],
        };

        // Before: Alice at P.S. 11, Bob at P.S. 11, Carol unmatched, Dave at P.S. 42.
        let before = Matching::from_assignments(
            &instance,
            vec![Some(PS_11), Some(PS_11), None, Some(PS_42)],
        )
        .unwrap();

        // After: Alice stays at P.S. 11, Bob moves to P.S. 42, Carol gains P.S. 11, Dave loses P.S. 42.
        let after = Matching::from_assignments(
            &instance,
            vec![Some(PS_11), Some(PS_42), Some(PS_11), None],
        )
        .unwrap();

        let delta = diff(&before, &after).unwrap();
        assert!(!delta.is_empty());
        assert_eq!(delta.unchanged, 1);
        assert_eq!(
            delta.moved,
            vec![MovedMatch {
                applicant: BOB,
                from: PS_11,
                to: PS_42,
            }]
        );
        assert_eq!(
            delta.gained,
            vec![ChangedMatch {
                applicant: CAROL,
                employer: PS_11,
            }]
        );
        assert_eq!(
            delta.lost,
            vec![ChangedMatch {
                applicant: DAVE,
                employer: PS_42,
            }]
        );
    }

    #[test]
    fn diff_of_identical_matchings_is_empty() {
        let instance = Instance {
            applicants: 2,
            employers: 1,
            applicant_prefs: vec![vec![PS_11], vec![]],
            employer_prefs: vec![vec![ALICE]],
            capacity: vec![1],
        };
        let m = Matching::from_assignments(&instance, vec![Some(PS_11), None]).unwrap();

        let delta = diff(&m, &m).unwrap();
        assert!(delta.is_empty());
        assert_eq!(delta.unchanged, 2);
    }

    #[test]
    fn diff_rejects_matchings_with_different_applicant_counts() {
        let one = Instance {
            applicants: 1,
            employers: 1,
            applicant_prefs: vec![vec![PS_11]],
            employer_prefs: vec![vec![ALICE]],
            capacity: vec![1],
        };
        let two = Instance {
            applicants: 2,
            employers: 1,
            applicant_prefs: vec![vec![PS_11], vec![]],
            employer_prefs: vec![vec![ALICE]],
            capacity: vec![1],
        };
        let m1 = Matching::from_assignments(&one, vec![Some(PS_11)]).unwrap();
        let m2 = Matching::from_assignments(&two, vec![Some(PS_11), None]).unwrap();

        assert_eq!(
            diff(&m1, &m2),
            Err(EngineError::AssignmentLengthMismatch {
                expected: 1,
                actual: 2,
            })
        );
    }
}
