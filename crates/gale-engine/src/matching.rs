//! Output types: [`Proposer`], [`Matching`], [`RoundStats`], and [`TraceEvent`].

use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::instance::{ApplicantId, EmployerId, Instance};

/// Which side sends proposals in deferred acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Proposer {
    /// Applicants propose to employers (applicant-optimal stable matching).
    Applicants,
    /// Employers propose to applicants (employer-optimal stable matching).
    Employers,
}

/// Proposal and rejection counts recorded for a single synchronous round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundStats {
    /// 1-based round number.
    pub round: usize,
    /// Proposals sent during this round.
    pub proposals: usize,
    /// Rejections issued during this round (immediate rejections and displacements).
    pub rejections: usize,
}

/// Why a receiver rejected a proposal or displaced a previously held match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RejectionReason {
    /// The receiver does not list the proposer as acceptable.
    Unacceptable,
    /// The employer has capacity 0 and cannot hold any applicants.
    ZeroCapacity,
    /// The receiver is full and already holds strictly preferred partner(s).
    Outranked,
    /// The partner was previously held and displaced by a strictly preferred proposal.
    Displaced,
}

/// A replayable event emitted during deferred acceptance when tracing is enabled.
///
/// Combine with [`Matching::proposer`] to know which side initiated each
/// [`TraceEvent::Proposed`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TraceEvent {
    Proposed {
        round: usize,
        applicant: ApplicantId,
        employer: EmployerId,
    },
    TentativelyAccepted {
        round: usize,
        applicant: ApplicantId,
        employer: EmployerId,
    },
    Rejected {
        round: usize,
        applicant: ApplicantId,
        employer: EmployerId,
        reason: RejectionReason,
    },
}

/// The result of a many-to-one matching run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matching {
    #[serde(skip_serializing_if = "Option::is_none")]
    proposer: Option<Proposer>,
    applicant_assignments: Vec<Option<EmployerId>>,
    employer_assignments: Vec<Vec<ApplicantId>>,
    unmatched_applicants: Vec<ApplicantId>,
    unfilled_seats: Vec<u32>,
    rounds: Vec<RoundStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trace: Option<Vec<TraceEvent>>,
}

impl Matching {
    /// Builds a [`Matching`] from an applicant-indexed assignment vector.
    ///
    /// Useful for verifying or diffing matchings constructed outside the
    /// deferred-acceptance solver (for example, historical assignments or
    /// intentionally unstable test fixtures).
    pub fn from_assignments(
        instance: &Instance,
        applicant_assignments: Vec<Option<EmployerId>>,
    ) -> Result<Self, EngineError> {
        instance.validate_dimensions()?;
        if applicant_assignments.len() != instance.applicants {
            return Err(EngineError::AssignmentLengthMismatch {
                expected: instance.applicants,
                actual: applicant_assignments.len(),
            });
        }
        for (a_idx, &assigned) in applicant_assignments.iter().enumerate() {
            if let Some(employer) = assigned {
                if employer.index() >= instance.employers {
                    return Err(EngineError::EmployerOutOfRange {
                        applicant: ApplicantId::new(a_idx as u32),
                        employer,
                        employers: instance.employers,
                    });
                }
            }
        }
        Ok(Self::build(
            None,
            &instance.capacity,
            applicant_assignments,
            Vec::new(),
            None,
        ))
    }

    pub(crate) fn from_run(
        proposer: Proposer,
        capacity: &[u32],
        applicant_assignments: Vec<Option<EmployerId>>,
        rounds: Vec<RoundStats>,
        trace: Option<Vec<TraceEvent>>,
    ) -> Self {
        Self::build(
            Some(proposer),
            capacity,
            applicant_assignments,
            rounds,
            trace,
        )
    }

    fn build(
        proposer: Option<Proposer>,
        capacity: &[u32],
        applicant_assignments: Vec<Option<EmployerId>>,
        rounds: Vec<RoundStats>,
        trace: Option<Vec<TraceEvent>>,
    ) -> Self {
        let mut employer_assignments = vec![Vec::new(); capacity.len()];
        let mut unmatched_applicants = Vec::new();

        for (a_idx, &assigned) in applicant_assignments.iter().enumerate() {
            let applicant = ApplicantId::new(a_idx as u32);
            match assigned {
                Some(employer) => employer_assignments[employer.index()].push(applicant),
                None => unmatched_applicants.push(applicant),
            }
        }

        let unfilled_seats = capacity
            .iter()
            .zip(&employer_assignments)
            .map(|(&cap, assigned)| cap.saturating_sub(assigned.len() as u32))
            .collect();

        Self {
            proposer,
            applicant_assignments,
            employer_assignments,
            unmatched_applicants,
            unfilled_seats,
            rounds,
            trace,
        }
    }

    /* Getters */

    /// Which side proposed, if this matching was produced by deferred acceptance.
    pub fn proposer(&self) -> Option<Proposer> {
        self.proposer
    }

    /// The employer assigned to `applicant`, if any.
    pub fn employer_of(&self, applicant: ApplicantId) -> Option<EmployerId> {
        self.applicant_assignments
            .get(applicant.index())
            .copied()
            .flatten()
    }

    /// Applicants assigned to `employer`, in ascending [`ApplicantId`] order.
    pub fn applicants_of(&self, employer: EmployerId) -> &[ApplicantId] {
        self.employer_assignments
            .get(employer.index())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Slice indexed by [`ApplicantId`] giving each applicant's assigned employer.
    pub fn applicant_assignments(&self) -> &[Option<EmployerId>] {
        &self.applicant_assignments
    }

    /// Slice indexed by [`EmployerId`] giving each employer's assigned applicants.
    pub fn employer_assignments(&self) -> &[Vec<ApplicantId>] {
        &self.employer_assignments
    }

    /// All applicants who ended unmatched, in ascending [`ApplicantId`] order.
    pub fn unmatched_applicants(&self) -> &[ApplicantId] {
        &self.unmatched_applicants
    }

    /// Slice indexed by [`EmployerId`] giving each employer's remaining open seats.
    pub fn unfilled_seats(&self) -> &[u32] {
        &self.unfilled_seats
    }

    /// Remaining open seats at `employer`.
    pub fn unfilled_seats_of(&self, employer: EmployerId) -> u32 {
        self.unfilled_seats
            .get(employer.index())
            .copied()
            .unwrap_or(0)
    }

    /// Total number of seats left unfilled across all employers.
    pub fn total_unfilled_seats(&self) -> u64 {
        self.unfilled_seats.iter().map(|&s| u64::from(s)).sum()
    }

    /// Total number of matched applicants (equivalently, filled seats).
    pub fn matched_count(&self) -> usize {
        self.applicant_assignments.len() - self.unmatched_applicants.len()
    }

    /// Per-round proposal and rejection counts.
    pub fn rounds(&self) -> &[RoundStats] {
        &self.rounds
    }

    /// Recorded trace events, when produced with tracing enabled.
    pub fn trace(&self) -> Option<&[TraceEvent]> {
        self.trace.as_deref()
    }
}
