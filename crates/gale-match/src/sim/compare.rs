//! Comparing two saved runs applicant by applicant: `gale sim compare`.
//!
//! Both runs must have kept their draws (`--keep-draws`) and be of the same
//! world, so a teacher or vacancy index means the same participant in
//! both. Draw `d` of one run is compared with draw `d` of the other by the
//! engine's [`diff`] (moved, gained, lost, unchanged); with the same seed
//! the two draws share their taste noise, so what differs comes from the
//! policies alone. Per applicant, the report counts the draws in which it
//! moved, gained or lost a seat; per vacancy, the mean seats filled in each
//! run and the mean arrivals and departures.

use gale_engine::{diff, EmployerId, Instance, Matching};
use gale_semantic::{Embedder, SemanticStore};
use gale_sim::World;
use gale_store::{SimDraw, SimMatching, SimRunId};
use serde::Serialize;

use super::load_world;
use super::store::Stored;
use crate::error::MatchError;
use crate::pin::Pin;

/// One side of a comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComparedRun {
    pub run: SimRunId,
    pub policy: String,
    pub seed: u64,
}

/// Two saved runs compared draw by draw.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SimComparison {
    pub a: ComparedRun,
    pub b: ComparedRun,
    /// Which matching of each draw was compared.
    pub matching: SimMatching,
    /// Draws compared.
    pub draws: u32,
    /// Whether both runs had the same seed, so shared their draws' noise.
    pub same_seed: bool,
    pub teachers: usize,
    pub vacancies: usize,
    /// Mean applicants per draw who moved, gained, lost or kept their seat.
    pub per_draw: DiffTotals,
    /// Applicants whose seat differed in at least one draw, most draws first.
    pub applicants: Vec<ApplicantDiff>,
    /// Vacancies that gained or lost a teacher in at least one draw, largest
    /// change in seats filled first.
    pub vacancy_changes: Vec<VacancyDiff>,
}

/// Means over draws of the engine diff's counts.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct DiffTotals {
    pub moved: f64,
    pub gained: f64,
    pub lost: f64,
    pub unchanged: f64,
}

/// One applicant's differences: in how many draws it moved, gained or lost
/// a seat, how often it was placed in each run, and where it usually was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApplicantDiff {
    pub applicant: String,
    pub moved: u32,
    pub gained: u32,
    pub lost: u32,
    pub placed_a: u32,
    pub placed_b: u32,
    /// Its most frequent vacancy in run a (ties to the first listed).
    pub usual_a: Option<String>,
    pub usual_b: Option<String>,
}

/// One vacancy's differences, as means over draws.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VacancyDiff {
    pub vacancy: String,
    pub hard_to_staff: bool,
    pub seats: u32,
    pub filled_a: f64,
    pub filled_b: f64,
    /// Teachers at it in run b who were not in run a.
    pub arrivals: f64,
    /// Teachers at it in run a who are not in run b.
    pub departures: f64,
}

/// Compare saved runs `a` and `b` on their kept draws of `matching`. The
/// world is re-read from `a`'s pin to name participants, and must still
/// hash as both runs stored it.
pub fn compare_sims(
    store: &SemanticStore,
    embedder: &dyn Embedder,
    a: SimRunId,
    b: SimRunId,
    matching: SimMatching,
) -> Result<SimComparison, MatchError> {
    let (ra, rb) = (Stored::load(store, a)?, Stored::load(store, b)?);
    if ra.run.world_hash != rb.run.world_hash {
        return Err(MatchError::SimCompareWorlds { a, b });
    }
    let pin = Pin {
        revision: ra.run.as_of_revision,
        valid_ts: ra.run.as_of,
    };
    let (world, _) = load_world(store, embedder, &pin, &ra.policy, None)?;
    let world_hash = gale_sim::world_hash(&world);
    if world_hash != ra.run.world_hash {
        return Err(MatchError::SimWorldChanged {
            run: a,
            stored: ra.run.world_hash.clone(),
            now: world_hash,
        });
    }
    let (da, db) = (
        kept(store, a, matching, &world)?,
        kept(store, b, matching, &world)?,
    );
    let draws_of = |d: &[(u32, Matching)]| d.iter().map(|(n, _)| *n).collect::<Vec<_>>();
    if draws_of(&da) != draws_of(&db) {
        return Err(MatchError::SimCompareDraws { a, b });
    }

    let (n, m) = (world.teachers.len(), world.schools.len());
    let mut totals = DiffTotals::default();
    let mut by_teacher = vec![Tally::default(); n];
    let mut by_vacancy = vec![Flow::default(); m];
    for ((_, before), (_, after)) in da.iter().zip(&db) {
        let d = diff(before, after)?;
        totals.moved += d.moved.len() as f64;
        totals.gained += d.gained.len() as f64;
        totals.lost += d.lost.len() as f64;
        totals.unchanged += d.unchanged as f64;
        for mv in &d.moved {
            by_teacher[mv.applicant.index()].moved += 1;
            by_vacancy[mv.from.index()].departures += 1;
            by_vacancy[mv.to.index()].arrivals += 1;
        }
        for g in &d.gained {
            by_teacher[g.applicant.index()].gained += 1;
            by_vacancy[g.employer.index()].arrivals += 1;
        }
        for l in &d.lost {
            by_teacher[l.applicant.index()].lost += 1;
            by_vacancy[l.employer.index()].departures += 1;
        }
        for (i, (x, y)) in before
            .applicant_assignments()
            .iter()
            .zip(after.applicant_assignments())
            .enumerate()
        {
            let t = &mut by_teacher[i];
            for (assigned, at, filled) in [(x, &mut t.at_a, true), (y, &mut t.at_b, false)] {
                if let Some(j) = assigned {
                    at.push(j.index());
                    let v = &mut by_vacancy[j.index()];
                    if filled {
                        v.filled_a += 1;
                    } else {
                        v.filled_b += 1;
                    }
                }
            }
        }
    }

    let draws = da.len() as u32;
    let per = |x: f64| x / f64::from(draws);
    let per_draw = DiffTotals {
        moved: per(totals.moved),
        gained: per(totals.gained),
        lost: per(totals.lost),
        unchanged: per(totals.unchanged),
    };
    let name = |j: usize| world.schools[j].clone();
    let mut applicants: Vec<ApplicantDiff> = by_teacher
        .into_iter()
        .enumerate()
        .filter(|(_, t)| t.moved + t.gained + t.lost > 0)
        .map(|(i, t)| ApplicantDiff {
            applicant: world.teachers[i].clone(),
            moved: t.moved,
            gained: t.gained,
            lost: t.lost,
            placed_a: t.at_a.len() as u32,
            placed_b: t.at_b.len() as u32,
            usual_a: mode(&t.at_a).map(name),
            usual_b: mode(&t.at_b).map(name),
        })
        .collect();
    applicants.sort_by(|x, y| {
        let changed = |d: &ApplicantDiff| d.moved + d.gained + d.lost;
        changed(y)
            .cmp(&changed(x))
            .then_with(|| x.applicant.cmp(&y.applicant))
    });
    let mut vacancy_changes: Vec<VacancyDiff> = by_vacancy
        .into_iter()
        .enumerate()
        .filter(|(_, v)| v.arrivals + v.departures > 0)
        .map(|(j, v)| VacancyDiff {
            vacancy: name(j),
            hard_to_staff: world.is_hard_to_staff(j),
            seats: world.seats[j],
            filled_a: per(f64::from(v.filled_a)),
            filled_b: per(f64::from(v.filled_b)),
            arrivals: per(f64::from(v.arrivals)),
            departures: per(f64::from(v.departures)),
        })
        .collect();
    vacancy_changes.sort_by(|x, y| {
        let change = |v: &VacancyDiff| (v.filled_b - v.filled_a).abs();
        change(y)
            .total_cmp(&change(x))
            .then_with(|| (y.arrivals + y.departures).total_cmp(&(x.arrivals + x.departures)))
            .then_with(|| x.vacancy.cmp(&y.vacancy))
    });

    let side = |s: &Stored| ComparedRun {
        run: s.run.id,
        policy: s.policy.name().to_string(),
        seed: s.run.seed,
    };
    Ok(SimComparison {
        a: side(&ra),
        b: side(&rb),
        matching,
        draws,
        same_seed: ra.run.seed == rb.run.seed,
        teachers: n,
        vacancies: m,
        per_draw,
        applicants,
        vacancy_changes,
    })
}

/// One teacher's counts over draws, and where it was in each run.
#[derive(Debug, Clone, Default)]
struct Tally {
    moved: u32,
    gained: u32,
    lost: u32,
    at_a: Vec<usize>,
    at_b: Vec<usize>,
}

/// One vacancy's counts over draws.
#[derive(Debug, Clone, Copy, Default)]
struct Flow {
    filled_a: u32,
    filled_b: u32,
    arrivals: u32,
    departures: u32,
}

/// Run `id`'s kept draws of `matching`, in draw order, as matchings of
/// `world`; an error if it kept none.
fn kept(
    store: &SemanticStore,
    id: SimRunId,
    matching: SimMatching,
    world: &World,
) -> Result<Vec<(u32, Matching)>, MatchError> {
    let instance = Instance {
        applicants: world.teachers.len(),
        employers: world.schools.len(),
        applicant_prefs: vec![Vec::new(); world.teachers.len()],
        employer_prefs: vec![Vec::new(); world.schools.len()],
        capacity: world.seats.clone(),
    };
    let draws: Vec<(u32, Matching)> = SimDraw::list_for_run(id, store.db())?
        .into_iter()
        .filter(|d| d.matching == matching)
        .map(|d| {
            if d.assignments.len() != 4 * world.teachers.len() {
                return Err(MatchError::Corrupt(format!(
                    "sim run {id} draw {}: {} bytes of assignments for {} teachers",
                    d.draw,
                    d.assignments.len(),
                    world.teachers.len()
                )));
            }
            let assignments = d
                .assignments
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&c| match u32::from_le_bytes(c) {
                    u32::MAX => None,
                    j => Some(EmployerId::new(j)),
                })
                .collect();
            Ok((d.draw, Matching::from_assignments(&instance, assignments)?))
        })
        .collect::<Result<_, MatchError>>()?;
    if draws.is_empty() {
        return Err(MatchError::SimNoKeptDraws { run: id, matching });
    }
    Ok(draws)
}

/// The most frequent value, ties to the smallest.
fn mode(values: &[usize]) -> Option<usize> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted
        .chunk_by(|x, y| x == y)
        .max_by(|x, y| x.len().cmp(&y.len()).then_with(|| y[0].cmp(&x[0])))
        .map(|run| run[0])
}
