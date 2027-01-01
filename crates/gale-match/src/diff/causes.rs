//! Rival and chain causes: changes that reached a move through the
//! applicants competing for the same seats.

use std::collections::{BTreeSet, HashMap, VecDeque};

use gale_store::ExternalId;

use super::{Cause, CauseLink, Move};

/// Add each move's rival causes: changes to a rival's own traits; and for a
/// move still without a cause, the direct causes of the nearest mover along
/// the chain of rivals (breadth first), as [`CauseLink::Chain`].
pub(super) fn add_rival_causes(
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
