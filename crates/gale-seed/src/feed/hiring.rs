//! A hiring day: the matcher's pairs on yesterday's graph become
//! applications, offers, responses and hires.
//!
//! - Every vacancy on a looking teacher's ranked list she has not applied to
//!   yet becomes an `application` (her list holds only vacancies she is
//!   eligible for).
//! - Every pair the engine made is an `offer`.
//! - Each teacher with offers picks one alternative by the planted teacher
//!   utility (`truth.json`) plus Gumbel noise: one of her offers, staying at
//!   her school (if she has one), or the outside option. The chosen offer is
//!   `accepted` and hired; every other is `declined`. Either way she stops
//!   looking; a teacher who takes the outside option leaves the system.
//!
//! No hire is made for a pair the engine did not produce.

use std::collections::BTreeMap;

use gale_doe::DoeRelation;
use gale_store::HistKind;
use serde_json::json;

use super::day::{appointed_at, Day, Event, EventIds};
use super::state::State;
use super::{Ctx, Matched, Streams};
use crate::dist::Status;
use crate::error::SeedError;
use crate::features::{teacher_at, utility};

/// What a teacher chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Offer(usize),
    Stay,
    Outside,
}

impl Choice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Offer(_) => "offer",
            Self::Stay => "stay",
            Self::Outside => "outside",
        }
    }
}

pub fn hire(
    day: &mut Day,
    state: &mut State<'_>,
    ids: &mut EventIds,
    ctx: &Ctx<'_>,
    matched: &Matched,
    rng: &mut Streams,
) -> Result<(), SeedError> {
    let date = day.date;
    let desync = |what: String| SeedError::Feed(format!("{date}: {what}"));

    for (app, list) in &matched.lists {
        let t = state
            .teacher(app)
            .ok_or_else(|| desync(format!("the matcher listed unknown applicant {app}")))?;
        if !state.teachers[t].seeking {
            return Err(desync(format!(
                "the matcher listed {app}, who is not looking"
            )));
        }
        for vac in list {
            let p = state
                .posting(vac)
                .ok_or_else(|| desync(format!("the matcher listed unknown vacancy {vac}")))?;
            if state.applied.insert((t, p)) {
                let school = state.school_of(p).id.as_str();
                day.event(
                    ids,
                    event(HistKind::Application, app, school, vac, None, None),
                );
            }
        }
    }

    // Offers, grouped by teacher in id order.
    let mut offers: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (app, vac) in &matched.pairs {
        let (t, p) = match (state.teacher(app), state.posting(vac)) {
            (Some(t), Some(p)) => (t, p),
            _ => return Err(desync(format!("the matcher paired unknown {app} or {vac}"))),
        };
        if !state.teachers[t].seeking || !state.postings[p].is_open() {
            return Err(desync(format!(
                "the matcher paired {app} with {vac}, not both open"
            )));
        }
        let school = state.school_of(p).id.as_str();
        day.event(ids, event(HistKind::Offer, app, school, vac, None, None));
        offers.entry(t).or_default().push(p);
    }

    for (t, held) in offers {
        let choice = choose(state, ctx, t, &held, rng);
        respond(day, state, ids, t, &held, choice);
    }
    Ok(())
}

/// The alternative with the highest planted utility plus Gumbel noise,
/// drawn offers first, then staying, then the outside option.
fn choose(state: &State<'_>, ctx: &Ctx<'_>, t: usize, held: &[usize], rng: &mut Streams) -> Choice {
    let truth = ctx.truth;
    let teacher = &state.teachers[t];
    let mut noisy = |base: f64| base + truth.scale * rng.feed.gumbel();
    let mut best = (Choice::Outside, f64::NEG_INFINITY);
    let mut consider = |choice: Choice, u: f64| {
        if u > best.1 {
            best = (choice, u);
        }
    };
    for &p in held {
        let v = &state.postings[p].vacancy;
        let x = teacher_at(&teacher.seed, v.school, &state.schools[v.school]);
        consider(Choice::Offer(p), noisy(utility(&truth.teacher, &x)));
    }
    if let Some(s) = teacher.employer() {
        let x = teacher_at(&teacher.seed, s, &state.schools[s]);
        consider(Choice::Stay, noisy(utility(&truth.teacher, &x)));
    }
    consider(Choice::Outside, noisy(truth.outside_option));
    best.0
}

/// Record teacher `t`'s responses to the offers she `held`, and the hire.
fn respond(
    day: &mut Day,
    state: &mut State<'_>,
    ids: &mut EventIds,
    t: usize,
    held: &[usize],
    choice: Choice,
) {
    let app = state.teachers[t].seed.id.clone();
    for &p in held {
        let vac = state.postings[p].vacancy.id.clone();
        let school = state.school_of(p).id.as_str();
        let (outcome, payload) = if choice == Choice::Offer(p) {
            ("accepted", None)
        } else {
            ("declined", Some(json!({ "for": choice.as_str() })))
        };
        day.event(
            ids,
            event(
                HistKind::OfferResponse,
                &app,
                school,
                &vac,
                Some(outcome),
                payload,
            ),
        );
    }

    match choice {
        Choice::Offer(p) => fill(day, state, ids, t, p),
        Choice::Stay => day.stop_seeking(state, t),
        Choice::Outside => {
            if state.teachers[t].is_employed() {
                day.exit(state, ids, t, "teacher", "left");
            } else {
                state.teachers[t].left = true;
                day.stop_seeking(state, t);
            }
        }
    }
}

/// Teacher `t` takes a seat of posting `p`: the seat fills, she moves there.
fn fill(day: &mut Day, state: &mut State<'_>, ids: &mut EventIds, t: usize, p: usize) {
    let app = state.teachers[t].seed.id.clone();
    let vac = state.postings[p].vacancy.id.clone();
    let s = state.postings[p].vacancy.school;
    let school = &state.schools[s];
    day.event(
        ids,
        event(HistKind::Hire, &app, &school.id, &vac, None, None),
    );

    let posting = &mut state.postings[p];
    posting.open -= 1;
    day.rows.attr(&vac, "seats", posting.open);
    if posting.open == 0 {
        posting.closed = true;
        day.event(
            ids,
            Event {
                kind: HistKind::VacancyClose,
                teacher: None,
                school: &school.id,
                vacancy: Some(&vac),
                outcome: Some("filled"),
                payload: None,
            },
        );
    }

    if let Some(from) = state.teachers[t].employer().filter(|&from| from != s) {
        let old = &state.schools[from].id;
        day.rows.unset_edge(&app, DoeRelation::EmployedAt, old);
        day.event(
            ids,
            event(
                HistKind::Transfer,
                &app,
                &school.id,
                &vac,
                None,
                Some(json!({ "from": old })),
            ),
        );
    }
    day.rows
        .edge(&app, DoeRelation::EmployedAt, &school.id, None);
    day.rows
        .attr(&app, "status", appointed_at(&school.school.dbn));
    day.rows.attr(&app, "principal_release", false);
    let teacher = &mut state.teachers[t];
    teacher.seed.status = Status::OmtSeeking;
    teacher.seed.school = Some(s);
    day.stop_seeking(state, t);
}

fn event<'a>(
    kind: HistKind,
    teacher: &'a str,
    school: &'a str,
    vacancy: &'a str,
    outcome: Option<&'a str>,
    payload: Option<serde_json::Value>,
) -> Event<'a> {
    Event {
        kind,
        teacher: Some(teacher),
        school,
        vacancy: Some(vacancy),
        outcome,
        payload,
    }
}
