//! A seeded 50-applicant NYC world, ingested, embedded and matched by both
//! proposers: every stored matching is stable and the seed reads cleanly.

use std::io::Cursor;

use chrono::{NaiveDate, TimeZone, Utc};
use gale_engine::Proposer;
use gale_match::{
    dry_run, explain, run_match, AsOf, BuildOptions, MatchPolicy, MatchRequest, RunApplicant,
};
use gale_seed::{Dist, Rendered, SeedConfig, APPLICANTS_FILE, SCHOOLS_FILE, VACANCIES_FILE};
use gale_semantic::{EmbedScope, HashEmbedder, SemanticStore};
use gale_store::{ingest_reader, IngestOptions};

fn seeded_store(seed: u64) -> SemanticStore {
    let asof = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
    let config = SeedConfig {
        seed,
        applicants: 50,
        schools: None,
        asof,
    };
    let world = gale_seed::generate(&config).unwrap();
    let rendered = Rendered::new(&world, Dist::vendored()).unwrap();

    let mut store = SemanticStore::open_in_memory().unwrap();
    let at = Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap();
    for file in [SCHOOLS_FILE, VACANCIES_FILE, APPLICANTS_FILE] {
        let opts = IngestOptions::new("gale-seed", at);
        ingest_reader(store.db_mut(), Cursor::new(&rendered.files[file]), &opts).unwrap();
    }
    store
        .embed(&HashEmbedder::default(), EmbedScope::Current)
        .unwrap();
    store
}

#[test]
fn a_seeded_world_matches_stably_from_either_side() {
    let mut store = seeded_store(7);
    let embedder = HashEmbedder::default();
    let now = Utc.with_ymd_and_hms(2026, 6, 2, 9, 0, 0).unwrap();

    for proposer in [Proposer::Applicants, Proposer::Employers] {
        let request = MatchRequest {
            as_of: AsOf::Latest,
            proposer,
            policy: MatchPolicy::doe_default(),
            options: BuildOptions::default(),
        };
        let out = run_match(&mut store, &embedder, &request, now).unwrap();
        let s = &out.run.summary;

        assert!(out.run.stability.stable, "{:?}", out.run.stability);
        assert!(
            out.issues.is_empty(),
            "the seed reads cleanly: {:?}",
            out.issues
        );
        assert_eq!(s.applicants, 50);
        assert!(s.matched > 0);
        assert_eq!(
            s.matched + s.eligible_for_nothing.len() + s.lost_out.len(),
            s.applicants
        );
        assert_eq!(s.matched as u64 + s.unfilled_seats, s.seats);

        // Every matched applicant's vacancy is on its list, and it on the vacancy's.
        let applicants = RunApplicant::for_run(out.run.id, store.db()).unwrap();
        for a in applicants.iter().filter(|a| a.vacancy.is_some()) {
            assert!(a.applicant_rank.is_some() && a.vacancy_rank.is_some());
            assert!(a.applicant_rank.unwrap() as usize <= request.options.list_len);
        }

        // Anyone can be explained, and a matched applicant's last proposal is held.
        let matched = applicants.iter().find(|a| a.vacancy.is_some()).unwrap();
        let why = explain(store.db(), out.run.id, matched.applicant.as_str()).unwrap();
        assert_eq!(why.matched.len(), 1);
        assert!(!why.list.is_empty());
    }
}

#[test]
fn semantic_similarity_reaches_the_scores_once_embedded() {
    let mut store = seeded_store(11);
    let request = MatchRequest {
        as_of: AsOf::Latest,
        proposer: Proposer::Applicants,
        policy: MatchPolicy::doe_default(),
        options: BuildOptions::default(),
    };
    let now = Utc.with_ymd_and_hms(2026, 6, 2, 9, 0, 0).unwrap();
    let out = run_match(&mut store, &HashEmbedder::default(), &request, now).unwrap();
    let matched = RunApplicant::for_run(out.run.id, store.db())
        .unwrap()
        .into_iter()
        .find(|a| a.vacancy.is_some())
        .unwrap();
    let why = explain(store.db(), out.run.id, matched.applicant.as_str()).unwrap();
    assert!(why.list.iter().all(|e| e.parts.contains_key("semantic")));
}

#[test]
fn a_dry_run_pairs_exactly_as_the_stored_run_and_stores_nothing() {
    let mut store = seeded_store(7);
    let embedder = HashEmbedder::default();
    let request = MatchRequest {
        as_of: AsOf::Latest,
        proposer: Proposer::Applicants,
        policy: MatchPolicy::doe_default(),
        options: BuildOptions::default(),
    };

    // The dry run leaves no run behind.
    let dry = dry_run(&store, &embedder, &request).unwrap();
    assert!(!dry.pairs.is_empty());
    assert_eq!(dry.lists.len(), 50);

    // The stored run, made next, assigns the same pairs.
    let now = Utc.with_ymd_and_hms(2026, 6, 2, 9, 0, 0).unwrap();
    let out = run_match(&mut store, &embedder, &request, now).unwrap();
    assert_eq!(out.run.id.to_string(), "1");
    let stored: Vec<(String, String)> = RunApplicant::for_run(out.run.id, store.db())
        .unwrap()
        .into_iter()
        .filter_map(|a| Some((a.applicant.to_string(), a.vacancy?.to_string())))
        .collect();
    let dry: Vec<(String, String)> = dry
        .pairs
        .iter()
        .map(|(a, v)| (a.to_string(), v.to_string()))
        .collect();
    assert_eq!(dry, stored);

    // Every paired vacancy is on its applicant's list.
    let lists = dry_run(&store, &embedder, &request).unwrap().lists;
    for (a, v) in &dry {
        let (_, list) = lists.iter().find(|(id, _)| id.as_str() == a).unwrap();
        assert!(list.iter().any(|x| x.as_str() == v));
    }
}
