//! Diffing runs on the Brooklyn fixture: between run 1 and run 2, excessed
//! Bob moves to Brooklyn, takes P.S. 11's math seat, and Alice moves to P.S. 42.

use std::collections::{BTreeSet, HashMap};

use gale_engine::Proposer;
use gale_semantic::{HashEmbedder, SemanticStore};

use super::*;
use crate::fixtures;
use crate::{run_match, AsOf, BuildOptions, ExcessedPriority, MatchPolicy, MatchRequest};

const BOB_MOVES: &str = r#"
{"type":"attr","node":"app:bob","key":"home_borough","value":"K"}
{"type":"attr","node":"app:bob","key":"lat","value":40.67}
{"type":"attr","node":"app:bob","key":"lon","value":-73.98}
"#;

fn run(store: &mut SemanticStore, policy: MatchPolicy) -> RunId {
    let request = MatchRequest {
        as_of: AsOf::Latest,
        proposer: Proposer::Applicants,
        policy,
        options: BuildOptions::default(),
    };
    run_match(store, &HashEmbedder::default(), &request, fixtures::june(3))
        .unwrap()
        .run
        .id
}

fn id(s: &str) -> ExternalId {
    ExternalId::new(s).unwrap()
}

#[test]
fn bob_moves_next_to_ps_11_and_alice_is_bumped_to_ps_42() {
    let mut store = fixtures::store();
    let before = run(&mut store, MatchPolicy::doe_default());
    fixtures::ingest(&mut store, fixtures::june(2), BOB_MOVES);
    let after = run(&mut store, MatchPolicy::doe_default());

    let d = diff_runs(store.db(), before, after).unwrap();
    assert!(!d.policy_changed && !d.proposer_changed);
    assert_eq!(d.unchanged, 2); // Carol (nothing) and Dan (ESOL)

    // Three of Bob's traits changed.
    let changed: Vec<(&str, &str)> = d
        .changes
        .iter()
        .map(|c| (c.node.as_str(), c.trait_name.as_str()))
        .collect();
    assert_eq!(
        changed,
        [
            ("app:bob", "home_borough"),
            ("app:bob", "lat"),
            ("app:bob", "lon")
        ]
    );
    assert_eq!(d.changes[0].before, Some(serde_json::json!("Q")));
    assert_eq!(d.changes[0].after, Some(serde_json::json!("K")));

    // Alice moved because a rival, Bob, changed; Bob moved because he did.
    let alice = &d.moves[0];
    assert_eq!(alice.applicant, id("app:alice"));
    assert_eq!(alice.kind, MoveKind::Moved);
    assert_eq!(alice.from, Some(id("vac:15K011:001")));
    assert_eq!(alice.to, Some(id("vac:24Q042:001")));
    assert_eq!(alice.causes.len(), 3);
    assert!(alice.causes.iter().all(|c| c.link
        == CauseLink::Rival {
            applicant: id("app:bob")
        }));

    let bob = &d.moves[1];
    assert_eq!(bob.to, Some(id("vac:15K011:001")));
    assert!(bob.causes.iter().all(|c| c.link == CauseLink::Own));
    assert_eq!(d.labels[&id("vac:24Q042:001")], "math at P.S. 42");
}

#[test]
fn same_revision_under_another_policy_reports_the_policy_change_and_no_trait_changes() {
    let mut store = fixtures::store();
    let first = run(&mut store, MatchPolicy::doe_default());
    let mut no_priority = MatchPolicy::doe_default();
    no_priority.school.excessed_priority = ExcessedPriority::None;
    let second = run(&mut store, no_priority);

    let d = diff_runs(store.db(), first, second).unwrap();
    assert!(d.policy_changed);
    assert!(d.changes.is_empty());
    for m in &d.moves {
        assert!(m.causes.is_empty());
    }
}

#[test]
fn a_vacancy_closing_is_a_cause_for_whoever_held_it() {
    let mut store = fixtures::store();
    let before = run(&mut store, MatchPolicy::doe_default());
    fixtures::ingest(
        &mut store,
        fixtures::june(2),
        r#"{"type":"attr","node":"vac:15K011:002","key":"seats","value":0}"#,
    );
    let after = run(&mut store, MatchPolicy::doe_default());

    let d = diff_runs(store.db(), before, after).unwrap();
    let dan = d
        .moves
        .iter()
        .find(|m| m.applicant == id("app:dan"))
        .unwrap();
    assert_eq!(dan.kind, MoveKind::Lost);
    assert_eq!(dan.causes.len(), 1);
    assert_eq!(dan.causes[0].link, CauseLink::OldVacancy);
    assert_eq!(d.changes[dan.causes[0].change].trait_name, "seats");
}

#[test]
fn a_move_two_displacements_away_is_traced_along_the_chain() {
    // Dan changed (change 0) and took Bob's seat; Bob took Alice's. Alice's
    // only rival is Bob, who changed nothing himself.
    let mv = |a: &str, causes: Vec<Cause>| Move {
        applicant: id(a),
        kind: MoveKind::Moved,
        from: None,
        to: None,
        causes,
    };
    let own = Cause {
        change: 0,
        link: CauseLink::Own,
    };
    let mut moves = vec![
        mv("app:alice", vec![]),
        mv("app:bob", vec![]),
        mv("app:dan", vec![own]),
    ];
    let rivals_of = HashMap::from([
        (id("app:alice"), BTreeSet::from([id("app:bob")])),
        (id("app:bob"), BTreeSet::from([id("app:dan")])),
        (id("app:dan"), BTreeSet::new()),
    ]);
    let dan = id("app:dan");
    let by_node = HashMap::from([(&dan, vec![0])]);

    add_rival_causes(&mut moves, &rivals_of, &by_node);

    // Bob: Dan is his direct rival. Alice: through Bob to Dan.
    assert_eq!(
        moves[1].causes[0].link,
        CauseLink::Rival {
            applicant: id("app:dan")
        }
    );
    assert_eq!(
        moves[0].causes,
        [Cause {
            change: 0,
            link: CauseLink::Chain {
                via: vec![id("app:bob"), id("app:dan")]
            }
        }]
    );
}
