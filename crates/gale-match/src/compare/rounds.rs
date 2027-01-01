//! How an outcome came about, as steps a reader can replay.

use gale_doe::Market;
use gale_engine::TraceEvent;
use gale_store::ExternalId;
use serde::{Deserialize, Serialize};

/// A change in who holds what: `applicant` is now held by `vacancy`, or by
/// nothing when they were turned away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub applicant: ExternalId,
    pub vacancy: Option<ExternalId>,
}

/// One step: how many applicants asked, how many were turned away, and what
/// changed by the end of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    pub asked: usize,
    pub turned_away: usize,
    pub moves: Vec<Hold>,
}

fn hold(market: &Market, applicant: usize, vacancy: Option<usize>) -> Hold {
    Hold {
        applicant: market.applicants[applicant].node.external_id.clone(),
        vacancy: vacancy.map(|j| market.vacancies[j].node.external_id.clone()),
    }
}

/// The rounds of deferred acceptance: each round's moves are the
/// differences between who was held before it and after it.
pub(crate) fn of_trace(market: &Market, trace: &[TraceEvent]) -> Vec<Round> {
    let mut held: Vec<Option<usize>> = vec![None; market.applicants.len()];
    let mut before = held.clone();
    let mut rounds: Vec<Round> = Vec::new();
    let close = |rounds: &mut Vec<Round>, held: &[Option<usize>], before: &mut Vec<_>| {
        if let Some(round) = rounds.last_mut() {
            round.moves = (0..held.len())
                .filter(|&i| held[i] != before[i])
                .map(|i| hold(market, i, held[i]))
                .collect();
            before.copy_from_slice(held);
        }
    };
    for event in trace {
        let number = match *event {
            TraceEvent::Proposed { round, .. }
            | TraceEvent::TentativelyAccepted { round, .. }
            | TraceEvent::Rejected { round, .. } => round,
        };
        if number > rounds.len() {
            close(&mut rounds, &held, &mut before);
            rounds.push(Round {
                asked: 0,
                turned_away: 0,
                moves: Vec::new(),
            });
        }
        let Some(current) = rounds.last_mut() else {
            continue;
        };
        match *event {
            TraceEvent::Proposed { .. } => current.asked += 1,
            TraceEvent::TentativelyAccepted {
                applicant,
                employer,
                ..
            } => held[applicant.index()] = Some(employer.index()),
            TraceEvent::Rejected {
                applicant,
                employer,
                ..
            } => {
                current.turned_away += 1;
                if held[applicant.index()] == Some(employer.index()) {
                    held[applicant.index()] = None;
                }
            }
        }
    }
    close(&mut rounds, &held, &mut before);
    rounds
}

/// The random draw, one applicant's turn per step.
pub(crate) fn of_turns(market: &Market, turns: &[(usize, Option<usize>)]) -> Vec<Round> {
    turns
        .iter()
        .map(|&(i, pick)| Round {
            asked: 1,
            turned_away: usize::from(pick.is_none()),
            moves: pick.map(|j| hold(market, i, Some(j))).into_iter().collect(),
        })
        .collect()
}
