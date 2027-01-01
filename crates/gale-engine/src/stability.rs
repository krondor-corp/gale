//! Stability verification for many-to-one matchings in `O(total_list_length)`.

use serde::{Deserialize, Serialize};

use crate::instance::{ApplicantId, EmployerId, Instance, UNRANKED};
use crate::matching::Matching;

/// Why a pair `(applicant, employer)` invalidates stability of a matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BlockingReason {
    /// Both sides find each other acceptable, the applicant prefers this
    /// employer to their current match, and the employer has an unfilled seat.
    OpenSeat,
    /// Both sides find each other acceptable, the applicant prefers this
    /// employer to their current match, and the employer strictly prefers this
    /// applicant to a currently assigned applicant.
    PrefersOver(ApplicantId),
    /// The applicant is matched to an employer absent from their preference list.
    UnacceptableToApplicant,
    /// The employer is matched to an applicant absent from its preference list.
    UnacceptableToEmployer,
    /// The employer holds more applicants than its capacity allows.
    OverCapacity,
}

/// A blocking pair (or individual-rationality / capacity violation) witnessing
/// that a [`Matching`] is not stable for an [`Instance`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BlockingPair {
    pub applicant: ApplicantId,
    pub employer: EmployerId,
    pub reason: BlockingReason,
}

/// Checks whether `matching` is stable with respect to `instance`.
///
/// A matching is stable iff:
/// 1. Every matched pair is mutually acceptable (individual rationality),
/// 2. No employer exceeds its capacity, and
/// 3. No mutually acceptable pair `(a, e)` prefers each other over their
///    current state (where `e` either has an open seat or prefers `a` to at
///    least one currently matched applicant).
///
/// Runs in `O(applicants + employers + total_list_length)` time and returns
/// blocking pairs in deterministic order.
pub fn is_stable(instance: &Instance, matching: &Matching) -> Result<(), Vec<BlockingPair>> {
    let mut violations = Vec::new();

    // Pass 1: for each applicant, verify their assigned employer is acceptable
    // and collect all employers strictly preferred to their current assignment.
    let mut preferred_limits = vec![0usize; instance.applicants];
    let mut emp_candidate_degree = vec![0usize; instance.employers];
    let mut total_candidates = 0usize;

    for (a_idx, prefs) in instance
        .applicant_prefs
        .iter()
        .take(instance.applicants)
        .enumerate()
    {
        let applicant = ApplicantId::new(a_idx as u32);
        let limit = match matching.employer_of(applicant) {
            None => prefs.len(),
            Some(assigned) => match prefs.iter().position(|&e| e == assigned) {
                Some(pos) => pos,
                None => {
                    violations.push(BlockingPair {
                        applicant,
                        employer: assigned,
                        reason: BlockingReason::UnacceptableToApplicant,
                    });
                    prefs.len()
                }
            },
        };
        preferred_limits[a_idx] = limit;
        for &employer in &prefs[..limit] {
            if employer.index() < instance.employers {
                emp_candidate_degree[employer.index()] += 1;
                total_candidates += 1;
            }
        }
    }

    // Build CSR of candidate applicants grouped by employer.
    let mut by_emp_offsets = Vec::with_capacity(instance.employers + 1);
    let mut acc = 0usize;
    for &deg in &emp_candidate_degree {
        by_emp_offsets.push(acc);
        acc += deg;
    }
    by_emp_offsets.push(acc);

    let mut cursor = by_emp_offsets[..instance.employers].to_vec();
    let mut candidates_by_emp = vec![ApplicantId::new(0); total_candidates];
    for (a_idx, prefs) in instance
        .applicant_prefs
        .iter()
        .take(instance.applicants)
        .enumerate()
    {
        let applicant = ApplicantId::new(a_idx as u32);
        let limit = preferred_limits[a_idx];
        for &employer in &prefs[..limit] {
            let e_idx = employer.index();
            if e_idx < instance.employers {
                let pos = cursor[e_idx];
                candidates_by_emp[pos] = applicant;
                cursor[e_idx] = pos + 1;
            }
        }
    }

    // Pass 2: for each employer, evaluate current matches and check whether
    // any candidate applicant forms a blocking pair.
    let mut rank_scratch = vec![UNRANKED; instance.applicants];
    for (e_idx, prefs) in instance
        .employer_prefs
        .iter()
        .take(instance.employers)
        .enumerate()
    {
        let employer = EmployerId::new(e_idx as u32);
        let cap = instance.capacity.get(e_idx).copied().unwrap_or(0) as usize;

        for (rank, &applicant) in prefs.iter().enumerate() {
            if applicant.index() < instance.applicants {
                rank_scratch[applicant.index()] = rank as u32;
            }
        }

        let matched = matching.applicants_of(employer);
        let mut worst_rank: Option<u32> = None;
        let mut worst_applicant: Option<ApplicantId> = None;

        for &applicant in matched {
            let r = rank_scratch
                .get(applicant.index())
                .copied()
                .unwrap_or(UNRANKED);
            if r == UNRANKED {
                violations.push(BlockingPair {
                    applicant,
                    employer,
                    reason: BlockingReason::UnacceptableToEmployer,
                });
            }
            if worst_rank.is_none_or(|w| r > w) {
                worst_rank = Some(r);
                worst_applicant = Some(applicant);
            }
        }

        if matched.len() > cap {
            // Report the excess applicants beyond capacity (worst-ranked first).
            let mut ranked_matches: Vec<(u32, ApplicantId)> = matched
                .iter()
                .map(|&a| {
                    let r = rank_scratch.get(a.index()).copied().unwrap_or(UNRANKED);
                    (r, a)
                })
                .collect();
            ranked_matches.sort_unstable();
            for &(_, applicant) in &ranked_matches[cap..] {
                violations.push(BlockingPair {
                    applicant,
                    employer,
                    reason: BlockingReason::OverCapacity,
                });
            }
        }

        if cap > 0 {
            let start = by_emp_offsets[e_idx];
            let end = by_emp_offsets[e_idx + 1];
            for &applicant in &candidates_by_emp[start..end] {
                let r = rank_scratch[applicant.index()];
                if r == UNRANKED {
                    continue;
                }
                if matched.len() < cap {
                    violations.push(BlockingPair {
                        applicant,
                        employer,
                        reason: BlockingReason::OpenSeat,
                    });
                } else if let (Some(w_rank), Some(w_app)) = (worst_rank, worst_applicant) {
                    if r < w_rank {
                        violations.push(BlockingPair {
                            applicant,
                            employer,
                            reason: BlockingReason::PrefersOver(w_app),
                        });
                    }
                }
            }
        }

        for &applicant in prefs {
            if applicant.index() < instance.applicants {
                rank_scratch[applicant.index()] = UNRANKED;
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        violations.sort();
        violations.dedup();
        Err(violations)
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
    fn swapped_matches_create_a_blocking_pair() {
        // Alice and P.S. 11 are each other's top choice, as are Bob and P.S. 42.
        let instance = Instance {
            applicants: 2,
            employers: 2,
            applicant_prefs: vec![vec![PS_11, PS_42], vec![PS_42, PS_11]],
            employer_prefs: vec![vec![ALICE, BOB], vec![BOB, ALICE]],
            capacity: vec![1, 1],
        };

        // Give each applicant their second choice instead.
        let swapped =
            Matching::from_assignments(&instance, vec![Some(PS_42), Some(PS_11)]).unwrap();

        let err = is_stable(&instance, &swapped).unwrap_err();
        assert_eq!(
            err,
            vec![
                BlockingPair {
                    applicant: ALICE,
                    employer: PS_11,
                    reason: BlockingReason::PrefersOver(BOB),
                },
                BlockingPair {
                    applicant: BOB,
                    employer: PS_42,
                    reason: BlockingReason::PrefersOver(ALICE),
                },
            ]
        );
    }

    #[test]
    fn leaving_an_acceptable_seat_empty_is_a_blocking_pair() {
        let instance = Instance {
            applicants: 1,
            employers: 1,
            applicant_prefs: vec![vec![PS_11]],
            employer_prefs: vec![vec![ALICE]],
            capacity: vec![1],
        };
        let empty = Matching::from_assignments(&instance, vec![None]).unwrap();

        let err = is_stable(&instance, &empty).unwrap_err();
        assert_eq!(
            err,
            vec![BlockingPair {
                applicant: ALICE,
                employer: PS_11,
                reason: BlockingReason::OpenSeat,
            }]
        );
    }

    #[test]
    fn over_capacity_and_unacceptable_matches_are_caught() {
        // P.S. 11 has 1 seat and only accepts Alice.
        let instance = Instance {
            applicants: 2,
            employers: 1,
            applicant_prefs: vec![vec![PS_11], vec![]],
            employer_prefs: vec![vec![ALICE]],
            capacity: vec![1],
        };
        let broken = Matching::from_assignments(&instance, vec![Some(PS_11), Some(PS_11)]).unwrap();

        let err = is_stable(&instance, &broken).unwrap_err();
        assert!(err.contains(&BlockingPair {
            applicant: BOB,
            employer: PS_11,
            reason: BlockingReason::UnacceptableToApplicant,
        }));
        assert!(err.contains(&BlockingPair {
            applicant: BOB,
            employer: PS_11,
            reason: BlockingReason::UnacceptableToEmployer,
        }));
        assert!(err.contains(&BlockingPair {
            applicant: BOB,
            employer: PS_11,
            reason: BlockingReason::OverCapacity,
        }));
    }
}
