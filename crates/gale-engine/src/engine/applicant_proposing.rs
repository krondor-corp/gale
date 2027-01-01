//! Applicant-proposing many-to-one deferred acceptance.

use crate::error::EngineError;
use crate::instance::{ApplicantId, Instance, UNRANKED};
use crate::matching::{Matching, Proposer, RejectionReason, RoundStats, TraceEvent};
use crate::rank::EmployerRanksForApplicants;

pub(super) fn run<const TRACE: bool>(instance: &Instance) -> Result<Matching, EngineError> {
    let emp_ranks = EmployerRanksForApplicants::build(instance)?;

    // Flat rank-indexed presence array per employer. Once an employer fills
    // capacity, `worst_rank` only ever walks downward, doing at most
    // |employer_prefs[e]| steps across the entire run (strictly O(L)).
    let mut emp_offsets = Vec::with_capacity(instance.employers + 1);
    let mut total_emp_prefs = 0usize;
    emp_offsets.push(0);
    for prefs in &instance.employer_prefs {
        total_emp_prefs += prefs.len();
        emp_offsets.push(total_emp_prefs);
    }

    let mut held = vec![false; total_emp_prefs];
    let mut held_count = vec![0u32; instance.employers];
    let mut worst_rank = vec![0usize; instance.employers];

    let mut next_proposal = vec![0usize; instance.applicants];
    let mut applicant_match = vec![None; instance.applicants];

    let mut active: Vec<ApplicantId> = (0..instance.applicants)
        .filter(|&a| !instance.applicant_prefs[a].is_empty())
        .map(|a| ApplicantId::new(a as u32))
        .collect();
    let mut next_active = Vec::new();

    let mut rounds = Vec::new();
    let mut trace = TRACE.then(Vec::new);
    let mut round_num = 0usize;

    while !active.is_empty() {
        round_num += 1;
        let mut proposals = 0usize;
        let mut rejections = 0usize;
        next_active.clear();

        for &applicant in &active {
            let a_idx = applicant.index();
            let k = next_proposal[a_idx];
            next_proposal[a_idx] = k + 1;

            let employer = instance.applicant_prefs[a_idx][k];
            let e_idx = employer.index();
            let rank = emp_ranks.ranks[emp_ranks.app_offsets[a_idx] + k];
            proposals += 1;

            if TRACE {
                if let Some(events) = trace.as_mut() {
                    events.push(TraceEvent::Proposed {
                        round: round_num,
                        applicant,
                        employer,
                    });
                }
            }

            if rank == UNRANKED {
                rejections += 1;
                if TRACE {
                    if let Some(events) = trace.as_mut() {
                        events.push(TraceEvent::Rejected {
                            round: round_num,
                            applicant,
                            employer,
                            reason: RejectionReason::Unacceptable,
                        });
                    }
                }
                if next_proposal[a_idx] < instance.applicant_prefs[a_idx].len() {
                    next_active.push(applicant);
                }
                continue;
            }

            let cap = instance.capacity[e_idx];
            if cap == 0 {
                rejections += 1;
                if TRACE {
                    if let Some(events) = trace.as_mut() {
                        events.push(TraceEvent::Rejected {
                            round: round_num,
                            applicant,
                            employer,
                            reason: RejectionReason::ZeroCapacity,
                        });
                    }
                }
                if next_proposal[a_idx] < instance.applicant_prefs[a_idx].len() {
                    next_active.push(applicant);
                }
                continue;
            }

            let r = rank as usize;
            let base = emp_offsets[e_idx];

            if held_count[e_idx] < cap {
                held[base + r] = true;
                held_count[e_idx] += 1;
                if held_count[e_idx] == 1 || r > worst_rank[e_idx] {
                    worst_rank[e_idx] = r;
                }
                applicant_match[a_idx] = Some(employer);
                if TRACE {
                    if let Some(events) = trace.as_mut() {
                        events.push(TraceEvent::TentativelyAccepted {
                            round: round_num,
                            applicant,
                            employer,
                        });
                    }
                }
            } else {
                let w = worst_rank[e_idx];
                if r > w {
                    rejections += 1;
                    if TRACE {
                        if let Some(events) = trace.as_mut() {
                            events.push(TraceEvent::Rejected {
                                round: round_num,
                                applicant,
                                employer,
                                reason: RejectionReason::Outranked,
                            });
                        }
                    }
                    if next_proposal[a_idx] < instance.applicant_prefs[a_idx].len() {
                        next_active.push(applicant);
                    }
                } else {
                    let displaced = instance.employer_prefs[e_idx][w];
                    held[base + w] = false;
                    held[base + r] = true;
                    applicant_match[displaced.index()] = None;
                    applicant_match[a_idx] = Some(employer);
                    rejections += 1;

                    let mut new_w = w - 1;
                    while !held[base + new_w] {
                        new_w -= 1;
                    }
                    worst_rank[e_idx] = new_w;

                    if TRACE {
                        if let Some(events) = trace.as_mut() {
                            events.push(TraceEvent::Rejected {
                                round: round_num,
                                applicant: displaced,
                                employer,
                                reason: RejectionReason::Displaced,
                            });
                            events.push(TraceEvent::TentativelyAccepted {
                                round: round_num,
                                applicant,
                                employer,
                            });
                        }
                    }
                    if next_proposal[displaced.index()]
                        < instance.applicant_prefs[displaced.index()].len()
                    {
                        next_active.push(displaced);
                    }
                }
            }
        }

        rounds.push(RoundStats {
            round: round_num,
            proposals,
            rejections,
        });
        std::mem::swap(&mut active, &mut next_active);
    }

    Ok(Matching::from_run(
        Proposer::Applicants,
        &instance.capacity,
        applicant_match,
        rounds,
        trace,
    ))
}
