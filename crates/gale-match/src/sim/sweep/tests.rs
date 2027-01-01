//! Sweeps on the Brooklyn fixture (see `crate::fixtures`).

use gale_semantic::HashEmbedder;
use gale_sim::Axis;
use gale_store::{SimResult, SimRun, SimRunKind};

use super::*;
use crate::fixtures;
use crate::sim::{show_saved, show_sim, SavedSim};

fn axis(spec: &str) -> Axis {
    spec.parse().unwrap()
}

/// `hts_bonus` 0, 1, 2 over the default policy, 10 draws, seed 7, saved.
fn bonus_sweep() -> SweepRequest {
    SweepRequest {
        as_of: AsOf::Latest,
        policy: SimPolicyFile::from_toml("name = \"default\"\n").unwrap(),
        grid: Grid::new(vec![axis("hts_bonus=0:2:1")]).unwrap(),
        seed: 7,
        draws: 10,
        jobs: 1,
        welfare_max: false,
        welfare_weights: WelfareWeights::default(),
        save: true,
    }
}

fn sweep(store: &mut SemanticStore, request: &SweepRequest) -> SweepReport {
    run_sweep(store, &HashEmbedder::default(), request, fixtures::june(2))
        .unwrap()
        .report
}

#[test]
fn a_saved_sweep_is_one_run_of_kind_sweep_and_shows_back_exactly() {
    let mut store = fixtures::store();

    let report = sweep(&mut store, &bonus_sweep());
    let id = report.run.expect("the sweep was saved");

    // One point per bonus, in order, each with its own knobs.
    assert_eq!(report.points.len(), 3);
    let bonuses: Vec<&Level> = report
        .points
        .iter()
        .map(|p| &p.params["hts_bonus"])
        .collect();
    assert_eq!(
        bonuses,
        [
            &Level::Number(0.0),
            &Level::Number(1.0),
            &Level::Number(2.0)
        ]
    );
    assert_ne!(report.points[0].policy_id, report.points[1].policy_id);
    assert!(report
        .points
        .iter()
        .all(|p| p.summary.welfare_max.is_none()));
    assert_eq!((report.teachers, report.vacancies, report.seats), (4, 3, 4));

    // Stored as a sweep with its parameters, one group of rows per point.
    let run = SimRun::get(id, store.db()).unwrap().unwrap();
    assert_eq!(run.kind, SimRunKind::Sweep);
    assert_eq!(run.params["params"][0]["spec"], "hts_bonus=0:2:1");
    let rows = SimResult::list_for_run(id, store.db()).unwrap();
    // Two matchings × seven metrics × three points.
    assert_eq!(rows.len(), 42);
    assert_eq!(rows[0].grp.as_deref(), Some("hts_bonus=0.0"));

    assert_eq!(
        show_saved(&store, id).unwrap(),
        SavedSim::Sweep(Box::new(report))
    );
    // A sweep is not a run: `show_sim` refuses it by kind.
    assert!(matches!(
        show_sim(&store, id),
        Err(MatchError::SimRunKind { .. })
    ));
}

#[test]
fn a_two_parameter_grid_has_a_point_and_a_csv_row_per_combination() {
    let mut store = fixtures::store();
    let request = SweepRequest {
        grid: Grid::new(vec![
            axis("hts_bonus=0:1:1"),
            axis("excessed_priority=none,first"),
        ])
        .unwrap(),
        welfare_max: true,
        ..bonus_sweep()
    };

    let report = sweep(&mut store, &request);

    assert_eq!(report.points.len(), 4);
    let csv = report.csv();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 1 + 4);
    let header: Vec<&str> = lines[0].split(',').collect();
    assert_eq!(
        header[..4],
        [
            "hts_bonus",
            "excessed_priority",
            "applicant_opt.placed_pct",
            "applicant_opt.placed_pct.lo"
        ]
    );
    // Two parameters, then three matchings × seven metrics × mean, lo, hi.
    assert_eq!(header.len(), 2 + 3 * 7 * 3);
    assert!(header.contains(&"welfare_max.welfare_normalized.hi"));
    let firsts: Vec<String> = lines[1..]
        .iter()
        .map(|l| l.split(',').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(firsts, ["0.0 none", "0.0 first", "1.0 none", "1.0 first"]);
    assert!(lines[1..]
        .iter()
        .all(|l| l.split(',').count() == header.len()));

    // It shows back, point by point, from its stored groups.
    let shown = show_saved(&store, report.run.unwrap()).unwrap();
    assert_eq!(shown, SavedSim::Sweep(Box::new(report)));
}

#[test]
fn an_unsaved_sweep_stores_nothing() {
    let mut store = fixtures::store();
    let report = sweep(
        &mut store,
        &SweepRequest {
            save: false,
            ..bonus_sweep()
        },
    );

    assert_eq!(report.run, None);
    assert!(SimRun::list(store.db()).unwrap().is_empty());
}
