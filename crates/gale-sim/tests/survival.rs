//! The survival baseline: Kaplan–Meier matches a hand-computed life table,
//! and the discrete-time hazard recovers a planted hazard.

use gale_sim::estimate::NewtonOptions;
use gale_sim::survival::{DiscreteHazard, KaplanMeier, PersonPeriod, INTERCEPT};
use nalgebra::DVector;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;

/// A teacher's years at one school from tenure 0, leaving in the last one
/// when `left`, still there (censored) otherwise.
fn years(teacher: u32, count: u32, left: bool) -> Vec<PersonPeriod> {
    (0..count)
        .map(|tenure| PersonPeriod {
            teacher,
            tenure,
            covariates: vec![],
            left: left && tenure + 1 == count,
        })
        .collect()
}

/// P.S. 11's staff: Alice leaves after three years, Bob after one, Carol is
/// still there after two when the data end, Dan leaves after two.
fn ps_11() -> Vec<PersonPeriod> {
    [
        years(0, 3, true),  // Alice
        years(1, 1, true),  // Bob
        years(2, 2, false), // Carol
        years(3, 2, true),  // Dan
    ]
    .concat()
}

// --- Kaplan–Meier --------------------------------------------------------

#[test]
fn ps_11s_life_table_matches_kaplan_meier_by_hand() {
    let km = KaplanMeier::new(&ps_11()).unwrap();

    // Tenure 0: all four at risk, Bob leaves:     h = 1/4, S = 3/4.
    // Tenure 1: Alice, Carol, Dan; Dan leaves:    h = 1/3, S = 3/4 * 2/3 = 1/2.
    // Tenure 2: Alice alone (Carol censored), she leaves: h = 1, S = 0.
    let table: Vec<_> = km
        .table()
        .iter()
        .map(|r| (r.tenure, r.at_risk, r.left))
        .collect();
    assert_eq!(table, [(0, 4, 1), (1, 3, 1), (2, 1, 1)]);
    for (tenure, hazard, survival) in [(0, 0.25, 0.75), (1, 1.0 / 3.0, 0.5), (2, 1.0, 0.0)] {
        assert!(
            (km.predict(tenure) - hazard).abs() < 1e-15,
            "tenure {tenure}"
        );
        assert!(
            (km.survival(tenure) - survival).abs() < 1e-15,
            "tenure {tenure}"
        );
    }

    // Past the data, the last observed tenure carries on.
    assert_eq!(km.predict(7), 1.0);
    assert_eq!(km.survival(7), 0.0);
}

#[test]
fn a_hazard_with_one_dummy_per_tenure_reproduces_kaplan_meier() {
    // Tenures 0 and 1 only (tenure 2's hazard of 1 has no finite logit).
    let rows: Vec<PersonPeriod> = ps_11()
        .into_iter()
        .filter(|r| r.tenure < 2)
        .map(|r| PersonPeriod {
            covariates: vec![f64::from(u8::from(r.tenure == 1))],
            ..r
        })
        .collect();
    let km = KaplanMeier::new(&rows).unwrap();

    let hazard = DiscreteHazard::new(vec!["tenure_1".into()], "P.S. 11", &rows)
        .unwrap()
        .fit(&NewtonOptions::default())
        .unwrap();

    assert!(hazard.estimate.converged);
    assert_eq!(hazard.estimate.feature_names, [INTERCEPT, "tenure_1"]);
    for row in &rows {
        let p = hazard.predict(&row.covariates).unwrap();
        assert!((p - km.predict(row.tenure)).abs() < 1e-10);
    }
}

// --- Recovering a planted hazard ----------------------------------------

/// Intercept, tenure (years), experience (years), school Economic Need
/// Index, in the Bronx, prior transfers.
const PLANTED: [f64; 6] = [-1.4, -0.15, -0.03, 1.2, 0.3, 0.25];
const TEACHERS: u32 = 4_000;
const SEASONS: u32 = 8;
const REPLICATIONS: u64 = 200;

fn covariate_names() -> Vec<String> {
    [
        "tenure",
        "experience",
        "school_eni",
        "bronx",
        "prior_transfers",
    ]
    .map(String::from)
    .to_vec()
}

/// `TEACHERS` teachers, each followed at one school from tenure 0 for up to
/// `SEASONS` seasons, leaving each season with the `PLANTED` hazard.
fn planted_exits(seed: u64) -> Vec<PersonPeriod> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut rows = Vec::new();
    for teacher in 0..TEACHERS {
        let experience = f64::from(rng.random_range(0..20u8));
        let eni = rng.random_range(0.2..1.0);
        let bronx = f64::from(u8::from(rng.random_bool(0.25)));
        let transfers = f64::from(rng.random_range(0..4u8));
        for tenure in 0..SEASONS {
            let t = f64::from(tenure);
            let covariates = vec![t, experience + t, eni, bronx, transfers];
            let eta = PLANTED[0]
                + covariates
                    .iter()
                    .zip(&PLANTED[1..])
                    .map(|(x, b)| x * b)
                    .sum::<f64>();
            let left = rng.random::<f64>() < 1.0 / (1.0 + (-eta).exp());
            rows.push(PersonPeriod {
                teacher,
                tenure,
                covariates,
                left,
            });
            if left {
                break;
            }
        }
    }
    rows
}

#[test]
fn two_hundred_replications_of_four_thousand_teachers_cover_and_centre_on_the_planted_hazard() {
    let fits: Vec<(DVector<f64>, DVector<f64>)> = (0..REPLICATIONS)
        .into_par_iter()
        .map(|seed| {
            let fit = DiscreteHazard::new(covariate_names(), "planted", &planted_exits(seed))
                .unwrap()
                .fit(&NewtonOptions::default())
                .unwrap();
            assert!(fit.estimate.converged, "seed {seed}");
            (fit.estimate.beta_hat.clone(), fit.estimate.se())
        })
        .collect();

    let reps = REPLICATIONS as f64;
    for (f, &truth) in PLANTED.iter().enumerate() {
        // The 95% interval holds the truth in about 95% of replications.
        let covered = fits
            .iter()
            .filter(|(beta, se)| (beta[f] - truth).abs() <= 1.959_964 * se[f])
            .count() as f64;
        let coverage = covered / reps;
        assert!(
            (0.90..=0.99).contains(&coverage),
            "coefficient {f}: coverage {coverage}"
        );

        // Bias: the mean estimate is within 2 Monte Carlo standard errors
        // (mean SE / sqrt(reps)) of the truth.
        let mean = fits.iter().map(|(beta, _)| beta[f]).sum::<f64>() / reps;
        let mean_se = fits.iter().map(|(_, se)| se[f]).sum::<f64>() / reps;
        let bias = mean - truth;
        assert!(
            bias.abs() < 2.0 * mean_se / reps.sqrt(),
            "coefficient {f}: bias {bias}, se {mean_se}"
        );
    }
}

#[test]
fn both_predictors_score_every_teacher_between_zero_and_one() {
    let rows = planted_exits(7);
    let hazard = DiscreteHazard::new(covariate_names(), "planted", &rows)
        .unwrap()
        .fit(&NewtonOptions::default())
        .unwrap();
    let km = KaplanMeier::new(&rows).unwrap();

    for row in &rows {
        let p = hazard.predict(&row.covariates).unwrap();
        assert!((0.0..=1.0).contains(&p));
        assert!((0.0..=1.0).contains(&km.predict(row.tenure)));
    }
    assert!(hazard.predict(&[1.0]).is_err());
}
