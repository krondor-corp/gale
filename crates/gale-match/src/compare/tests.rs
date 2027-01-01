//! Comparing the two ways to fill the Brooklyn fixture (see `crate::fixtures`).
//!
//! Alice and Bob can both teach either math seat. Alice wants to stay at
//! P.S. 11; Bob lives in Queens and wants P.S. 42, and as an excessed teacher
//! he is every school's first pick. Dan is the only ESOL teacher, and Carol
//! is eligible for nothing.

use super::*;
use crate::fixtures;

fn comparison(seed: u64) -> Comparison {
    let request = CompareRequest {
        as_of: AsOf::Latest,
        policy: MatchPolicy::doe_default(),
        seed,
    };
    compare(&fixtures::store(), &request).unwrap()
}

fn vacancy_of<'a>(outcome: &'a Outcome, applicant: &str) -> Option<&'a str> {
    outcome
        .placements
        .iter()
        .find(|p| p.applicant.as_str() == applicant)
        .and_then(|p| p.vacancy.as_ref())
        .map(ExternalId::as_str)
}

#[test]
fn deferred_acceptance_gives_alice_bob_and_dan_their_first_choices() {
    let c = comparison(0);
    let da = &c.deferred_acceptance;

    assert_eq!(vacancy_of(da, "app:alice"), Some("vac:15K011:001"));
    assert_eq!(vacancy_of(da, "app:bob"), Some("vac:24Q042:001"));
    assert_eq!(vacancy_of(da, "app:dan"), Some("vac:15K011:002"));
    assert_eq!(vacancy_of(da, "app:carol"), None);

    assert_eq!(da.quality.matched, 3);
    assert_eq!(da.quality.first_choice, 3);
    assert_eq!(da.quality.blocking_pairs, 0);
    assert_eq!(da.quality.applicants_with_a_better_offer, 0);
}

#[test]
fn a_random_draw_fills_the_same_seats_but_can_send_bob_where_he_would_rather_leave() {
    // --- Whatever the seed, three qualified teachers fill three seats ---
    let draws: Vec<Comparison> = (0..32).map(comparison).collect();
    for c in &draws {
        assert_eq!(c.random.quality.matched, 3);
        assert_eq!(vacancy_of(&c.random, "app:carol"), None);
        assert_eq!(vacancy_of(&c.random, "app:dan"), Some("vac:15K011:002"));
        assert_eq!(c.deferred_acceptance.quality.blocking_pairs, 0);
    }

    // --- Some draw swaps Alice and Bob ---
    let swapped = draws
        .iter()
        .find(|c| vacancy_of(&c.random, "app:bob") == Some("vac:15K011:001"))
        .expect("some seed in 0..32 sends Bob to P.S. 11");
    assert_eq!(
        vacancy_of(&swapped.random, "app:alice"),
        Some("vac:24Q042:001")
    );

    // Only Dan has his first choice now.
    assert_eq!(swapped.random.quality.first_choice, 1);

    // Bob would rather be at P.S. 42, and P.S. 42 would rather have Bob than
    // Alice: one blocking pair. Alice would rather be at P.S. 11 too, but
    // P.S. 11 prefers the Bob it has, so she has nowhere better to go.
    let blocking = &swapped.random.blocking_pairs;
    assert_eq!(blocking.len(), 1);
    assert_eq!(blocking[0].applicant.as_str(), "app:bob");
    assert_eq!(blocking[0].vacancy.as_str(), "vac:24Q042:001");
    assert_eq!(swapped.random.quality.applicants_with_a_better_offer, 1);
}

#[test]
fn both_outcomes_are_judged_on_the_same_untruncated_lists() {
    let c = comparison(0);

    let alice = c.applicants.iter().find(|a| a.label == "Alice").unwrap();
    let listed: Vec<&str> = alice.list.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(listed, ["vac:15K011:001", "vac:24Q042:001"]);

    let ps42 = c
        .vacancies
        .iter()
        .find(|v| v.id.as_str() == "vac:24Q042:001")
        .unwrap();
    let ranked: Vec<&str> = ps42.list.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ranked, ["app:bob", "app:alice"]);
    assert_eq!(c.seats, 4);
}
