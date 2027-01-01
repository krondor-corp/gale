//! Comparing two runs: who moved, and which trait changes between their
//! revisions plausibly caused it.
//!
//! A change is a plausible cause of an applicant's move when it touches:
//!
//! - the applicant itself (`own`);
//! - the vacancy it left or the one it got, or their schools;
//! - a rival: an applicant who took the seat it left, or who held the seat
//!   it got in the earlier run;
//! - failing all of those, the nearest change along a chain of rivals (a
//!   rival of a rival, and so on), found breadth first.
//!
//! A move with no plausible cause is reported as such rather than guessed
//! at; a change of policy or proposer between the runs is reported too.

mod changes;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use gale_store::{Database, ExternalId};
use serde::Serialize;

pub use changes::TraitChange;

use crate::error::MatchError;
use crate::run::{RunApplicant, RunId, RunRecord, RunVacancy};

/// How an applicant's outcome changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    /// Matched in both runs, to different vacancies.
    Moved,
    /// Unmatched (or absent) in the first run, matched in the second.
    Gained,
    /// Matched in the first run, unmatched (or absent) in the second.
    Lost,
}

/// How a trait change relates to a move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "link", rename_all = "snake_case")]
pub enum CauseLink {
    Own,
    OldVacancy,
    NewVacancy,
    OldSchool,
    NewSchool,
    /// A trait of a rival who took the old seat or held the new one.
    Rival {
        applicant: ExternalId,
    },
    /// A change reached through a chain of displacements: each applicant in
    /// `via` is a rival of the one before, and the change is on the last.
    Chain {
        via: Vec<ExternalId>,
    },
}

/// A plausible cause: an index into [`RunDiff::changes`] and how it relates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cause {
    pub change: usize,
    #[serde(flatten)]
    pub link: CauseLink,
}

/// One applicant whose outcome changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Move {
    pub applicant: ExternalId,
    pub kind: MoveKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<ExternalId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<ExternalId>,
    pub causes: Vec<Cause>,
}

/// Everything `gale diff` shows.
#[derive(Debug, Clone, Serialize)]
pub struct RunDiff {
    pub a: RunRecord,
    pub b: RunRecord,
    pub policy_changed: bool,
    pub proposer_changed: bool,
    pub moves: Vec<Move>,
    /// Applicants in both runs with the same outcome.
    pub unchanged: usize,
    /// Every trait that differs between the two runs' pins.
    pub changes: Vec<TraitChange>,
    /// Labels of every participant named above.
    pub labels: BTreeMap<ExternalId, String>,
}

/// Compare run `a` with run `b`.
pub fn diff_runs(db: &Database, a: RunId, b: RunId) -> Result<RunDiff, MatchError> {
    let (ra, rb) = (RunRecord::get(a, db)?, RunRecord::get(b, db)?);
    let changes = if ra.pin == rb.pin {
        Vec::new()
    } else {
        changes::trait_changes(&ra.pin.snapshot(db)?, &rb.pin.snapshot(db)?)
    };
    let (apps_a, apps_b) = (RunApplicant::for_run(a, db)?, RunApplicant::for_run(b, db)?);
    let (vacs_a, vacs_b) = (RunVacancy::for_run(a, db)?, RunVacancy::for_run(b, db)?);

    let outcome = |apps: &[RunApplicant]| -> HashMap<ExternalId, Option<ExternalId>> {
        apps.iter()
            .map(|x| (x.applicant.clone(), x.vacancy.clone()))
            .collect()
    };
    let (out_a, out_b) = (outcome(&apps_a), outcome(&apps_b));
    let school: HashMap<&ExternalId, &ExternalId> = vacs_a
        .iter()
        .chain(&vacs_b)
        .map(|v| (&v.vacancy, &v.school))
        .collect();
    let holders = |out: &HashMap<ExternalId, Option<ExternalId>>, v: &ExternalId| {
        out.iter()
            .filter(|(_, held)| held.as_ref() == Some(v))
            .map(|(x, _)| x.clone())
            .collect::<Vec<_>>()
    };
    let by_node: HashMap<&ExternalId, Vec<usize>> =
        changes
            .iter()
            .enumerate()
            .fold(HashMap::new(), |mut m, (i, c)| {
                m.entry(&c.node).or_default().push(i);
                m
            });

    let everyone: BTreeSet<&ExternalId> = out_a.keys().chain(out_b.keys()).collect();
    let mut moves = Vec::new();
    let mut rivals_of: HashMap<ExternalId, BTreeSet<ExternalId>> = HashMap::new();
    let mut unchanged = 0;
    for x in everyone {
        let from = out_a.get(x).cloned().flatten();
        let to = out_b.get(x).cloned().flatten();
        let kind = match (&from, &to) {
            (Some(f), Some(t)) if f != t => MoveKind::Moved,
            (None, Some(_)) => MoveKind::Gained,
            (Some(_), None) => MoveKind::Lost,
            _ => {
                if out_a.contains_key(x) && out_b.contains_key(x) {
                    unchanged += 1;
                }
                continue;
            }
        };

        let mut related: Vec<(&ExternalId, CauseLink)> = vec![(x, CauseLink::Own)];
        if let Some(f) = &from {
            related.push((f, CauseLink::OldVacancy));
            if let Some(s) = school.get(f) {
                related.push((s, CauseLink::OldSchool));
            }
        }
        if let Some(t) = &to {
            related.push((t, CauseLink::NewVacancy));
            if let Some(s) = school.get(t) {
                if Some(s) != from.as_ref().and_then(|f| school.get(f)) {
                    related.push((s, CauseLink::NewSchool));
                }
            }
        }
        let mut rivals: BTreeSet<ExternalId> = BTreeSet::new();
        if let Some(f) = &from {
            rivals.extend(holders(&out_b, f));
        }
        if let Some(t) = &to {
            rivals.extend(holders(&out_a, t));
        }
        rivals.remove(x);
        let mut causes = Vec::new();
        for (node, link) in related {
            for &i in by_node.get(node).into_iter().flatten() {
                causes.push(Cause {
                    change: i,
                    link: link.clone(),
                });
            }
        }
        rivals_of.insert(x.clone(), rivals);
        moves.push(Move {
            applicant: x.clone(),
            kind,
            from,
            to,
            causes,
        });
    }
    add_rival_causes(&mut moves, &rivals_of, &by_node);

    let labels = apps_a
        .iter()
        .chain(&apps_b)
        .map(|x| (x.applicant.clone(), x.label.clone()))
        .chain(
            vacs_a
                .iter()
                .chain(&vacs_b)
                .map(|v| (v.vacancy.clone(), v.label.clone())),
        )
        .collect();
    Ok(RunDiff {
        policy_changed: ra.policy_hash != rb.policy_hash,
        proposer_changed: ra.proposer != rb.proposer,
        a: ra,
        b: rb,
        moves,
        unchanged,
        changes,
        labels,
    })
}

/// Add each move's rival causes: changes to a rival's own traits; and for a
/// move still without a cause, the direct causes of the nearest mover along
/// the chain of rivals (breadth first), as [`CauseLink::Chain`].
fn add_rival_causes(
    moves: &mut [Move],
    rivals_of: &HashMap<ExternalId, BTreeSet<ExternalId>>,
    by_node: &HashMap<&ExternalId, Vec<usize>>,
) {
    let direct: HashMap<ExternalId, Vec<Cause>> = moves
        .iter()
        .map(|m| (m.applicant.clone(), m.causes.clone()))
        .collect();
    for m in moves.iter_mut() {
        let rivals = rivals_of.get(&m.applicant).cloned().unwrap_or_default();
        for r in &rivals {
            for &i in by_node.get(r).into_iter().flatten() {
                m.causes.push(Cause {
                    change: i,
                    link: CauseLink::Rival {
                        applicant: r.clone(),
                    },
                });
            }
        }
        if !m.causes.is_empty() {
            continue;
        }
        let mut seen: BTreeSet<&ExternalId> = BTreeSet::from([&m.applicant]);
        let mut queue: VecDeque<(&ExternalId, Vec<ExternalId>)> = VecDeque::new();
        for r in rivals_of.get(&m.applicant).into_iter().flatten() {
            queue.push_back((r, vec![r.clone()]));
        }
        while let Some((r, via)) = queue.pop_front() {
            if !seen.insert(r) {
                continue;
            }
            // The rival's own traits, or (if it moved) its vacancies' and schools'.
            let found: BTreeSet<usize> = direct
                .get(r)
                .into_iter()
                .flatten()
                .map(|c| c.change)
                .chain(by_node.get(r).into_iter().flatten().copied())
                .collect();
            if !found.is_empty() {
                m.causes.extend(found.into_iter().map(|change| Cause {
                    change,
                    link: CauseLink::Chain { via: via.clone() },
                }));
                break;
            }
            for next in rivals_of.get(r).into_iter().flatten() {
                let mut path = via.clone();
                path.push(next.clone());
                queue.push_back((next, path));
            }
        }
    }
}

#[cfg(test)]
mod tests;
