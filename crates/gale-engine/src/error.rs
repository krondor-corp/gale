//! Error types for the matching engine.

use thiserror::Error;

use crate::instance::{ApplicantId, EmployerId};

/// Errors produced when validating an [`crate::Instance`] or comparing matchings.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EngineError {
    #[error("applicant count ({0}) exceeds supported maximum")]
    TooManyApplicants(usize),

    #[error("employer count ({0}) exceeds supported maximum")]
    TooManyEmployers(usize),

    #[error("applicant_prefs length ({actual}) does not match applicants ({expected})")]
    ApplicantPrefsLengthMismatch { expected: usize, actual: usize },

    #[error("employer_prefs length ({actual}) does not match employers ({expected})")]
    EmployerPrefsLengthMismatch { expected: usize, actual: usize },

    #[error("capacity length ({actual}) does not match employers ({expected})")]
    CapacityLengthMismatch { expected: usize, actual: usize },

    #[error(
        "applicant {applicant} ranks out-of-range employer {employer} (employers: {employers})"
    )]
    EmployerOutOfRange {
        applicant: ApplicantId,
        employer: EmployerId,
        employers: usize,
    },

    #[error(
        "employer {employer} ranks out-of-range applicant {applicant} (applicants: {applicants})"
    )]
    ApplicantOutOfRange {
        employer: EmployerId,
        applicant: ApplicantId,
        applicants: usize,
    },

    #[error("applicant {applicant} lists duplicate employer {employer}")]
    DuplicateEmployerPreference {
        applicant: ApplicantId,
        employer: EmployerId,
    },

    #[error("employer {employer} lists duplicate applicant {applicant}")]
    DuplicateApplicantPreference {
        employer: EmployerId,
        applicant: ApplicantId,
    },

    #[error("assignment length ({actual}) does not match applicants ({expected})")]
    AssignmentLengthMismatch { expected: usize, actual: usize },
}
