//! Many-to-one deferred acceptance (hospitals/residents), either side proposing.
//!
//! Both [`Proposer::Applicants`] and [`Proposer::Employers`] run in strict
//! `O(applicants + employers + total_list_length)` time and are completely
//! deterministic.

mod applicant_proposing;
mod employer_proposing;

use crate::error::EngineError;
use crate::instance::Instance;
use crate::matching::{Matching, Proposer};

/// Runs many-to-one Gale–Shapley deferred acceptance on `instance` with
/// `proposer` making proposals.
///
/// Named `deferred_acceptance` rather than `match` because `match` is a Rust
/// keyword. Runs in `O(applicants + employers + total_list_length)` time and
/// is deterministic. Returns a [`Matching`] without a trace; call
/// [`deferred_acceptance_with_trace`] to capture replayable [`crate::TraceEvent`]s.
pub fn deferred_acceptance(
    instance: &Instance,
    proposer: Proposer,
) -> Result<Matching, EngineError> {
    match proposer {
        Proposer::Applicants => applicant_proposing::run::<false>(instance),
        Proposer::Employers => employer_proposing::run::<false>(instance),
    }
}

/// Runs many-to-one deferred acceptance and records every proposal, tentative
/// acceptance, and rejection in [`Matching::trace`] so callers (such as
/// `explain`) can replay the run.
pub fn deferred_acceptance_with_trace(
    instance: &Instance,
    proposer: Proposer,
) -> Result<Matching, EngineError> {
    match proposer {
        Proposer::Applicants => applicant_proposing::run::<true>(instance),
        Proposer::Employers => employer_proposing::run::<true>(instance),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::{ApplicantId, EmployerId};

    const ALICE: ApplicantId = ApplicantId::new(0);
    const PS_11: EmployerId = EmployerId::new(0);
    const PS_42: EmployerId = EmployerId::new(1);

    #[test]
    fn both_proposers_reject_malformed_instances() {
        let duplicate_emp = Instance {
            applicants: 1,
            employers: 2,
            applicant_prefs: vec![vec![PS_11, PS_11]],
            employer_prefs: vec![vec![ALICE], vec![]],
            capacity: vec![1, 1],
        };
        let duplicate_app = Instance {
            applicants: 1,
            employers: 1,
            applicant_prefs: vec![vec![PS_11]],
            employer_prefs: vec![vec![ALICE, ALICE]],
            capacity: vec![1],
        };
        let bad_capacity_len = Instance {
            applicants: 1,
            employers: 2,
            applicant_prefs: vec![vec![PS_11, PS_42]],
            employer_prefs: vec![vec![ALICE], vec![]],
            capacity: vec![1],
        };

        for proposer in [Proposer::Applicants, Proposer::Employers] {
            assert_eq!(
                deferred_acceptance(&duplicate_emp, proposer),
                Err(EngineError::DuplicateEmployerPreference {
                    applicant: ALICE,
                    employer: PS_11,
                })
            );
            assert_eq!(
                deferred_acceptance(&duplicate_app, proposer),
                Err(EngineError::DuplicateApplicantPreference {
                    employer: PS_11,
                    applicant: ALICE,
                })
            );
            assert_eq!(
                deferred_acceptance(&bad_capacity_len, proposer),
                Err(EngineError::CapacityLengthMismatch {
                    expected: 2,
                    actual: 1,
                })
            );
        }
    }
}
