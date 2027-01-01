//! Storing runs on the Brooklyn fixture (see `crate::fixtures`).

use gale_engine::Proposer;
use gale_semantic::HashEmbedder;

use super::*;
use crate::fixtures;

fn request(proposer: Proposer) -> MatchRequest {
    MatchRequest {
        as_of: AsOf::Latest,
        proposer,
        policy: MatchPolicy::doe_default(),
        options: BuildOptions::default(),
    }
}

fn outcome(run: RunId, store: &SemanticStore) -> Vec<(String, Option<String>)> {
    RunApplicant::for_run(run, store.db())
        .unwrap()
        .into_iter()
        .map(|a| {
            (
                a.applicant.as_str().to_string(),
                a.vacancy.map(|v| v.as_str().to_string()),
            )
        })
        .collect()
}

fn pair(a: &str, v: Option<&str>) -> (String, Option<String>) {
    (a.to_string(), v.map(str::to_string))
}

#[test]
fn alice_gets_ps_11_bob_ps_42_dan_esol_and_carol_nothing() {
    let mut store = fixtures::store();
    let run = run_match(
        &mut store,
        &HashEmbedder::default(),
        &request(Proposer::Applicants),
        fixtures::june(2),
    )
    .unwrap()
    .run;

    // Pinned to revision 1, read on June 1, under the DOE default.
    assert_eq!(run.pin.revision.as_i64(), 1);
    assert_eq!(run.pin.valid_ts, fixtures::june(1));
    assert_eq!(run.created_at, fixtures::june(2));
    assert_eq!(run.policy_hash, MatchPolicy::doe_default().hash());
    assert!(run.stability.stable);

    assert_eq!(
        outcome(run.id, &store),
        [
            pair("app:alice", Some("vac:15K011:001")),
            pair("app:bob", Some("vac:24Q042:001")),
            pair("app:carol", None),
            pair("app:dan", Some("vac:15K011:002")),
        ]
    );

    let s = &run.summary;
    assert_eq!(
        (s.applicants, s.vacancies, s.seats, s.matched),
        (4, 3, 4, 3)
    );
    assert_eq!(s.eligible_for_nothing[0].as_str(), "app:carol");
    assert!(s.lost_out.is_empty());
    assert_eq!(s.unfilled_seats, 1);
    assert_eq!(s.unfilled[0].license_area.as_str(), "esol");
    assert_eq!(s.unfilled[0].borough.name(), "Brooklyn");
    assert_eq!(s.mean_applicant_rank, Some(1.0));
    // P.S. 11 ranks excessed Bob first, so Alice is its second choice.
    assert!((s.mean_vacancy_rank.unwrap() - 4.0 / 3.0).abs() < 1e-9);

    // The vacancy side is stored too.
    let esol = RunVacancy::get(run.id, "vac:15K011:002", store.db())
        .unwrap()
        .unwrap();
    assert_eq!((esol.seats, esol.filled, esol.eligible), (2, 1, 1));
    assert_eq!(esol.borough, "K");
}

#[test]
fn both_proposers_find_the_same_matching_here_and_runs_are_listed_in_order() {
    let mut store = fixtures::store();
    let embedder = HashEmbedder::default();
    let a = run_match(
        &mut store,
        &embedder,
        &request(Proposer::Applicants),
        fixtures::june(2),
    )
    .unwrap()
    .run;
    let b = run_match(
        &mut store,
        &embedder,
        &request(Proposer::Employers),
        fixtures::june(2),
    )
    .unwrap()
    .run;

    assert_eq!(outcome(a.id, &store), outcome(b.id, &store));
    assert_eq!(b.proposer, Proposer::Employers);
    let ids: Vec<RunId> = RunRecord::list(store.db())
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, [a.id, b.id]);
    assert!(matches!(
        RunRecord::get(RunId::new(99), store.db()),
        Err(MatchError::RunNotFound(_))
    ));
    assert_eq!(a.policy(store.db()).unwrap(), MatchPolicy::doe_default());
}

#[test]
fn lists_and_the_trace_are_stored_with_scores() {
    let mut store = fixtures::store();
    let run = run_match(
        &mut store,
        &HashEmbedder::default(),
        &request(Proposer::Applicants),
        fixtures::june(2),
    )
    .unwrap()
    .run;

    let ps_11 = ListEntry::for_owner(run.id, Side::Vacancy, "vac:15K011:001", store.db()).unwrap();
    let names: Vec<&str> = ps_11.iter().map(|e| e.candidate.as_str()).collect();
    assert_eq!(names, ["app:bob", "app:alice"]);
    assert!(ps_11[0].priority);
    assert_eq!(ps_11[0].parts["excessed"], 1.0);

    let events = RunEvent::for_run(run.id, store.db()).unwrap();
    assert!(events
        .iter()
        .any(|e| e.kind == EventKind::Proposed && e.applicant.as_str() == "app:dan"));
}
