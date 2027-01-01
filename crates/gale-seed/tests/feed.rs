//! Stories for `gale seed feed`: a 60-applicant world replayed through June,
//! hiring through the real matcher on a scratch graph.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use chrono::{DateTime, NaiveDate, Utc};
use gale_match::{BuildOptions, MatchPolicy, Scratch, ScratchError};
use gale_seed::{
    feed, generate, graph_file, history_file, Calendar, Dist, FeedConfig, Matched, Matcher,
    Rendered, RenderedFeed, SeedConfig, Truth,
};
use gale_store::{HistKind, HistoryRecord};

/// The scratch matcher, remembering every pair it made.
struct Recording {
    scratch: Scratch,
    pairs: BTreeSet<(String, String)>,
    runs: Vec<DateTime<Utc>>,
}

impl Matcher for Recording {
    type Error = ScratchError;

    fn ingest(&mut self, at: DateTime<Utc>, jsonl: &str) -> Result<(), ScratchError> {
        self.scratch.ingest(at, jsonl)
    }

    fn run(&mut self, at: DateTime<Utc>) -> Result<Matched, ScratchError> {
        let run = self.scratch.run(at)?;
        self.runs.push(at);
        let pairs: Vec<(String, String)> = run
            .pairs
            .iter()
            .map(|(a, v)| (a.to_string(), v.to_string()))
            .collect();
        self.pairs.extend(pairs.iter().cloned());
        Ok(Matched {
            pairs,
            lists: run
                .lists
                .iter()
                .map(|(a, l)| (a.to_string(), l.iter().map(ToString::to_string).collect()))
                .collect(),
        })
    }
}

fn day(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

/// Seed-3 world of 60 applicants, fed from May 25 to June 30 with seed 5.
fn june_feed() -> (RenderedFeed, Recording) {
    let world = generate(&SeedConfig {
        seed: 3,
        applicants: 60,
        schools: None,
        asof: day(6, 1),
    })
    .unwrap();
    let truth = Truth::from_dist(Dist::vendored(), 3);
    let config = FeedConfig {
        seed: 5,
        from: day(5, 25),
        to: day(6, 30),
        source: "mock:gale-seed@test".to_string(),
    };
    let mut matcher = Recording {
        scratch: Scratch::new(MatchPolicy::doe_default(), BuildOptions::default()).unwrap(),
        pairs: BTreeSet::new(),
        runs: Vec::new(),
    };
    let rendered = feed(&world, &truth, Calendar::vendored(), &config, &mut matcher).unwrap();
    (rendered, matcher)
}

/// The June feed, the pairs the engine made, and when the matcher ran.
type June = (RenderedFeed, BTreeSet<(String, String)>, Vec<DateTime<Utc>>);

/// The June feed, made once for every test that reads it.
fn june() -> &'static June {
    static JUNE: OnceLock<June> = OnceLock::new();
    JUNE.get_or_init(|| {
        let (rendered, m) = june_feed();
        (rendered, m.pairs, m.runs)
    })
}

fn events(rendered: &RenderedFeed) -> Vec<HistoryRecord> {
    rendered
        .files
        .iter()
        .filter(|(name, _)| name.ends_with(".history.jsonl"))
        .flat_map(|(_, body)| body.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn the_same_world_seed_and_dates_give_the_same_bytes() {
    let (again, _) = june_feed();
    let (first, _, _) = june();
    assert_eq!(first.files, again.files);
    assert_eq!(first.manifest, again.manifest);
}

#[test]
fn every_day_gets_an_ingest_file_and_a_history_file() {
    let (rendered, _, _) = june();
    let m = &rendered.manifest;
    assert_eq!(m.days, 37);
    assert_eq!(rendered.files.len(), 2 * 37);
    let mut d = day(5, 25);
    while d <= day(6, 30) {
        assert!(rendered.files.contains_key(&graph_file(d)), "{d}");
        assert!(rendered.files.contains_key(&history_file(d)), "{d}");
        d = d.succ_opt().unwrap();
    }
    // The first day holds the world; the world's applicants are all there.
    let first = &rendered.files[&graph_file(day(5, 25))];
    assert!(first.contains(r#""external_id":"app:00060""#));
    let non_empty = rendered
        .files
        .iter()
        .filter(|(n, b)| n.ends_with(".history.jsonl") && !b.is_empty())
        .count();
    assert_eq!(m.history_days, non_empty);
}

#[test]
fn the_matcher_runs_on_the_previous_days_graph_on_hiring_days_only() {
    let (rendered, _, runs) = june();
    // June 16 (Tue) is the first hiring day: the matcher reads June 15.
    assert_eq!(runs[0], gale_seed::stamp(day(6, 15)));
    assert_eq!(runs.len(), rendered.manifest.hiring_days);
    let hiring: Vec<NaiveDate> = runs
        .iter()
        .map(|r| r.date_naive().succ_opt().unwrap())
        .collect();
    assert!(hiring
        .iter()
        .all(|d| Calendar::vendored().is_hiring_day(*d)));
}

#[test]
fn every_offer_is_a_pair_the_engine_made_and_every_hire_an_accepted_offer() {
    let (rendered, pairs, _) = june();
    let events = events(rendered);
    let key = |e: &HistoryRecord| {
        (
            e.teacher.clone().unwrap(),
            e.school.clone().unwrap(),
            e.vacancy.clone().unwrap(),
        )
    };

    let mut offered = BTreeSet::new();
    let mut accepted = BTreeSet::new();
    let mut responses: BTreeMap<String, usize> = BTreeMap::new();
    let mut hires = 0;
    for e in &events {
        match e.kind {
            HistKind::Offer => {
                let (t, _, v) = key(e);
                assert!(
                    pairs.contains(&(t, v)),
                    "offer {} is no engine pair",
                    e.external_id
                );
                offered.insert(key(e));
            }
            HistKind::OfferResponse => {
                assert!(
                    offered.contains(&key(e)),
                    "{} answers no offer",
                    e.external_id
                );
                *responses.entry(e.teacher.clone().unwrap()).or_default() += 1;
                match e.outcome.as_deref() {
                    Some("accepted") => {
                        accepted.insert(key(e));
                    }
                    Some("declined") => {}
                    other => panic!("response outcome {other:?}"),
                }
            }
            HistKind::Hire => {
                assert!(
                    accepted.contains(&key(e)),
                    "hire {} was never accepted",
                    e.external_id
                );
                hires += 1;
            }
            _ => {}
        }
    }
    assert!(hires > 0, "June has hires");
    assert!(accepted.len() < offered.len(), "some offers are declined");

    // A teacher accepts at most one offer.
    let mut by_teacher: BTreeMap<&str, usize> = BTreeMap::new();
    for (t, _, _) in &accepted {
        *by_teacher.entry(t.as_str()).or_default() += 1;
    }
    assert!(by_teacher.values().all(|&n| n == 1));
}

#[test]
fn june_brings_postings_applications_excessing_and_the_open_market_window() {
    let (rendered, _, _) = june();
    let kinds: BTreeSet<HistKind> = events(rendered).iter().map(|e| e.kind).collect();
    for kind in [
        HistKind::VacancyOpen,
        HistKind::Application,
        HistKind::Offer,
        HistKind::OfferResponse,
        HistKind::Hire,
        HistKind::Exit,
    ] {
        assert!(kinds.contains(&kind), "no {kind:?} in June");
    }

    // June 1: transfer applicants get `open_market`; excessed teachers exit
    // by the school's hand.
    let june_1 = &rendered.files[&graph_file(day(6, 1))];
    assert!(june_1.contains(r#""key":"open_market","value":true"#));
    let excessed = events(rendered)
        .into_iter()
        .filter(|e| e.outcome.as_deref() == Some("excessed"))
        .collect::<Vec<_>>();
    assert!(!excessed.is_empty());
    assert!(excessed
        .iter()
        .all(|e| e.payload.as_ref().unwrap()["by"] == "school"));
}

#[test]
fn a_world_rendered_by_gale_seed_world_is_the_one_the_feed_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let config = SeedConfig {
        seed: 3,
        applicants: 60,
        schools: None,
        asof: day(6, 1),
    };
    let world = generate(&config).unwrap();
    Rendered::new(&world, Dist::vendored())
        .unwrap()
        .write_to(dir.path())
        .unwrap();
    let (back, truth) = gale_seed::load_world(dir.path()).unwrap();
    assert_eq!(back.applicants.len(), 60);
    assert_eq!(truth, Truth::from_dist(Dist::vendored(), 3));

    // An edited file is refused.
    let path = dir.path().join(gale_seed::APPLICANTS_FILE);
    let edited = std::fs::read_to_string(&path)
        .unwrap()
        .replace("app:00001", "app:99999");
    std::fs::write(&path, edited).unwrap();
    assert!(matches!(
        gale_seed::load_world(dir.path()),
        Err(gale_seed::SeedError::WorldMismatch { .. })
    ));
}
