//! Explaining runs on the Brooklyn fixture: on June 2, excessed Bob moves to
//! Brooklyn, next door to P.S. 11, and bumps Alice to P.S. 42.

use gale_engine::{Proposer, RejectionReason};
use gale_semantic::{HashEmbedder, SemanticStore};

use super::*;
use crate::fixtures;
use crate::{run_match, AsOf, BuildOptions, MatchPolicy, MatchRequest};

const BOB_MOVES: &str = r#"
{"type":"attr","node":"app:bob","key":"home_borough","value":"K"}
{"type":"attr","node":"app:bob","key":"lat","value":40.67}
{"type":"attr","node":"app:bob","key":"lon","value":-73.98}
"#;

fn run(store: &mut SemanticStore, proposer: Proposer) -> RunId {
    let request = MatchRequest {
        as_of: AsOf::Latest,
        proposer,
        policy: MatchPolicy::doe_default(),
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
fn alice_was_displaced_from_ps_11_by_bob_and_fell_through_to_ps_42() {
    let mut store = fixtures::store();
    fixtures::ingest(&mut store, fixtures::june(2), BOB_MOVES);
    let run = run(&mut store, Proposer::Applicants);

    let why = explain(store.db(), run, "app:alice").unwrap();
    assert_eq!(why.side, Side::Applicant);
    assert_eq!(why.label, "Alice");
    assert_eq!(why.matched, [id("vac:24Q042:001")]);
    assert_eq!(why.eligible, 2);

    // Her list: P.S. 11 first, with its score broken down.
    assert_eq!(why.list[0].candidate, id("vac:15K011:001"));
    assert!(why.list[0].parts.contains_key("distance_km"));

    // Round 1 she held P.S. 11 until Bob displaced her; round 2 P.S. 42 held her.
    assert_eq!(
        why.proposals,
        [
            Proposal {
                round: 1,
                from: id("app:alice"),
                to: id("vac:15K011:001"),
                outcome: ProposalOutcome::Displaced {
                    round: 1,
                    by: id("app:bob")
                },
            },
            Proposal {
                round: 2,
                from: id("app:alice"),
                to: id("vac:24Q042:001"),
                outcome: ProposalOutcome::Held,
            },
        ]
    );

    // She holds no ESOL certificate.
    assert_eq!(why.ineligible.len(), 1);
    assert_eq!(why.ineligible[0].counterpart, id("vac:15K011:002"));
    assert!(matches!(
        why.ineligible[0].reasons[0],
        Reason::MissingMatchingCertificate { .. }
    ));
    assert_eq!(why.labels[&id("app:bob")], "Bob");
}

#[test]
fn when_schools_propose_ps_11_is_turned_down_by_bob_for_ps_42_then_hires_alice() {
    let mut store = fixtures::store();
    let run = run(&mut store, Proposer::Employers);

    let why = explain(store.db(), run, "vac:15K011:001").unwrap();
    assert_eq!(why.side, Side::Vacancy);
    assert_eq!(why.seats, Some(1));
    assert_eq!(why.matched, [id("app:alice")]);
    assert_eq!(why.proposals.len(), 2);
    assert_eq!(why.proposals[0].to, id("app:bob"));
    assert_eq!(
        why.proposals[0].outcome,
        ProposalOutcome::Displaced {
            round: 1,
            by: id("vac:24Q042:001")
        }
    );
    assert_eq!(why.proposals[1].to, id("app:alice"));
    assert_eq!(why.proposals[1].outcome, ProposalOutcome::Held);

    // Carol (no clearance) and Dan (ESOL) cannot take the math seat.
    let out: Vec<&str> = why
        .ineligible
        .iter()
        .map(|i| i.counterpart.as_str())
        .collect();
    assert_eq!(out, ["app:carol", "app:dan"]);
}

#[test]
fn a_rejection_names_whom_the_vacancy_held_instead() {
    // Round 1: Bob proposes to P.S. 42 and is held. Round 2: Alice proposes
    // and is turned down, P.S. 42 being full with Bob.
    let event = |seq, round, kind, applicant: &str, reason| RunEvent {
        seq,
        round,
        kind,
        applicant: id(applicant),
        vacancy: id("vac:24Q042:001"),
        reason,
    };
    let events = [
        event(0, 1, EventKind::Proposed, "app:bob", None),
        event(1, 1, EventKind::Accepted, "app:bob", None),
        event(2, 2, EventKind::Proposed, "app:alice", None),
        event(
            3,
            2,
            EventKind::Rejected,
            "app:alice",
            Some(RejectionReason::Outranked),
        ),
    ];

    let alice = replay(
        &events,
        Proposer::Applicants,
        Side::Applicant,
        &id("app:alice"),
    );
    assert_eq!(
        alice,
        [Proposal {
            round: 2,
            from: id("app:alice"),
            to: id("vac:24Q042:001"),
            outcome: ProposalOutcome::Rejected {
                reason: RejectionReason::Outranked,
                in_favor_of: vec![id("app:bob")],
            },
        }]
    );
    // From P.S. 42's side: Bob held, Alice rejected.
    let ps_42 = replay(
        &events,
        Proposer::Applicants,
        Side::Vacancy,
        &id("vac:24Q042:001"),
    );
    assert_eq!(ps_42.len(), 2);
    assert_eq!(ps_42[0].outcome, ProposalOutcome::Held);
}

#[test]
fn someone_not_in_the_run_cannot_be_explained() {
    let mut store = fixtures::store();
    let run = run(&mut store, Proposer::Applicants);
    assert!(matches!(
        explain(store.db(), run, "app:zed"),
        Err(MatchError::NotInRun { .. })
    ));
}
