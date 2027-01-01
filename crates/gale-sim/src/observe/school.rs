//! School-side evidence: hires from the applicant pool, sequential for
//! multi-seat vacancies (exploded logit).

use std::collections::{BTreeMap, BTreeSet};

use super::observations::Observations;
use super::rows::{Event, EventKind};
use super::{Alternative, ObserveError, Observed};
use crate::estimate::ChoiceSituation;
use crate::noise::Side;

/// A vacancy: its school, its reference (when events name one) and season.
type VacancyKey = (u32, Option<String>, i32);

/// The picks of every vacancy with a hire, or closed with seats left: at
/// each hire, the pool then (applied by that time, not yet hired there or
/// elsewhere) and the one hired; a closed vacancy with seats left ends with
/// the outside option at its close. A vacancy still open with no hire is
/// not a choice yet.
pub(crate) fn hires(obs: &Observations) -> Result<Vec<Observed>, ObserveError> {
    let key = |e: &Event| (e.school, e.vacancy.clone(), e.season);
    let mut vacancies: BTreeMap<VacancyKey, Vacancy> = BTreeMap::new();
    for e in obs.of_kind(EventKind::Hire) {
        vacancies.entry(key(e)).or_default().hires.push(e);
    }
    for e in obs.of_kind(EventKind::VacancyOpen) {
        vacancies.entry(key(e)).or_default().seats = e.seats.unwrap_or(1);
    }
    for e in obs.of_kind(EventKind::VacancyClose) {
        vacancies.entry(key(e)).or_default().closed_at = Some(e.occurred_at);
    }

    let mut out = Vec::new();
    for ((school, vacancy, season), v) in &vacancies {
        let (school, season) = (*school, *season);
        let mut picked: Vec<u32> = Vec::new();
        for hire in &v.hires {
            let Some(teacher) = hire.teacher.filter(|t| !picked.contains(t)) else {
                continue;
            };
            let mut pool = pool(
                obs,
                school,
                vacancy.as_ref(),
                season,
                hire.occurred_at,
                &picked,
            );
            // A hire without a recorded application was in the pool anyway.
            pool.insert(teacher);
            let chosen = pool.iter().position(|&t| t == teacher);
            out.push(stage(obs, school, season, hire.occurred_at, &pool, chosen)?);
            picked.push(teacher);
        }
        let seats = usize::try_from(v.seats).unwrap_or(usize::MAX).max(1);
        if let Some(closed_at) = v.closed_at.filter(|_| picked.len() < seats) {
            let pool = pool(obs, school, vacancy.as_ref(), season, closed_at, &picked);
            if !pool.is_empty() {
                out.push(stage(obs, school, season, closed_at, &pool, None)?);
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Default)]
struct Vacancy<'a> {
    hires: Vec<&'a Event>,
    seats: u32,
    closed_at: Option<i64>,
}

/// Who the school could still pick at `at`: teachers who had applied to the
/// vacancy (to any of the school's vacancies when it names none), minus
/// those it already `picked` and those hired elsewhere before `at`.
fn pool(
    obs: &Observations,
    school: u32,
    vacancy: Option<&String>,
    season: i32,
    at: i64,
    picked: &[u32],
) -> BTreeSet<u32> {
    let gone: BTreeSet<u32> = obs
        .of_kind(EventKind::Hire)
        .filter(|h| h.school != school && h.season == season && h.occurred_at < at)
        .filter_map(|h| h.teacher)
        .collect();
    obs.of_kind(EventKind::Application)
        .filter(|a| {
            a.school == school
                && a.season == season
                && a.occurred_at <= at
                && (vacancy.is_none() || a.vacancy.as_ref() == vacancy)
        })
        .filter_map(|a| a.teacher)
        .filter(|t| !picked.contains(t) && !gone.contains(t))
        .collect()
}

fn stage(
    obs: &Observations,
    school: u32,
    season: i32,
    at: i64,
    pool: &BTreeSet<u32>,
    chosen: Option<usize>,
) -> Result<Observed, ObserveError> {
    let rows = pool
        .iter()
        .map(|&t| {
            obs.features(Side::School, t, school, season)
                .map(<[f64]>::to_vec)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Observed {
        chooser: school,
        season,
        at,
        options: pool.iter().map(|&t| Alternative::Teacher(t)).collect(),
        chosen,
        situation: ChoiceSituation::new(&rows, chosen, school)?,
    })
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::super::{Built, Evidence};
    use super::*;

    fn hires_of(events: Vec<Event>) -> Vec<Observed> {
        let obs = Observations::new(JUN_1, 3, events, vec![], every_school_row()).unwrap();
        match obs.build(Evidence::Hire).unwrap() {
            Built::Choices(c) => c.observed,
            missing => panic!("expected choices, got {missing:?}"),
        }
    }

    fn apply(id: &str, at: i64, teacher: u32, school: u32, vacancy: &str) -> Event {
        at_vacancy(
            id,
            EventKind::Application,
            at,
            Some(teacher),
            school,
            vacancy,
        )
    }

    fn hire(id: &str, at: i64, teacher: u32, school: u32, vacancy: &str) -> Event {
        at_vacancy(id, EventKind::Hire, at, Some(teacher), school, vacancy)
    }

    #[test]
    fn ps_11_fills_two_seats_carol_then_alice_each_pick_leaving_the_pool() {
        // P.S. 11 posts two SWD seats; Alice, Bob and Carol apply.
        let events = vec![
            opening("ev-0", MAR_1, PS_11, "v-swd", 2),
            apply("ev-1", MAR_1, ALICE, PS_11, "v-swd"),
            apply("ev-2", MAR_1, BOB, PS_11, "v-swd"),
            apply("ev-3", MAR_15, CAROL, PS_11, "v-swd"),
            hire("ev-4", APR_1, CAROL, PS_11, "v-swd"),
            hire("ev-5", APR_15, ALICE, PS_11, "v-swd"),
        ];

        let stages = hires_of(events);

        // Carol from all three, then Alice from Alice and Bob; both seats
        // are filled, so no outside-option stage.
        let [first, second] = stages.as_slice() else {
            panic!("two picks")
        };
        assert_eq!(
            first.options,
            [
                Alternative::Teacher(ALICE),
                Alternative::Teacher(BOB),
                Alternative::Teacher(CAROL),
            ]
        );
        assert_eq!(first.chosen, Some(2));
        assert_eq!(
            second.options,
            [Alternative::Teacher(ALICE), Alternative::Teacher(BOB)]
        );
        assert_eq!(second.chosen, Some(0));
        assert!(stages.iter().all(|s| s.situation.cluster() == PS_11));
    }

    #[test]
    fn the_pool_at_a_hire_holds_only_who_had_applied_and_was_still_available() {
        // Carol applies to P.S. 42 after it hires Alice, and Bob was hired
        // by P.S. 7 the week before: neither was in P.S. 42's pool.
        let events = vec![
            apply("ev-1", MAR_1, ALICE, PS_42, "v-math"),
            apply("ev-2", MAR_1, BOB, PS_42, "v-math"),
            hire("ev-3", MAR_15, BOB, PS_7, "v-ela"),
            hire("ev-4", APR_1, ALICE, PS_42, "v-math"),
            apply("ev-5", APR_15, CAROL, PS_42, "v-math"),
        ];

        let stages = hires_of(events);

        let ps_42 = stages.iter().find(|s| s.chooser == PS_42).unwrap();
        assert_eq!(ps_42.options, [Alternative::Teacher(ALICE)]);
        assert_eq!(ps_42.chosen, Some(0));
        // P.S. 7 hired Bob with no recorded application: he alone was its
        // pool.
        let ps_7 = stages.iter().find(|s| s.chooser == PS_7).unwrap();
        assert_eq!(ps_7.options, [Alternative::Teacher(BOB)]);
    }

    #[test]
    fn ps_7_closes_a_two_seat_vacancy_after_one_hire_leaving_the_other_seat_open() {
        let events = vec![
            opening("ev-0", MAR_1, PS_7, "v-bil", 2),
            apply("ev-1", MAR_1, ALICE, PS_7, "v-bil"),
            apply("ev-2", MAR_1, BOB, PS_7, "v-bil"),
            hire("ev-3", APR_1, BOB, PS_7, "v-bil"),
            at_vacancy("ev-4", EventKind::VacancyClose, MAY_1, None, PS_7, "v-bil"),
        ];

        let stages = hires_of(events);

        // Bob, then the outside option over Alice.
        let [bob, open_seat] = stages.as_slice() else {
            panic!("a pick and the outside option")
        };
        assert_eq!(bob.chosen, Some(1));
        assert_eq!(open_seat.options, [Alternative::Teacher(ALICE)]);
        assert_eq!(open_seat.chosen, None);
        assert_eq!(open_seat.at, MAY_1);
    }
}
