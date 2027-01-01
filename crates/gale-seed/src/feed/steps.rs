//! The calendar's steps, other than hiring: the world on the first day,
//! new certificates, expiries, withdrawals, postings, excessing, the Open
//! Market window, resignations and postings that close unfilled.

use chrono::{Datelike, Days};
use gale_store::HistKind;
use serde_json::json;

use gale_doe::DoeRelation;

use super::day::{Day, Event, EventIds};
use super::state::State;
use super::{Ctx, Streams};
use crate::error::SeedError;
use crate::rows::{self, certificate_value};
use crate::text;
use crate::world::draw_newcomer;

/// The first day: every school and applicant of the world.
pub fn baseline(day: &mut Day, state: &State<'_>) {
    for s in state.schools {
        day.rows.merge(rows::school(s));
    }
    for t in &state.teachers {
        day.rows.merge(rows::applicant(&t.seed, state.schools));
    }
}

/// NYSED issues certificates: new applicants join the pool.
pub fn newcomers(
    day: &mut Day,
    state: &mut State<'_>,
    ctx: &Ctx<'_>,
    rng: &mut Streams,
) -> Result<(), SeedError> {
    let n = rng
        .feed
        .poisson(ctx.calendar.certificates.issued_per_day * ctx.scale);
    for _ in 0..n {
        let id = format!("app:{:05}", state.teachers.len() + 1);
        let mut a = draw_newcomer(&id, day.date, ctx.dist, state.schools, &mut rng.newcomers)?;
        a.statement = text::applicant_statement(&a, &mut rng.text);
        day.rows.merge(rows::applicant(&a, state.schools));
        state.add_teacher(a);
    }
    Ok(())
}

/// Certificates that expire today lapse (`active: false`).
pub fn expiries(day: &mut Day, state: &State<'_>) {
    for t in state.teachers.iter().filter(|t| !t.left) {
        for cert in &t.seed.certs {
            if cert.expires_on == Some(day.date) {
                let value = certificate_value(cert, false);
                let c = format!("cert:{}", cert.code);
                day.rows
                    .edge(&t.seed.id, DoeRelation::HoldsCertificate, &c, Some(value));
            }
        }
    }
}

/// Some applicants still looking withdraw.
pub fn withdrawals(day: &mut Day, state: &mut State<'_>, ctx: &Ctx<'_>, rng: &mut Streams) {
    let pct = ctx.calendar.withdrawals.pct_per_day;
    for t in 0..state.teachers.len() {
        if state.teachers[t].seeking && rng.feed.chance_pct(pct) {
            day.stop_seeking(state, t);
        }
    }
}

/// Vacancies go up: the world's on their posting day (or the first day, if
/// that is later), and each wave's new ones.
pub fn postings(
    day: &mut Day,
    state: &mut State<'_>,
    ids: &mut EventIds,
    ctx: &Ctx<'_>,
    first: bool,
    rng: &mut Streams,
) -> Result<(), SeedError> {
    let mut due: Vec<usize> = (0..state.postings.len())
        .filter(|&p| {
            let v = &state.postings[p];
            !v.posted
                && (v.vacancy.posting_start == day.date
                    || first && v.vacancy.posting_start < day.date)
        })
        .collect();

    for wave in &ctx.calendar.postings {
        let n = rng.feed.poisson(wave.rate_on(day.date) * ctx.scale);
        let end = day.date + Days::new(wave.open_days.into());
        for _ in 0..n {
            let drawn = ctx.poster.post(
                &mut rng.vacancies,
                &mut state.per_school,
                state.postings.len(),
                day.date,
                end,
            )?;
            for mut v in drawn {
                v.description =
                    text::vacancy_description(&v, &state.schools[v.school], &mut rng.text);
                due.push(state.add_posting(v));
            }
        }
    }

    let (opens, closes) = ctx.calendar.open_market.in_year(day.date.year());
    for p in due {
        let posting = &mut state.postings[p];
        posting.posted = true;
        let v = &posting.vacancy;
        let school = &state.schools[v.school];
        day.rows.merge(rows::vacancy(v, school));
        day.rows.attr(&v.id, "open_market_start", opens.to_string());
        day.rows.attr(&v.id, "open_market_end", closes.to_string());
        day.event(
            ids,
            Event {
                kind: HistKind::VacancyOpen,
                teacher: None,
                school: &school.id,
                vacancy: Some(&v.id),
                outcome: None,
                payload: Some(json!({
                    "seats": v.seats,
                    "license_area": v.license.as_str(),
                    "posting_end": v.posting_end.to_string(),
                })),
            },
        );
    }
    Ok(())
}

/// June: schools lose positions, and each one's least senior teacher is
/// excessed.
pub fn excessing(
    day: &mut Day,
    state: &mut State<'_>,
    ids: &mut EventIds,
    ctx: &Ctx<'_>,
    rng: &mut Streams,
) {
    let excessing = &ctx.calendar.excessing;
    if !excessing.window.contains(day.date) {
        return;
    }
    for s in 0..state.schools.len() {
        let junior = (0..state.teachers.len())
            .filter(|&t| state.teachers[t].employer() == Some(s))
            .min_by_key(|&t| (state.teachers[t].seed.seniority, t));
        let Some(t) = junior else { continue };
        if rng.feed.chance_pct(excessing.school_pct_per_day) {
            day.exit(state, ids, t, "school", "excessed");
        }
    }
}

/// The Open Market Transfer window opens or closes on transfer applicants.
pub fn open_market(day: &mut Day, state: &mut State<'_>, ctx: &Ctx<'_>) {
    let om = &ctx.calendar.open_market;
    for t in &mut state.teachers {
        if om.opens.is(day.date) && t.seeking && t.needs_window() && !t.open_market {
            day.rows.attr(&t.seed.id, "open_market", true);
            t.open_market = true;
        }
        if om.closes.is(day.date) && t.open_market {
            day.rows.unset_attr(&t.seed.id, "open_market");
            t.open_market = false;
        }
    }
}

/// September and October: a few teachers resign.
pub fn resignations(
    day: &mut Day,
    state: &mut State<'_>,
    ids: &mut EventIds,
    ctx: &Ctx<'_>,
    rng: &mut Streams,
) {
    let resignations = &ctx.calendar.resignations;
    if !resignations.window.contains(day.date) {
        return;
    }
    for t in 0..state.teachers.len() {
        if state.teachers[t].is_employed() && rng.feed.chance_pct(resignations.pct_per_day) {
            day.exit(state, ids, t, "teacher", "left");
        }
    }
}

/// A posting whose last day was yesterday closes with its seats unfilled.
pub fn closings(day: &mut Day, state: &mut State<'_>, ids: &mut EventIds) {
    for p in 0..state.postings.len() {
        let posting = &state.postings[p];
        if !posting.is_open() || posting.vacancy.posting_end + Days::new(1) != day.date {
            continue;
        }
        let (vacancy, open) = (posting.vacancy.id.clone(), posting.open);
        let school = state.school_of(p).id.as_str();
        day.event(
            ids,
            Event {
                kind: HistKind::VacancyClose,
                teacher: None,
                school,
                vacancy: Some(&vacancy),
                outcome: Some("withdrawn"),
                payload: Some(json!({ "seats_left": open })),
            },
        );
        state.postings[p].closed = true;
    }
}
