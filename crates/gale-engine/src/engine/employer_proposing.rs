//! Employer-proposing many-to-one deferred acceptance.

use crate::error::EngineError;
use crate::instance::{EmployerId, Instance, UNRANKED};
use crate::matching::{Matching, Proposer, RejectionReason, RoundStats, TraceEvent};
use crate::rank::ApplicantRanksForEmployers;

pub(super) fn run<const TRACE: bool>(instance: &Instance) -> Result<Matching, EngineError> {
    let app_ranks = ApplicantRanksForEmployers::build(instance)?;

    let mut next_proposal = vec![0usize; instance.employers];
    let mut held_count = vec![0u32; instance.employers];
    let mut in_next_active = vec![false; instance.employers];

    let mut applicant_match = vec![None; instance.applicants];
    let mut applicant_match_rank = vec![UNRANKED; instance.applicants];

    let mut active: Vec<EmployerId> = (0..instance.employers)
        .filter(|&e| instance.capacity[e] > 0 && !instance.employer_prefs[e].is_empty())
        .map(|e| EmployerId::new(e as u32))
        .collect();
    let mut round_plan: Vec<(EmployerId, usize)> = Vec::new();
    let mut next_active = Vec::new();

    let mut rounds = Vec::new();
    let mut trace = TRACE.then(Vec::new);
    let mut round_num = 0usize;

    loop {
        // Snapshot open seats entering this round so proposals within a round
        // are synchronous and displacements are refilled on the next round.
        round_plan.clear();
        for &employer in &active {
            let e_idx = employer.index();
            let remaining = instance.employer_prefs[e_idx].len() - next_proposal[e_idx];
            let vacancies = (instance.capacity[e_idx] - held_count[e_idx]) as usize;
            let to_send = remaining.min(vacancies);
            if to_send > 0 {
                round_plan.push((employer, to_send));
            }
        }
        if round_plan.is_empty() {
            break;
        }

        round_num += 1;
        let mut proposals = 0usize;
        let mut rejections = 0usize;
        next_active.clear();

        for &(employer, to_send) in &round_plan {
            let e_idx = employer.index();
            let base = app_ranks.emp_offsets[e_idx];

            for _ in 0..to_send {
                let k = next_proposal[e_idx];
                next_proposal[e_idx] = k + 1;

                let applicant = instance.employer_prefs[e_idx][k];
                let a_idx = applicant.index();
                let rank = app_ranks.ranks[base + k];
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
                    if !in_next_active[e_idx] {
                        in_next_active[e_idx] = true;
                        next_active.push(employer);
                    }
                    continue;
                }

                match applicant_match[a_idx] {
                    None => {
                        applicant_match[a_idx] = Some(employer);
                        applicant_match_rank[a_idx] = rank;
                        held_count[e_idx] += 1;
                        if TRACE {
                            if let Some(events) = trace.as_mut() {
                                events.push(TraceEvent::TentativelyAccepted {
                                    round: round_num,
                                    applicant,
                                    employer,
                                });
                            }
                        }
                    }
                    Some(current_emp) => {
                        if rank < applicant_match_rank[a_idx] {
                            let old_idx = current_emp.index();
                            held_count[old_idx] -= 1;
                            held_count[e_idx] += 1;
                            applicant_match[a_idx] = Some(employer);
                            applicant_match_rank[a_idx] = rank;
                            rejections += 1;

                            if TRACE {
                                if let Some(events) = trace.as_mut() {
                                    events.push(TraceEvent::Rejected {
                                        round: round_num,
                                        applicant,
                                        employer: current_emp,
                                        reason: RejectionReason::Displaced,
                                    });
                                    events.push(TraceEvent::TentativelyAccepted {
                                        round: round_num,
                                        applicant,
                                        employer,
                                    });
                                }
                            }
                            if !in_next_active[old_idx] {
                                in_next_active[old_idx] = true;
                                next_active.push(current_emp);
                            }
                        } else {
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
                            if !in_next_active[e_idx] {
                                in_next_active[e_idx] = true;
                                next_active.push(employer);
                            }
                        }
                    }
                }
            }
        }

        for &employer in &next_active {
            in_next_active[employer.index()] = false;
        }

        rounds.push(RoundStats {
            round: round_num,
            proposals,
            rejections,
        });
        std::mem::swap(&mut active, &mut next_active);
    }

    Ok(Matching::from_run(
        Proposer::Employers,
        &instance.capacity,
        applicant_match,
        rounds,
        trace,
    ))
}
