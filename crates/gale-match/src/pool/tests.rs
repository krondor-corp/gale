//! The Brooklyn fixture as a pool (see `crate::fixtures`).
//!
//! Alice and Bob can both teach either math seat. Alice wants to stay at
//! P.S. 11; Bob lives in Queens and wants P.S. 42, and as an excessed teacher
//! he is every school's first pick. Dan is the only ESOL teacher, and Carol
//! is eligible for nothing.

use super::*;
use crate::fixtures;

fn brooklyn() -> Pool {
    let request = PoolRequest {
        as_of: AsOf::Latest,
        policy: MatchPolicy::doe_default(),
        seed: 0,
    };
    pool(&fixtures::store(), &request).unwrap()
}

fn vacancy_of<'a>(pool: &'a Pool, applicant: &str) -> Option<&'a str> {
    pool.placements
        .iter()
        .find(|p| p.applicant.as_str() == applicant)
        .and_then(|p| p.vacancy.as_ref())
        .map(ExternalId::as_str)
}

#[test]
fn alice_bob_and_dan_get_their_first_choices_and_carol_nothing() {
    let p = brooklyn();

    assert_eq!(vacancy_of(&p, "app:alice"), Some("vac:15K011:001"));
    assert_eq!(vacancy_of(&p, "app:bob"), Some("vac:24Q042:001"));
    assert_eq!(vacancy_of(&p, "app:dan"), Some("vac:15K011:002"));
    assert_eq!(vacancy_of(&p, "app:carol"), None);

    assert_eq!(p.seats, 4);
    assert_eq!(p.quality.matched, 3);
    assert_eq!(p.quality.first_choice, 3);
    assert_eq!(p.quality.blocking_pairs, 0);
}

#[test]
fn alice_and_bob_each_travel_about_a_mile_and_dan_has_no_home_on_record() {
    let p = brooklyn();

    // Alice lives around the corner from P.S. 11, and Bob from P.S. 42.
    let mean = p.quality.mean_distance_km.unwrap();
    assert!(mean < 2.0, "mean is {mean} km");

    // Dan is placed, but left out of the mean.
    let dan = p
        .placements
        .iter()
        .find(|p| p.applicant.as_str() == "app:dan")
        .unwrap();
    assert!(dan.vacancy.is_some());
    assert_eq!(dan.distance_km, None);
}

#[test]
fn replaying_the_rounds_ends_where_everyone_was_placed() {
    let p = brooklyn();

    // One round: Alice, Bob and Dan each ask for their first choice and
    // nobody is turned away. Carol has nowhere to ask.
    assert_eq!(p.rounds.len(), 1);
    assert_eq!(p.rounds[0].asked, 3);
    assert_eq!(p.rounds[0].turned_away, 0);

    let mut held: std::collections::BTreeMap<&str, Option<&str>> = p
        .placements
        .iter()
        .map(|p| (p.applicant.as_str(), None))
        .collect();
    for hold in p.rounds.iter().flat_map(|r| &r.moves) {
        held.insert(
            hold.applicant.as_str(),
            hold.vacancy.as_ref().map(ExternalId::as_str),
        );
    }
    for placement in &p.placements {
        assert_eq!(
            held[placement.applicant.as_str()],
            placement.vacancy.as_ref().map(ExternalId::as_str)
        );
    }
}

#[test]
fn every_participant_carries_its_full_list_and_profile() {
    let p = brooklyn();

    // Lists are not truncated: Alice ranks both math seats, her own school first.
    let alice = p.applicants.iter().find(|a| a.label == "Alice").unwrap();
    let listed: Vec<&str> = alice.list.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(listed, ["vac:15K011:001", "vac:24Q042:001"]);
    assert_eq!(alice.profile.years_experience, 20);
    assert_eq!(alice.profile.preferences.len(), 1);

    // P.S. 42 ranks Bob, an excessed teacher, ahead of Alice.
    let ps42 = p
        .vacancies
        .iter()
        .find(|v| v.id.as_str() == "vac:24Q042:001")
        .unwrap();
    let ranked: Vec<&str> = ps42.list.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ranked, ["app:bob", "app:alice"]);
    assert!(!ps42.school_profile.hard_to_staff);
    assert_eq!(ps42.posting.seats, 1);
}
