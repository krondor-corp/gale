//! `gale sim sweep` and `gale sim compare` on generated data: a seeded mock
//! NYC world reproduces the prototype's hard-to-staff curve
//! (`docs/sim/README.md`), and the planted `excessed-priority` scenario
//! gives its known answer when two saved runs are compared.

use std::io::Cursor;

use chrono::{NaiveDate, TimeZone, Utc};
use gale_doe::DoeSchema;
use gale_match::{compare_sims, run_sim, run_sweep, AsOf, SimPolicyFile, SimRequest, SweepRequest};
use gale_seed::scenarios::scenario;
use gale_seed::{Dist, Rendered, SeedConfig, APPLICANTS_FILE, SCHOOLS_FILE, VACANCIES_FILE};
use gale_semantic::{HashEmbedder, SemanticStore};
use gale_sim::{Grid, MetricsSummary, WelfareWeights};
use gale_store::{ingest_reader, ingest_reader_with_validator, IngestOptions, SimMatching};

fn policy(text: &str) -> SimPolicyFile {
    SimPolicyFile::from_toml(text).unwrap()
}

// ---------------------------------------------------------------------------
// The prototype's HTS curve on a mock world
// ---------------------------------------------------------------------------

/// A `gale seed world --seed 42 --applicants 300` world, ingested June 1.
fn seeded_store() -> SemanticStore {
    let config = SeedConfig {
        seed: 42,
        applicants: 300,
        schools: None,
        asof: NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(),
    };
    let world = gale_seed::generate(&config).unwrap();
    let rendered = Rendered::new(&world, Dist::vendored()).unwrap();
    let mut store = SemanticStore::open_in_memory().unwrap();
    let at = Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap();
    for file in [SCHOOLS_FILE, VACANCIES_FILE, APPLICANTS_FILE] {
        let opts = IngestOptions::new("gale-seed", at);
        ingest_reader(store.db_mut(), Cursor::new(&rendered.files[file]), &opts).unwrap();
    }
    store
}

#[test]
fn raising_the_hts_bonus_fills_hard_to_staff_seats_at_other_schools_expense_placing_about_as_many()
{
    // The issue's sweep: hts_bonus from 0 to 4 in steps of 0.5, every point
    // on the same 20 draws (seed 7), over the DOE default policy.
    let mut store = seeded_store();
    let request = SweepRequest {
        as_of: AsOf::Latest,
        policy: policy("name = \"default\"\n"),
        grid: Grid::new(vec!["hts_bonus=0:4:0.5".parse().unwrap()]).unwrap(),
        seed: 7,
        draws: 20,
        jobs: 0,
        welfare_max: false,
        welfare_weights: WelfareWeights::default(),
        save: true,
    };
    let now = Utc.with_ymd_and_hms(2026, 6, 2, 9, 0, 0).unwrap();

    let report = run_sweep(&mut store, &HashEmbedder::default(), &request, now)
        .unwrap()
        .report;
    assert_eq!(report.points.len(), 9);

    for (side, of) in [
        (
            "applicant-proposing",
            (|p| &p.applicant_opt) as fn(&gale_sim::ComparisonSummary) -> &MetricsSummary,
        ),
        ("school-proposing", |p| &p.school_opt),
    ] {
        let curve = |metric: fn(&MetricsSummary) -> f64| -> Vec<f64> {
            report
                .points
                .iter()
                .map(|p| metric(of(&p.summary)))
                .collect()
        };
        let hts = curve(|m| m.hts_fill_pct.mean);
        let other = curve(|m| m.other_fill_pct.mean);
        let placed = curve(|m| m.placed_pct.mean);

        // Hard-to-staff fill never falls as the bonus grows, other schools'
        // fill never rises: common draws leave only the policy to differ.
        assert!(
            hts.windows(2).all(|w| w[1] >= w[0]),
            "{side}: HTS fill {hts:?}"
        );
        assert!(
            other.windows(2).all(|w| w[1] <= w[0]),
            "{side}: other fill {other:?}"
        );
        // The shape: a clear rise and a clear fall from 0 to 4 …
        assert!(hts[8] - hts[0] > 10.0, "{side}: HTS fill {hts:?}");
        assert!(other[0] - other[8] > 5.0, "{side}: other fill {other:?}");
        // … while total placements barely move: the bonus redistributes.
        let (lo, hi) = placed
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        assert!(hi - lo < 2.0, "{side}: placed {placed:?}");
    }
}

// ---------------------------------------------------------------------------
// The planted excessed-priority scenario, compared
// ---------------------------------------------------------------------------

#[test]
fn comparing_excessed_priority_none_with_first_moves_the_seat_from_bob_to_alice_in_every_draw() {
    // GALE-9's `excessed-priority`: excessed Alice and higher-scoring Bob
    // want P.S. 11's one math seat. Without priority Bob wins it on score;
    // with the DOE's "first" Alice does, as `expect.json` says. No taste
    // noise, so the answer is the same in every draw.
    let planted = scenario("excessed-priority").unwrap();
    let expect = planted.expect().unwrap();
    let mut store = SemanticStore::open_in_memory().unwrap();
    ingest_reader_with_validator(
        store.db_mut(),
        Cursor::new(planted.rows()),
        &IngestOptions::new("scenario", expect.as_of),
        &DoeSchema,
    )
    .unwrap();
    let saved = |store: &mut SemanticStore, priority: &str| {
        let text = format!(
            "name = \"{priority}\"\n[school]\nexcessed_priority = \"{priority}\"\n\
             [sim]\ntaste_noise = 0.0\n"
        );
        let request = SimRequest {
            as_of: AsOf::Timestamp(expect.as_of),
            policy: policy(&text),
            baseline: None,
            seed: 7,
            draws: 5,
            jobs: 1,
            welfare_weights: WelfareWeights::default(),
            keep_draws: true,
            save: true,
        };
        run_sim(store, &HashEmbedder::default(), &request, expect.as_of)
            .unwrap()
            .report
            .run
            .unwrap()
    };
    let none = saved(&mut store, "none");
    let first = saved(&mut store, "first");

    let c = compare_sims(
        &store,
        &HashEmbedder::default(),
        none,
        first,
        SimMatching::ApplicantOpt,
    )
    .unwrap();

    assert_eq!((c.draws, c.same_seed), (5, true));
    // Alice gains the seat and Bob loses it, in all five draws.
    let who = |id: &str| c.applicants.iter().find(|a| a.applicant == id).unwrap();
    let (alice, bob) = (who("app:alice"), who("app:bob"));
    assert_eq!((alice.gained, alice.placed_a, alice.placed_b), (5, 0, 5));
    assert_eq!((bob.lost, bob.placed_a, bob.placed_b), (5, 5, 0));
    // Under "first" she holds the seat `expect.json` plants for her.
    let (applicant, vacancy) = expect.matched.iter().next().unwrap();
    assert_eq!(applicant, "app:alice");
    assert_eq!(alice.usual_b.as_deref(), Some(vacancy.as_str()));
    assert_eq!(bob.usual_a.as_deref(), Some(vacancy.as_str()));
    assert_eq!(c.per_draw.gained, 1.0);
    assert_eq!(c.per_draw.lost, 1.0);
    // The seat stays filled: one arrival and one departure per draw.
    let seat = &c.vacancy_changes[0];
    assert_eq!(seat.vacancy, "vac:15K011:001");
    assert_eq!((seat.filled_a, seat.filled_b), (1.0, 1.0));
    assert_eq!((seat.arrivals, seat.departures), (1.0, 1.0));
}
