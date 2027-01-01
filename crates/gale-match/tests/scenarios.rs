//! Golden tests: every planted scenario (`gale seed scenario`) is loaded into
//! a fresh store and matched from either side under the DOE default policy,
//! and the run must give the scenario's known right answer (`expect.json`),
//! rank exactly as it was planted (`truth.json`), and pass the engine's own
//! stability check on a matching recomputed from the same preferences.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use chrono::{DateTime, Duration, Utc};
use gale_doe::{DoeSchema, Market};
use gale_engine::{deferred_acceptance, is_stable, ApplicantId, Proposer};
use gale_match::{
    explain, run_match, AsOf, BuildOptions, MatchPolicy, MatchRequest, MatchRun, Pin, Preferences,
    RunApplicant, Signals,
};
use gale_seed::scenarios::{Expect, Scenario, ScenarioTruth, SCENARIOS};
use gale_semantic::{HashEmbedder, SemanticStore};
use gale_store::{ingest_reader_with_validator, IngestOptions};

/// A fresh store holding `scenario`'s rows, ingested at its `as_of`.
fn store_with(scenario: &Scenario, as_of: DateTime<Utc>) -> SemanticStore {
    let mut store = SemanticStore::open_in_memory().unwrap();
    ingest_reader_with_validator(
        store.db_mut(),
        Cursor::new(scenario.rows()),
        &IngestOptions::new("scenario", as_of),
        &DoeSchema,
    )
    .unwrap();
    store
}

fn request(as_of: DateTime<Utc>, proposer: Proposer) -> MatchRequest {
    MatchRequest {
        as_of: AsOf::Timestamp(as_of),
        proposer,
        policy: MatchPolicy::doe_default(),
        options: BuildOptions::default(),
    }
}

/// Run `gale match` on `scenario` and check every line of its `expect.json`.
fn check_scenario(scenario: &Scenario, proposer: Proposer) {
    let name = format!("{} ({proposer:?} propose)", scenario.name);
    let expect = scenario.expect().unwrap();
    let truth = scenario.truth().unwrap();
    let mut store = store_with(scenario, expect.as_of);
    let now = expect.as_of + Duration::hours(1);
    let run = run_match(
        &mut store,
        &HashEmbedder::default(),
        &request(expect.as_of, proposer),
        now,
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(run.issues.is_empty(), "{name}: {:?}", run.issues);

    check_assignments(&name, &store, &run, &expect);
    check_ineligible(&name, &store, &run, &expect);
    check_open(&name, &run, &expect);
    assert_eq!(run.run.stability.stable, expect.stable, "{name}");
    check_engine(&name, &store, &run, &expect, &truth, proposer);
}

/// Who is matched where, and who is not.
fn check_assignments(name: &str, store: &SemanticStore, run: &MatchRun, expect: &Expect) {
    let applicants = RunApplicant::for_run(run.run.id, store.db()).unwrap();
    let matched: BTreeMap<String, String> = applicants
        .iter()
        .filter_map(|a| Some((a.applicant.to_string(), a.vacancy.as_ref()?.to_string())))
        .collect();
    let unmatched: BTreeSet<String> = applicants
        .iter()
        .filter(|a| a.vacancy.is_none())
        .map(|a| a.applicant.to_string())
        .collect();
    assert_eq!(matched, expect.matched, "{name}: matched");
    assert_eq!(
        unmatched,
        expect.unmatched.iter().cloned().collect(),
        "{name}: unmatched"
    );
}

/// Each expected ineligible pair fails the hard rules, for the expected reason.
fn check_ineligible(name: &str, store: &SemanticStore, run: &MatchRun, expect: &Expect) {
    for want in &expect.ineligible {
        let why = explain(store.db(), run.run.id, &want.applicant).unwrap();
        let pair = why
            .ineligible
            .iter()
            .find(|i| i.counterpart.as_str() == want.vacancy)
            .unwrap_or_else(|| {
                panic!(
                    "{name}: {} is eligible for {}",
                    want.applicant, want.vacancy
                )
            });
        let kinds: Vec<String> = pair
            .reasons
            .iter()
            .map(|r| {
                serde_json::to_value(r).unwrap()["kind"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert!(
            kinds.contains(&want.reason),
            "{name}: {} for {}: {kinds:?}, expected {}",
            want.applicant,
            want.vacancy,
            want.reason
        );
    }
}

/// Exactly the expected vacancies keep open seats, for the expected reasons.
fn check_open(name: &str, run: &MatchRun, expect: &Expect) {
    let open: BTreeSet<(String, u32, String)> = run
        .run
        .summary
        .open_vacancies
        .iter()
        .map(|o| {
            (
                o.vacancy.to_string(),
                o.open_seats,
                o.reason.as_str().to_string(),
            )
        })
        .collect();
    let want: BTreeSet<(String, u32, String)> = expect
        .open
        .iter()
        .map(|o| (o.vacancy.clone(), o.open_seats, o.reason.clone()))
        .collect();
    assert_eq!(open, want, "{name}: open vacancies");
}

/// Rebuild the preferences at the run's pin: they are the planted lists, and
/// deferred acceptance on them gives the stored matching, which the engine's
/// stability check accepts.
fn check_engine(
    name: &str,
    store: &SemanticStore,
    run: &MatchRun,
    expect: &Expect,
    truth: &ScenarioTruth,
    proposer: Proposer,
) {
    let pin = Pin::resolve(AsOf::Timestamp(expect.as_of), store.db()).unwrap();
    assert_eq!(pin, run.run.pin, "{name}");
    let snapshot = pin.snapshot(store.db()).unwrap();
    let market = Market::from_snapshot(&snapshot);
    let signals = Signals::load(
        &market,
        &snapshot.index(),
        store,
        &HashEmbedder::default(),
        pin.valid_ts,
    )
    .unwrap();
    let policy = MatchPolicy::doe_default();
    let prefs = Preferences::build(
        &market,
        &signals,
        &policy,
        BuildOptions::default(),
        pin.hiring_date(),
    );

    // The lists are the ones `truth.json` plants.
    let app_id = |i: usize| market.applicants[i].node.external_id.to_string();
    let vac_id = |j: usize| market.vacancies[j].node.external_id.to_string();
    let teacher_prefs: BTreeMap<String, Vec<String>> = prefs
        .applicants
        .iter()
        .enumerate()
        .map(|(i, l)| (app_id(i), l.iter().map(|r| vac_id(r.candidate)).collect()))
        .collect();
    let school_prefs: BTreeMap<String, Vec<String>> = prefs
        .vacancies
        .iter()
        .enumerate()
        .map(|(j, l)| (vac_id(j), l.iter().map(|r| app_id(r.candidate)).collect()))
        .collect();
    assert_eq!(teacher_prefs, truth.teacher_prefs, "{name}: teacher lists");
    assert_eq!(school_prefs, truth.school_prefs, "{name}: school lists");

    // The engine, run directly, agrees with the stored run and finds it stable.
    let instance = prefs.instance(&market);
    let matching = deferred_acceptance(&instance, proposer).unwrap();
    assert_eq!(
        is_stable(&instance, &matching).is_ok(),
        expect.stable,
        "{name}: engine stability check"
    );
    let direct: BTreeMap<String, String> = (0..market.applicants.len())
        .filter_map(|i| {
            let j = matching.employer_of(ApplicantId::new(i as u32))?;
            Some((app_id(i), vac_id(j.index())))
        })
        .collect();
    assert_eq!(direct, expect.matched, "{name}: direct engine run");
}

#[test]
fn every_planted_scenario_gets_its_known_right_answer_from_either_side() {
    for scenario in SCENARIOS {
        for proposer in [Proposer::Applicants, Proposer::Employers] {
            check_scenario(scenario, proposer);
        }
    }
}

#[test]
fn without_excessed_priority_the_new_hire_outscores_the_excessed_teacher() {
    // The control for `excessed-priority`: the right answer is the policy's,
    // not the scores'.
    let scenario = gale_seed::scenarios::scenario("excessed-priority").unwrap();
    let expect = scenario.expect().unwrap();
    let mut store = store_with(scenario, expect.as_of);
    let mut req = request(expect.as_of, Proposer::Applicants);
    req.policy = MatchPolicy::from_toml("[school]\nexcessed_priority = \"none\"\n").unwrap();
    let run = run_match(&mut store, &HashEmbedder::default(), &req, expect.as_of).unwrap();
    let bob = RunApplicant::get(run.run.id, "app:bob", store.db())
        .unwrap()
        .unwrap();
    assert_eq!(bob.vacancy.unwrap().as_str(), "vac:15K011:001");
}

#[test]
fn by_lottery_alone_the_junior_teacher_would_win_the_seniority_tie() {
    // The control for `seniority-tiebreak`: at seed 0 the lottery favours
    // Alice, so Bob's seat is seniority's doing.
    let scenario = gale_seed::scenarios::scenario("seniority-tiebreak").unwrap();
    let expect = scenario.expect().unwrap();
    let mut store = store_with(scenario, expect.as_of);
    let mut req = request(expect.as_of, Proposer::Applicants);
    req.policy = MatchPolicy::from_toml("[school]\ntiebreak = \"lottery\"\n").unwrap();
    let run = run_match(&mut store, &HashEmbedder::default(), &req, expect.as_of).unwrap();
    let alice = RunApplicant::get(run.run.id, "app:alice", store.db())
        .unwrap()
        .unwrap();
    assert_eq!(alice.vacancy.unwrap().as_str(), "vac:15K011:001");
}

#[test]
fn were_bob_licensed_the_school_would_rank_alice_last() {
    // The control for `sole-eligible-ranks-last`: give Bob the certificate
    // and P.S. 11 takes him, 20 years against none, over Alice.
    let scenario = gale_seed::scenarios::scenario("sole-eligible-ranks-last").unwrap();
    let expect = scenario.expect().unwrap();
    let mut store = store_with(scenario, expect.as_of);
    let licensed = r#"{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2006-09-01"}}"#;
    let later = expect.as_of + Duration::minutes(1);
    ingest_reader_with_validator(
        store.db_mut(),
        Cursor::new(licensed),
        &IngestOptions::new("scenario", later),
        &DoeSchema,
    )
    .unwrap();
    let mut req = request(later, Proposer::Applicants);
    req.as_of = AsOf::Latest;
    let run = run_match(&mut store, &HashEmbedder::default(), &req, later).unwrap();
    let bob = RunApplicant::get(run.run.id, "app:bob", store.db())
        .unwrap()
        .unwrap();
    assert_eq!(bob.vacancy.unwrap().as_str(), "vac:15K011:001");
    assert_eq!(bob.vacancy_rank, Some(1));
}
