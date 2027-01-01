//! Core input types: dense agent identifiers and matching [`Instance`].

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::EngineError;

/// Sentinel value reserved for "not ranked / unacceptable" in internal tables.
pub(crate) const UNRANKED: u32 = u32::MAX;

/// Dense 0-based identifier for an applicant in an [`Instance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ApplicantId(pub u32);

impl ApplicantId {
    /// Creates an applicant identifier from its 0-based index.
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /* Getters */

    /// Returns the 0-based slice index for this applicant.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for ApplicantId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Dense 0-based identifier for an employer in an [`Instance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EmployerId(pub u32);

impl EmployerId {
    /// Creates an employer identifier from its 0-based index.
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /* Getters */

    /// Returns the 0-based slice index for this employer.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for EmployerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A many-to-one (hospitals/residents) matching problem with strict,
/// possibly incomplete preference lists.
///
/// Applicants are indexed `0..applicants` and employers `0..employers`.
/// Each preference list is ordered from most preferred to least preferred
/// and must not contain duplicates. A side that is absent from the other
/// side's list is **unacceptable** to it and will never be matched with it.
///
/// # Note on Ties (Future Design)
///
/// Rankings are **strict** for now. Under strict rankings, deferred
/// acceptance runs in `O(total list length)`, produces a unique
/// proposer-optimal stable matching, and satisfies the Rural Hospitals
/// Theorem (the same agents are matched and the same number of seats are
/// filled in every stable matching).
///
/// When domain traits yield indifferent (tied) candidates in the future,
/// weak stability with incomplete lists makes maximum-cardinality stable
/// matching NP-hard, and the choice of tie-breaking affects which agents
/// match. To keep `gale-engine` pure, deterministic, and replayable:
///
/// - Keep `Instance` strict inside the engine core.
/// - Break ties in a preprocessing step (e.g., `break_ties(weak_instance, seed: u64) -> Instance`,
///   or inside `gale-doe` before handing an `Instance` to the engine) using
///   an explicit caller-supplied `seed: u64` — never an OS RNG inside
///   `gale-engine`.
/// - Support single-lottery tie-breaking (one deterministic priority key per
///   applicant derived from `(seed, applicant_id)`, matching NYC DOE lottery
///   conventions) or multiple-lottery tie-breaking (keyed by
///   `(seed, owner_id, candidate_id)`), sorting only within each indifference
///   class so strict ordering is preserved and every run is reproducible
///   from `(traits, seed)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    pub applicants: usize,
    pub employers: usize,
    pub applicant_prefs: Vec<Vec<EmployerId>>,
    pub employer_prefs: Vec<Vec<ApplicantId>>,
    pub capacity: Vec<u32>,
}

impl Instance {
    /// Checks structural invariants: counts fit in `u32` (below the sentinel),
    /// vector lengths match counts, all referenced IDs are in range, and no
    /// preference list contains duplicates.
    pub fn validate(&self) -> Result<(), EngineError> {
        self.validate_dimensions()?;

        // Check applicant preference bounds and uniqueness in O(employers + L_A).
        let mut seen_emp = vec![UNRANKED; self.employers];
        for (a_idx, prefs) in self.applicant_prefs.iter().enumerate() {
            let stamp = a_idx as u32;
            let applicant = ApplicantId::new(stamp);
            for &employer in prefs {
                let e_idx = employer.index();
                if e_idx >= self.employers {
                    return Err(EngineError::EmployerOutOfRange {
                        applicant,
                        employer,
                        employers: self.employers,
                    });
                }
                if seen_emp[e_idx] == stamp {
                    return Err(EngineError::DuplicateEmployerPreference {
                        applicant,
                        employer,
                    });
                }
                seen_emp[e_idx] = stamp;
            }
        }

        // Check employer preference bounds and uniqueness in O(applicants + L_E).
        let mut seen_app = vec![UNRANKED; self.applicants];
        for (e_idx, prefs) in self.employer_prefs.iter().enumerate() {
            let stamp = e_idx as u32;
            let employer = EmployerId::new(stamp);
            for &applicant in prefs {
                let a_idx = applicant.index();
                if a_idx >= self.applicants {
                    return Err(EngineError::ApplicantOutOfRange {
                        employer,
                        applicant,
                        applicants: self.applicants,
                    });
                }
                if seen_app[a_idx] == stamp {
                    return Err(EngineError::DuplicateApplicantPreference {
                        employer,
                        applicant,
                    });
                }
                seen_app[a_idx] = stamp;
            }
        }

        Ok(())
    }

    pub(crate) fn validate_dimensions(&self) -> Result<(), EngineError> {
        if self.applicants >= UNRANKED as usize {
            return Err(EngineError::TooManyApplicants(self.applicants));
        }
        if self.employers >= UNRANKED as usize {
            return Err(EngineError::TooManyEmployers(self.employers));
        }
        if self.applicant_prefs.len() != self.applicants {
            return Err(EngineError::ApplicantPrefsLengthMismatch {
                expected: self.applicants,
                actual: self.applicant_prefs.len(),
            });
        }
        if self.employer_prefs.len() != self.employers {
            return Err(EngineError::EmployerPrefsLengthMismatch {
                expected: self.employers,
                actual: self.employer_prefs.len(),
            });
        }
        if self.capacity.len() != self.employers {
            return Err(EngineError::CapacityLengthMismatch {
                expected: self.employers,
                actual: self.capacity.len(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: ApplicantId = ApplicantId::new(0);
    const BOB: ApplicantId = ApplicantId::new(1);
    const PS_11: EmployerId = EmployerId::new(0);
    const PS_42: EmployerId = EmployerId::new(1);

    #[test]
    fn valid_instance_passes_validation() {
        let instance = Instance {
            applicants: 2,
            employers: 2,
            applicant_prefs: vec![vec![PS_11, PS_42], vec![PS_11]],
            employer_prefs: vec![vec![ALICE, BOB], vec![ALICE]],
            capacity: vec![1, 1],
        };
        assert_eq!(instance.validate(), Ok(()));
    }

    #[test]
    fn duplicate_employer_in_applicant_list_is_rejected() {
        let instance = Instance {
            applicants: 1,
            employers: 2,
            applicant_prefs: vec![vec![PS_11, PS_11]],
            employer_prefs: vec![vec![ALICE], vec![]],
            capacity: vec![1, 1],
        };
        assert_eq!(
            instance.validate(),
            Err(EngineError::DuplicateEmployerPreference {
                applicant: ALICE,
                employer: PS_11,
            })
        );
    }

    #[test]
    fn out_of_range_applicant_in_employer_list_is_rejected() {
        let instance = Instance {
            applicants: 1,
            employers: 1,
            applicant_prefs: vec![vec![PS_11]],
            employer_prefs: vec![vec![BOB]],
            capacity: vec![1],
        };
        assert_eq!(
            instance.validate(),
            Err(EngineError::ApplicantOutOfRange {
                employer: PS_11,
                applicant: BOB,
                applicants: 1,
            })
        );
    }
}
