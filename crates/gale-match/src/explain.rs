//! Why a participant got what it got in a run: its ranked list with scores,
//! why it was ineligible for the rest, and every proposal it made or
//! received — who rejected whom, and in favour of whom.
//!
//! Lists, outcomes and the trace come from the stored run. Eligibility
//! reasons are recomputed from the graph at the run's pin (the rules are
//! deterministic, and storing every failing pair would not scale).

use std::collections::{BTreeMap, HashMap};

use gale_doe::{eligible, Market, Reason};
use gale_engine::{Proposer, RejectionReason};
use gale_store::{Database, ExternalId};
use serde::Serialize;

use crate::error::MatchError;
use crate::run::{
    EventKind, ListEntry, RunApplicant, RunEvent, RunId, RunRecord, RunVacancy, Side,
};

/// A counterpart the participant could not be matched with, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ineligible {
    pub counterpart: ExternalId,
    pub reasons: Vec<Reason>,
}

/// What became of one proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ProposalOutcome {
    /// Accepted, and still held when the run ended.
    Held,
    /// Rejected on the spot. `in_favor_of` is what the receiver held instead.
    Rejected {
        reason: RejectionReason,
        in_favor_of: Vec<ExternalId>,
    },
    /// Accepted, then dropped in round `round` in favour of `by`.
    Displaced { round: u32, by: ExternalId },
}

/// One proposal the participant made or received.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposal {
    pub round: u32,
    pub from: ExternalId,
    pub to: ExternalId,
    #[serde(flatten)]
    pub outcome: ProposalOutcome,
}

/// Everything `gale explain` shows.
#[derive(Debug, Clone, Serialize)]
pub struct Explanation {
    pub run: RunRecord,
    pub side: Side,
    pub id: ExternalId,
    pub label: String,
    /// The vacancy an applicant got, or the applicants holding a vacancy's seats.
    pub matched: Vec<ExternalId>,
    /// A vacancy's seats.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seats: Option<u32>,
    /// How many counterparts passed the hard rules.
    pub eligible: usize,
    /// Its ranked list, best first.
    pub list: Vec<ListEntry>,
    pub ineligible: Vec<Ineligible>,
    pub proposals: Vec<Proposal>,
    /// Labels of every participant named above.
    pub labels: BTreeMap<ExternalId, String>,
}

/// Explain `participant` (an applicant or vacancy external id) in `run`.
pub fn explain(db: &Database, run: RunId, participant: &str) -> Result<Explanation, MatchError> {
    let record = RunRecord::get(run, db)?;
    let applicants = RunApplicant::for_run(run, db)?;
    let vacancies = RunVacancy::for_run(run, db)?;
    let labels: BTreeMap<ExternalId, String> = applicants
        .iter()
        .map(|a| (a.applicant.clone(), a.label.clone()))
        .chain(
            vacancies
                .iter()
                .map(|v| (v.vacancy.clone(), v.label.clone())),
        )
        .collect();

    let (side, id, matched, seats, eligible_count) = if let Some(a) = applicants
        .iter()
        .find(|a| a.applicant.as_str() == participant)
    {
        let matched = a.vacancy.iter().cloned().collect();
        (
            Side::Applicant,
            a.applicant.clone(),
            matched,
            None,
            a.eligible,
        )
    } else if let Some(v) = vacancies.iter().find(|v| v.vacancy.as_str() == participant) {
        let matched = applicants
            .iter()
            .filter(|a| a.vacancy.as_ref() == Some(&v.vacancy))
            .map(|a| a.applicant.clone())
            .collect();
        (
            Side::Vacancy,
            v.vacancy.clone(),
            matched,
            Some(v.seats),
            v.eligible,
        )
    } else {
        return Err(MatchError::NotInRun {
            run,
            participant: participant.to_string(),
        });
    };

    let list = ListEntry::for_owner(run, side, id.as_str(), db)?;
    let ineligible = ineligible(db, &record, side, &id)?;
    let events = RunEvent::for_run(run, db)?;
    let proposals = replay(&events, record.proposer, side, &id);
    let label = labels.get(&id).cloned().unwrap_or_default();
    Ok(Explanation {
        run: record,
        side,
        label,
        matched,
        seats,
        eligible: eligible_count,
        list,
        ineligible,
        proposals,
        labels,
        id,
    })
}

/// The hard-rule failures of `id` against every counterpart, at the run's pin.
fn ineligible(
    db: &Database,
    run: &RunRecord,
    side: Side,
    id: &ExternalId,
) -> Result<Vec<Ineligible>, MatchError> {
    let market = Market::from_snapshot(&run.pin.snapshot(db)?);
    let on = run.pin.hiring_date();
    let mut out = Vec::new();
    match side {
        Side::Applicant => {
            let Some(a) = market.applicants.iter().find(|a| &a.node.external_id == id) else {
                return Ok(out);
            };
            for v in &market.vacancies {
                if let Err(reasons) = eligible(&a.applicant, &v.vacancy, on) {
                    out.push(Ineligible {
                        counterpart: v.node.external_id.clone(),
                        reasons,
                    });
                }
            }
        }
        Side::Vacancy => {
            let Some(v) = market.vacancies.iter().find(|v| &v.node.external_id == id) else {
                return Ok(out);
            };
            for a in &market.applicants {
                if let Err(reasons) = eligible(&a.applicant, &v.vacancy, on) {
                    out.push(Ineligible {
                        counterpart: a.node.external_id.clone(),
                        reasons,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Replay the trace, keeping the proposals that involve `id`.
///
/// Receivers' holdings are tracked as events go by, so a rejection can name
/// what the receiver held instead, and a displacement the newcomer (the
/// engine emits the displacer's acceptance right after the displacement).
fn replay(events: &[RunEvent], proposer: Proposer, side: Side, id: &ExternalId) -> Vec<Proposal> {
    let involves = |e: &RunEvent| match side {
        Side::Applicant => &e.applicant == id,
        Side::Vacancy => &e.vacancy == id,
    };
    // Applicants propose: each vacancy holds applicants. Employers propose:
    // each applicant holds one vacancy.
    let mut vacancy_holds: HashMap<&ExternalId, Vec<&ExternalId>> = HashMap::new();
    let mut applicant_holds: HashMap<&ExternalId, &ExternalId> = HashMap::new();
    let mut open: HashMap<(&ExternalId, &ExternalId), usize> = HashMap::new();
    let mut out: Vec<Proposal> = Vec::new();

    for (k, e) in events.iter().enumerate() {
        let pair = (&e.applicant, &e.vacancy);
        match e.kind {
            EventKind::Proposed => {
                if involves(e) {
                    let (from, to) = match proposer {
                        Proposer::Applicants => (&e.applicant, &e.vacancy),
                        Proposer::Employers => (&e.vacancy, &e.applicant),
                    };
                    open.insert(pair, out.len());
                    out.push(Proposal {
                        round: e.round,
                        from: from.clone(),
                        to: to.clone(),
                        outcome: ProposalOutcome::Held,
                    });
                }
            }
            EventKind::Accepted => match proposer {
                Proposer::Applicants => vacancy_holds
                    .entry(&e.vacancy)
                    .or_default()
                    .push(&e.applicant),
                Proposer::Employers => {
                    applicant_holds.insert(&e.applicant, &e.vacancy);
                }
            },
            EventKind::Rejected => {
                let reason = e.reason.unwrap_or(RejectionReason::Outranked);
                let outcome = if reason == RejectionReason::Displaced {
                    let next = events.get(k + 1);
                    let by = match proposer {
                        Proposer::Applicants => {
                            if let Some(held) = vacancy_holds.get_mut(&e.vacancy) {
                                held.retain(|a| *a != &e.applicant);
                            }
                            next.map(|n| n.applicant.clone())
                        }
                        Proposer::Employers => {
                            applicant_holds.remove(&e.applicant);
                            next.map(|n| n.vacancy.clone())
                        }
                    };
                    by.map(|by| ProposalOutcome::Displaced { round: e.round, by })
                } else {
                    let in_favor_of = match proposer {
                        Proposer::Applicants => vacancy_holds
                            .get(&e.vacancy)
                            .map(|h| h.iter().map(|a| (*a).clone()).collect())
                            .unwrap_or_default(),
                        Proposer::Employers => applicant_holds
                            .get(&e.applicant)
                            .map(|v| vec![(*v).clone()])
                            .unwrap_or_default(),
                    };
                    Some(ProposalOutcome::Rejected {
                        reason,
                        in_favor_of,
                    })
                };
                if let (Some(idx), Some(outcome)) = (open.remove(&pair), outcome) {
                    out[idx].outcome = outcome;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
