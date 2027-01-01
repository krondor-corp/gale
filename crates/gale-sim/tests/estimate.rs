//! The conditional logit estimator: it matches statsmodels, gets the
//! school side's sequential picks right, and recovers planted preferences.

use gale_sim::estimate::{NewtonOptions, Objective};
use gale_sim::{ChoiceSituation, ConditionalLogit};
use nalgebra::DVector;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use serde_json::Value;

/// Written by `scripts/ref_logit.py` (`make ref-fixtures`) with statsmodels.
const REFERENCE: &str = include_str!("fixtures/ref_logit.json");

fn floats(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

fn assert_close(what: &str, ours: &[f64], theirs: &[f64]) {
    assert_eq!(ours.len(), theirs.len(), "{what}");
    for (a, b) in ours.iter().zip(theirs) {
        assert!((a - b).abs() < 1e-6, "{what}: ours {a}, statsmodels {b}");
    }
}

// --- The statsmodels reference ------------------------------------------

#[test]
fn eighty_teachers_moving_or_staying_fit_the_same_as_statsmodels_to_1e_6() {
    let reference: Value = serde_json::from_str(REFERENCE).unwrap();
    let situations = reference["situations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let options: Vec<Vec<f64>> = s["alternatives"]
                .as_array()
                .unwrap()
                .iter()
                .map(floats)
                .collect();
            let chosen = s["chosen"].as_u64().map(|c| c as usize);
            let teacher = s["cluster"].as_u64().unwrap() as u32;
            ChoiceSituation::new(&options, chosen, teacher).unwrap()
        })
        .collect();
    let names = reference["feature_names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_string())
        .collect();
    let choice_set = reference["choice_set"].as_str().unwrap();

    let model = ConditionalLogit::new(names, choice_set, situations).unwrap();
    let estimate = model.fit(&NewtonOptions::default()).unwrap();

    assert!(estimate.converged);
    assert_close(
        "beta",
        estimate.beta_hat.as_slice(),
        &floats(&reference["beta_hat"]),
    );
    assert_close("se", estimate.se().as_slice(), &floats(&reference["se"]));
    assert_close(
        "clustered se",
        estimate.se_cluster().unwrap().as_slice(),
        &floats(&reference["se_cluster"]),
    );
    assert_close(
        "loglik",
        &[estimate.loglik],
        &[reference["loglik"].as_f64().unwrap()],
    );
    assert_eq!(estimate.choice_set, choice_set);
    assert_eq!(
        estimate.feature_names,
        ["distance_km", "same_borough", "hts"]
    );
}

// --- The school side: exploded logit ------------------------------------

#[test]
fn ps_11_hiring_carol_then_alice_for_two_seats_has_the_hand_computed_probability() {
    // P.S. 11 weighs experience (years) at 0.5 and a certificate match at 1.
    // Alice: 4 years, match. Bob: 1 year, no match. Carol: 2 years, match.
    let beta = DVector::from_vec(vec![0.5, 1.0]);
    let applicants = vec![vec![4.0, 1.0], vec![1.0, 0.0], vec![2.0, 1.0]];
    let (alice, bob, carol) = (3.0f64.exp(), 0.5f64.exp(), 2.0f64.exp());
    let leave_empty = 1.0; // the outside option: utility 0

    // Two seats, both filled: Carol first from everyone, then Alice from
    // Alice and Bob.
    let picks = ChoiceSituation::exploded(&applicants, &[2, 0], 2, 11).unwrap();
    let model = ConditionalLogit::new(vec!["years".into(), "cert".into()], "P.S. 11", picks);
    let hand = carol / (leave_empty + alice + bob + carol) * alice / (leave_empty + alice + bob);
    assert!((model.unwrap().value(&beta) - hand.ln()).abs() < 1e-14);

    // Three seats, only Bob hired: Bob first, then nobody from Alice and
    // Carol, and the last seat stays empty.
    let picks = ChoiceSituation::exploded(&applicants, &[1], 3, 11).unwrap();
    let model = ConditionalLogit::new(vec!["years".into(), "cert".into()], "P.S. 11", picks);
    let hand =
        bob / (leave_empty + alice + bob + carol) * leave_empty / (leave_empty + alice + carol);
    assert!((model.unwrap().value(&beta) - hand.ln()).abs() < 1e-14);
}

// --- Recovering planted preferences -------------------------------------

/// Distance (km), same borough, hard-to-staff.
const PLANTED: [f64; 3] = [-0.35, 0.8, -0.5];
const EVENTS: usize = 10_000;
const REPLICATIONS: u64 = 200;

/// `EVENTS` teachers, each facing five vacancies and staying put, choosing
/// the best by `PLANTED` plus Gumbel noise.
fn planted_choices(seed: u64) -> ConditionalLogit {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let gumbel = |rng: &mut ChaCha8Rng| -(-rng.random::<f64>().max(1e-300).ln()).ln();
    let situations = (0..EVENTS)
        .map(|teacher| {
            let options: Vec<Vec<f64>> = (0..5)
                .map(|_| {
                    vec![
                        rng.random_range(0.0..8.0),
                        f64::from(u8::from(rng.random_bool(0.3))),
                        f64::from(u8::from(rng.random_bool(0.4))),
                    ]
                })
                .collect();
            let mut best = (None, gumbel(&mut rng)); // staying put
            for (j, x) in options.iter().enumerate() {
                let u = x.iter().zip(PLANTED).map(|(x, b)| x * b).sum::<f64>() + gumbel(&mut rng);
                if u > best.1 {
                    best = (Some(j), u);
                }
            }
            ChoiceSituation::new(&options, best.0, teacher as u32).unwrap()
        })
        .collect();
    let names = vec!["distance_km".into(), "same_borough".into(), "hts".into()];
    ConditionalLogit::new(names, "five vacancies or stay", situations).unwrap()
}

#[test]
fn two_hundred_replications_of_ten_thousand_moves_cover_and_centre_on_the_planted_beta() {
    let fits: Vec<(DVector<f64>, DVector<f64>)> = (0..REPLICATIONS)
        .into_par_iter()
        .map(|seed| {
            let estimate = planted_choices(seed)
                .fit(&NewtonOptions::default())
                .unwrap();
            assert!(estimate.converged, "seed {seed}");
            (estimate.beta_hat.clone(), estimate.se())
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
            "feature {f}: coverage {coverage}"
        );

        // Bias: the mean estimate is within 2 Monte Carlo standard errors
        // (mean SE / sqrt(reps)) of the truth.
        let mean = fits.iter().map(|(beta, _)| beta[f]).sum::<f64>() / reps;
        let mean_se = fits.iter().map(|(_, se)| se[f]).sum::<f64>() / reps;
        let bias = mean - truth;
        assert!(
            bias.abs() < 2.0 * mean_se / reps.sqrt(),
            "feature {f}: bias {bias}, se {mean_se}"
        );
    }
}
