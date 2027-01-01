//! Per-applicant rows: the assignments table and the diffs of who moved.

use gale_engine::{ApplicantId, EmployerId, Instance, MatchingDiff};

use super::super::model::Applicant;
use super::super::world::World;
use super::aggregate::position;
use super::{AssignmentRow, DiffEntry, Placement, Run};

fn placement(world: &World, instance: &Instance, id: ApplicantId, emp: EmployerId) -> Placement {
    let vac = &world.vacancies[emp.index()];
    let school = &world.schools[vac.school];
    Placement {
        vacancy_id: vac.id.clone(),
        school_dbn: school.dbn.clone(),
        school_name: school.name.clone(),
        borough: school.borough.label().to_string(),
        license_area: vac.seat.label().to_string(),
        hard_to_staff: school.hard_to_staff,
        applicant_rank: position(&instance.applicant_prefs[id.index()], emp),
        school_rank: position(&instance.employer_prefs[emp.index()], id),
    }
}

fn entry(app: &Applicant, kind: &str, from: Option<Placement>, to: Option<Placement>) -> DiffEntry {
    DiffEntry {
        applicant_id: app.id.clone(),
        status: app.status.label().to_string(),
        home_borough: app.home.label().to_string(),
        kind: kind.to_string(),
        from,
        to,
    }
}

/// Rows for a diff from `before` to `after`, ranks read from each side's own
/// instance (a policy change re-scores preferences).
pub(super) fn diff_entries(
    world: &World,
    before: &Instance,
    after: &Instance,
    delta: &MatchingDiff,
) -> Vec<DiffEntry> {
    let app = |id: ApplicantId| &world.applicants[id.index()];
    let moved = delta.moved.iter().map(|m| {
        entry(
            app(m.applicant),
            "moved",
            Some(placement(world, before, m.applicant, m.from)),
            Some(placement(world, after, m.applicant, m.to)),
        )
    });
    let gained = delta.gained.iter().map(|g| {
        let to = placement(world, after, g.applicant, g.employer);
        entry(app(g.applicant), "gained", None, Some(to))
    });
    let lost = delta.lost.iter().map(|l| {
        let from = placement(world, before, l.applicant, l.employer);
        entry(app(l.applicant), "lost", Some(from), None)
    });
    moved.chain(gained).chain(lost).collect()
}

pub(super) fn assignments(run: &Run<'_>) -> Vec<AssignmentRow> {
    let world = run.world;
    world
        .applicants
        .iter()
        .enumerate()
        .map(|(ai, app)| {
            let id = ApplicantId::new(ai as u32);
            let assigned = run.primary.employer_of(id);
            AssignmentRow {
                applicant_id: app.id.clone(),
                status: app.status.label().to_string(),
                home_borough: app.home.label().to_string(),
                certs: app.certs.iter().map(|c| c.label().to_string()).collect(),
                bilingual: app.bilingual_ext,
                years: app.years,
                cleared: app.cleared,
                cert_valid: app.cert_valid,
                list_len: run.instance.applicant_prefs[ai].len(),
                placement: assigned.map(|emp| placement(world, run.instance, id, emp)),
                other_side_differs: assigned != run.other.employer_of(id),
            }
        })
        .collect()
}
