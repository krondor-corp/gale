//! The preference builder on the Brooklyn fixture (see `crate::fixtures`).

use std::collections::HashMap;

use gale_doe::Market;
use gale_store::GraphSnapshot;

use super::*;
use crate::fixtures;
use crate::policy::{ExcessedPriority, MatchPolicy, SchoolWeights, Tiebreak};

struct Built {
    market: Market,
    prefs: Preferences,
}

impl Built {
    fn new(policy: &MatchPolicy, opts: BuildOptions) -> Self {
        Self::with(policy, opts, "")
    }

    /// The fixture plus `extra` rows, ingested as a second revision.
    fn with(policy: &MatchPolicy, opts: BuildOptions, extra: &str) -> Self {
        let mut store = fixtures::store();
        if !extra.is_empty() {
            fixtures::ingest(&mut store, fixtures::june(1), extra);
        }
        let snapshot = GraphSnapshot::at(None, store.db()).unwrap();
        let market = Market::from_snapshot(&snapshot);
        let signals = Signals::new(&market, &snapshot.index(), HashMap::new());
        let on = fixtures::june(1).date_naive();
        let prefs = Preferences::build(&market, &signals, policy, opts, on);
        Self { market, prefs }
    }

    fn applicant(&self, id: &str) -> usize {
        self.market
            .applicants
            .iter()
            .position(|a| a.node.external_id.as_str() == id)
            .unwrap()
    }

    fn vacancy(&self, id: &str) -> usize {
        self.market
            .vacancies
            .iter()
            .position(|v| v.node.external_id.as_str() == id)
            .unwrap()
    }

    /// The external ids on `vacancy`'s list, best first.
    fn vacancy_list(&self, vacancy: &str) -> Vec<&str> {
        self.prefs.vacancies[self.vacancy(vacancy)]
            .iter()
            .map(|r| {
                self.market.applicants[r.candidate]
                    .node
                    .external_id
                    .as_str()
            })
            .collect()
    }

    fn applicant_list(&self, applicant: &str) -> Vec<&str> {
        self.prefs.applicants[self.applicant(applicant)]
            .iter()
            .map(|r| self.market.vacancies[r.candidate].node.external_id.as_str())
            .collect()
    }
}

#[test]
fn carol_is_eligible_for_nothing_and_dan_only_for_esol() {
    let b = Built::new(&MatchPolicy::doe_default(), BuildOptions::default());

    assert_eq!(b.prefs.applicant_eligible[b.applicant("app:carol")], 0);
    assert!(b.applicant_list("app:carol").is_empty());
    assert_eq!(b.applicant_list("app:dan"), ["vac:15K011:002"]);
    assert_eq!(b.vacancy_list("vac:15K011:002"), ["app:dan"]);
}

#[test]
fn under_the_doe_default_excessed_bob_tops_both_math_lists() {
    let b = Built::new(&MatchPolicy::doe_default(), BuildOptions::default());

    // Alice outscores Bob (20 years, bilingual), but Bob is excessed.
    assert_eq!(b.vacancy_list("vac:15K011:001"), ["app:bob", "app:alice"]);
    let top = &b.prefs.vacancies[b.vacancy("vac:15K011:001")][0].score;
    assert!(top.priority);
    assert_eq!(top.parts["excessed"], 1.0);
}

#[test]
fn without_priority_the_schools_rank_alice_first() {
    let mut policy = MatchPolicy::doe_default();
    policy.school.excessed_priority = ExcessedPriority::None;
    let b = Built::new(&policy, BuildOptions::default());

    assert_eq!(b.vacancy_list("vac:15K011:001"), ["app:alice", "app:bob"]);
    let alice = &b.prefs.vacancies[b.vacancy("vac:15K011:001")][0].score;
    assert!(!alice.priority);
    assert!((alice.parts["experience_years"] - 1.6).abs() < 1e-9);
    assert_eq!(alice.parts["bilingual_ext"], 0.7);
}

#[test]
fn alice_prefers_ps_11_near_home_and_bob_prefers_ps_42_in_queens() {
    let b = Built::new(&MatchPolicy::doe_default(), BuildOptions::default());

    assert_eq!(
        b.applicant_list("app:alice"),
        ["vac:15K011:001", "vac:24Q042:001"]
    );
    assert_eq!(
        b.applicant_list("app:bob"),
        ["vac:24Q042:001", "vac:15K011:001"]
    );
    // Alice's score of P.S. 11 counts her k8 preference and her home borough.
    let ps_11 = &b.prefs.applicants[b.applicant("app:alice")][0].score;
    assert_eq!(ps_11.parts["stated"], 1.0);
    assert_eq!(ps_11.parts["same_borough"], 0.5);
    assert_eq!(ps_11.parts["hts"], -0.6);
    assert!(ps_11.parts["distance_km"] < 0.0);
}

#[test]
fn lists_are_truncated_to_the_list_length() {
    let opts = BuildOptions {
        list_len: 1,
        seed: 0,
    };
    let b = Built::new(&MatchPolicy::doe_default(), opts);
    assert_eq!(b.applicant_list("app:alice").len(), 1);
    assert_eq!(b.vacancy_list("vac:15K011:001"), ["app:bob"]);
    // Eligibility is counted before truncation.
    assert_eq!(b.prefs.applicant_eligible[b.applicant("app:alice")], 2);

    let instance = b.prefs.instance(&b.market);
    assert_eq!(instance.validate(), Ok(()));
    assert_eq!(instance.capacity, [1, 2, 1]);
}

#[test]
fn exact_ties_are_broken_by_the_seeded_lottery_the_same_way_every_time() {
    // Zero every weight: every score ties, and only the lottery orders.
    let policy = all_ties(Tiebreak::Lottery);
    let order = |seed| {
        let b = Built::new(&policy, BuildOptions { list_len: 20, seed });
        b.vacancy_list("vac:15K011:001")
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(7), order(7));
    let by_lottery = |seed| {
        let mut ids = vec!["app:alice", "app:bob"];
        ids.sort_by_key(|id| lottery(seed, id));
        ids.into_iter().map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(order(7), by_lottery(7));
    assert_eq!(order(8), by_lottery(8));
}

#[test]
fn among_exact_ties_the_senior_teacher_in_the_license_area_comes_first() {
    // Every score ties; Bob has 12 years of math seniority, Alice 3.
    let seniority = r#"
{"type":"attr","node":"app:alice","key":"seniority_years","value":3}
{"type":"attr","node":"app:bob","key":"seniority_years","value":12}
"#;
    let order = |tiebreak, seed| {
        let opts = BuildOptions { list_len: 20, seed };
        let b = Built::with(&all_ties(tiebreak), opts, seniority);
        b.vacancy_list("vac:15K011:001")
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };

    // Under `tiebreak = "seniority"` Bob is first whatever the lottery says…
    for seed in 0..8 {
        assert_eq!(order(Tiebreak::Seniority, seed), ["app:bob", "app:alice"]);
    }
    // …while the lottery alone puts Alice first for some seed.
    assert!((0..8).any(|seed| order(Tiebreak::Lottery, seed)[0] == "app:alice"));
}

/// The DOE default with every school weight zeroed, so every score ties.
fn all_ties(tiebreak: Tiebreak) -> MatchPolicy {
    let mut policy = MatchPolicy::doe_default();
    policy.school = SchoolWeights {
        stated: 0.0,
        experience_years: 0.0,
        excessed: 0.0,
        bilingual_ext: 0.0,
        cert_match: 0.0,
        graph: 0.0,
        semantic: 0.0,
        excessed_priority: ExcessedPriority::None,
        tiebreak,
    };
    policy
}
