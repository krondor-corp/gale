//! Teacher-side evidence: offer responses, and transfers and exits.
//!
//! Both choose among the offers the teacher held, staying at her school
//! (when she has one) and the outside option; see [`super::Evidence`].

use std::collections::BTreeSet;

use super::observations::Observations;
use super::rows::EventKind;
use super::{Alternative, ObserveError, Observed};
use crate::estimate::ChoiceSituation;
use crate::noise::Side;

/// One situation per teacher and season with an offer response, at her
/// decisive response: her first acceptance, else her last decline.
pub(crate) fn offer_responses(obs: &Observations) -> Result<Vec<Observed>, ObserveError> {
    let deciders: BTreeSet<(u32, i32)> = obs
        .of_kind(EventKind::OfferResponse)
        .filter_map(|r| r.teacher.map(|t| (t, r.season)))
        .collect();
    let mut out = Vec::with_capacity(deciders.len());
    for (teacher, season) in deciders {
        let responses: Vec<_> = obs
            .teacher_events(EventKind::OfferResponse, teacher, season)
            .collect();
        let accepted = responses.iter().find(|r| r.accepted == Some(true));
        let decisive = accepted.or(responses.last()).expect("a decider responded");
        let at = decisive.occurred_at;

        // She held the offer she answered, recorded or not.
        let mut schools = obs.offers_held(teacher, season, at);
        if !schools.contains(&decisive.school) {
            schools.push(decisive.school);
        }
        let stay = obs.employer(teacher, season);
        let chosen = match accepted {
            Some(a) => Choice::School(a.school),
            None if stay.is_some() => Choice::Stay,
            None => Choice::Outside,
        };
        out.push(situation(obs, teacher, season, at, &schools, stay, chosen)?);
    }
    Ok(out)
}

/// One situation per teacher employed going into a season: she moved (a
/// transfer, or an exit followed by a hire elsewhere), left the system (an
/// exit alone), or stayed. School-initiated exits are not her choice: they
/// are counted, and left out.
pub(crate) fn transfers_and_exits(
    obs: &Observations,
) -> Result<(Vec<Observed>, usize), ObserveError> {
    let mut out = Vec::new();
    let mut school_initiated = 0;
    for job in obs.employment() {
        let (teacher, season, own) = (job.teacher, job.season, job.school);
        let exit = obs.teacher_events(EventKind::Exit, teacher, season).next();
        if exit.is_some_and(|e| e.by_school) {
            school_initiated += 1;
            continue;
        }
        let elsewhere = |kind| {
            obs.teacher_events(kind, teacher, season)
                .find(move |e| e.school != own)
        };
        let moved = elsewhere(EventKind::Transfer).or_else(|| elsewhere(EventKind::Hire));

        let (at, chosen) = match (moved, exit) {
            // Leaving for another NYC school is a move, not a leave.
            (Some(m), e) => (
                e.map_or(m.occurred_at, |e| e.occurred_at.max(m.occurred_at)),
                Choice::School(m.school),
            ),
            (None, Some(e)) => (e.occurred_at, Choice::Outside),
            // She stayed: decided at her last answer to an offer, or by the
            // season's end if she answered none.
            (None, None) => (
                obs.teacher_events(EventKind::OfferResponse, teacher, season)
                    .last()
                    .map_or(i64::MAX, |r| r.occurred_at),
                Choice::Stay,
            ),
        };
        let mut schools = obs.offers_held(teacher, season, at);
        if let Choice::School(j) = chosen {
            if !schools.contains(&j) {
                schools.push(j);
            }
        }
        out.push(situation(
            obs,
            teacher,
            season,
            at,
            &schools,
            Some(own),
            chosen,
        )?);
    }
    Ok((out, school_initiated))
}

/// What the teacher took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    School(u32),
    Stay,
    Outside,
}

/// The teacher's choice among `schools` (her own school among them is her
/// stay option), staying at `stay`, and the outside option.
fn situation(
    obs: &Observations,
    teacher: u32,
    season: i32,
    at: i64,
    schools: &[u32],
    stay: Option<u32>,
    chosen: Choice,
) -> Result<Observed, ObserveError> {
    let mut options: Vec<Alternative> = schools
        .iter()
        .map(|&j| {
            if Some(j) == stay {
                Alternative::Stay(j)
            } else {
                Alternative::School(j)
            }
        })
        .collect();
    if let Some(k) = stay.filter(|k| !schools.contains(k)) {
        options.push(Alternative::Stay(k));
    }
    let chosen = match chosen {
        Choice::School(j) if Some(j) == stay => {
            options.iter().position(|o| *o == Alternative::Stay(j))
        }
        Choice::School(j) => options.iter().position(|o| *o == Alternative::School(j)),
        Choice::Stay => options
            .iter()
            .position(|o| matches!(o, Alternative::Stay(_))),
        Choice::Outside => None,
    };
    let rows = options
        .iter()
        .map(|o| {
            let (Alternative::School(j) | Alternative::Stay(j)) = *o else {
                unreachable!("teacher options are schools")
            };
            obs.features(Side::Teacher, teacher, j, season)
                .map(<[f64]>::to_vec)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Observed {
        chooser: teacher,
        season,
        at,
        situation: ChoiceSituation::new(&rows, chosen, teacher)?,
        options,
        chosen,
    })
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::super::rows::Event;
    use super::super::{Built, Choices, Evidence};
    use super::*;

    fn build(evidence: Evidence, events: Vec<Event>, jobs: &[(u32, u32)]) -> Choices {
        let employment = jobs.iter().map(|&(t, s)| employed(t, s)).collect();
        let obs = Observations::new(JUN_1, 3, events, employment, every_teacher_row(jobs)).unwrap();
        match obs.build(evidence).unwrap() {
            Built::Choices(c) => c,
            missing => panic!("expected choices, got {missing:?}"),
        }
    }

    // --- Offer responses -------------------------------------------------

    #[test]
    fn alice_accepts_ps_42_over_the_ps_7_offer_she_still_held_and_staying_at_ps_11() {
        // Alice teaches at P.S. 11. P.S. 7 offers in March, P.S. 42 in
        // April; she accepts P.S. 42 on 15 April, with P.S. 7 unanswered.
        // P.S. 11 renews nobody, so staying is her third inside option.
        let events = vec![
            offer("ev-1", MAR_15, 2, ALICE, PS_7),
            offer("ev-2", APR_1, 2, ALICE, PS_42),
            response("ev-3", APR_15, ALICE, PS_42, true),
            // An offer after her decision was not in her choice set.
            offer("ev-4", MAY_1, 2, ALICE, PS_11),
        ];

        let choices = build(Evidence::OfferResponse, events, &[(ALICE, PS_11)]);

        let [alice] = choices.observed.as_slice() else {
            panic!("one decision")
        };
        assert_eq!(alice.at, APR_15);
        assert_eq!(
            alice.options,
            [
                Alternative::School(PS_7),
                Alternative::School(PS_42),
                Alternative::Stay(PS_11),
            ]
        );
        assert_eq!(alice.chosen, Some(1));
        assert_eq!(alice.situation.options(), 3);
        assert_eq!(alice.situation.cluster(), ALICE);
    }

    #[test]
    fn bob_declines_his_only_offer_and_with_no_school_takes_the_outside_option() {
        // Bob has no school. P.S. 7 offers; he declined an earlier P.S. 42
        // offer in March, so only P.S. 7 is held when he declines it too.
        let events = vec![
            offer("ev-1", MAR_1, 2, BOB, PS_42),
            response("ev-2", MAR_15, BOB, PS_42, false),
            offer("ev-3", APR_1, 2, BOB, PS_7),
            response("ev-4", APR_15, BOB, PS_7, false),
        ];

        let choices = build(Evidence::OfferResponse, events, &[]);

        let [bob] = choices.observed.as_slice() else {
            panic!("one decision")
        };
        assert_eq!(bob.at, APR_15);
        assert_eq!(bob.options, [Alternative::School(PS_7)]);
        assert_eq!(bob.chosen, None);
    }

    #[test]
    fn carol_declines_ps_42_and_chooses_to_stay_at_ps_11() {
        let events = vec![
            offer("ev-1", APR_1, 2, CAROL, PS_42),
            response("ev-2", APR_15, CAROL, PS_42, false),
        ];

        let choices = build(Evidence::OfferResponse, events, &[(CAROL, PS_11)]);

        let carol = &choices.observed[0];
        assert_eq!(
            carol.options,
            [Alternative::School(PS_42), Alternative::Stay(PS_11)]
        );
        assert_eq!(carol.chosen, Some(1));
    }

    #[test]
    fn the_teacher_side_choice_set_is_recorded_on_the_logit_with_its_caveat() {
        let events = vec![
            offer("ev-1", APR_1, 2, ALICE, PS_42),
            response("ev-2", APR_15, ALICE, PS_42, true),
        ];
        let choices = build(Evidence::OfferResponse, events, &[(ALICE, PS_11)]);

        let logit = choices
            .logit(vec!["school".into(), "incumbent".into()])
            .unwrap();

        assert_eq!(logit.choice_set, Evidence::OfferResponse.choice_set());
        assert!(logit.choice_set.contains("among offers, not all vacancies"));
    }

    // --- Transfers and exits ---------------------------------------------

    #[test]
    fn alice_transfers_bob_leaves_the_system_and_carol_stays() {
        // All three teach going into 2025: Alice and Bob at P.S. 11, Carol
        // at P.S. 42.
        let jobs = [(ALICE, PS_11), (BOB, PS_11), (CAROL, PS_42)];
        let events = vec![
            // Alice holds offers from P.S. 7 and P.S. 42 and transfers to
            // P.S. 42.
            offer("ev-1", MAR_15, 2, ALICE, PS_7),
            offer("ev-2", APR_1, 2, ALICE, PS_42),
            event("ev-3", EventKind::Transfer, APR_15, Some(ALICE), PS_42),
            // Bob leaves the system on his own.
            exit("ev-4", MAY_1, BOB, PS_11, false),
            // P.S. 7 makes Carol an offer she never answers.
            offer("ev-5", MAY_15, 2, CAROL, PS_7),
        ];

        let choices = build(Evidence::TransferExit, events, &jobs);

        let [alice, bob, carol] = choices.observed.as_slice() else {
            panic!("one situation per employed teacher")
        };
        assert_eq!(
            alice.options,
            [
                Alternative::School(PS_7),
                Alternative::School(PS_42),
                Alternative::Stay(PS_11),
            ]
        );
        assert_eq!(alice.chosen, Some(1));

        // Bob had no offers: stay or leave, and he left.
        assert_eq!(bob.options, [Alternative::Stay(PS_11)]);
        assert_eq!(bob.chosen, None);

        // Carol stayed, with the P.S. 7 offer still on the table.
        assert_eq!(
            carol.options,
            [Alternative::School(PS_7), Alternative::Stay(PS_42)]
        );
        assert_eq!(carol.chosen, Some(1));
        assert_eq!(carol.at, i64::MAX);
    }

    #[test]
    fn bob_exits_ps_11_and_is_hired_at_ps_7_which_is_a_move_not_a_leave() {
        let events = vec![
            exit("ev-1", APR_1, BOB, PS_11, false),
            event("ev-2", EventKind::Hire, MAY_1, Some(BOB), PS_7),
            // A transfer elsewhere keeps the Transfer kind present.
            event("ev-3", EventKind::Transfer, MAY_1, Some(CAROL), PS_42),
        ];

        let choices = build(Evidence::TransferExit, events, &[(BOB, PS_11)]);

        let bob = &choices.observed[0];
        assert_eq!(
            bob.options,
            [Alternative::School(PS_7), Alternative::Stay(PS_11)]
        );
        assert_eq!(bob.chosen, Some(0));
        assert_eq!(bob.at, MAY_1);
    }

    #[test]
    fn carol_excessed_by_ps_42_is_flagged_and_left_out_of_the_teachers_choices() {
        let events = vec![
            exit("ev-1", APR_1, CAROL, PS_42, true),
            event("ev-2", EventKind::Transfer, MAY_1, Some(ALICE), PS_7),
        ];

        let choices = build(
            Evidence::TransferExit,
            events,
            &[(CAROL, PS_42), (ALICE, PS_11)],
        );

        assert_eq!(choices.school_initiated, 1);
        assert_eq!(choices.observed.len(), 1);
        assert_eq!(choices.observed[0].chooser, ALICE);
    }
}
