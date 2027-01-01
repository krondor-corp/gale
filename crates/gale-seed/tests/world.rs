//! End-to-end stories for `gale-seed`: determinism, distributions, shortage
//! areas, DOE validation and ingest, and the planted truth.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use chrono::{NaiveDate, Utc};
use gale_doe::DoeSchema;
use gale_seed::features;
use gale_seed::{
    generate, CertArea, CertType, Dist, Lang, Rendered, SeedConfig, Status, Truth, World,
    MANIFEST_FILE, TRUTH_FILE,
};
use gale_store::{ingest_reader_with_validator, Database, IngestOptions};
use sha2::{Digest, Sha256};

/// SHA-256 over every file (name, NUL, bytes, NUL) of the seed-1, 50-applicant
/// world. Update it only when a change to the generator, its data or
/// `dist.toml` is meant to change the world.
const SEED_1_50_APPLICANTS_SHA256: &str =
    "058c2a9de9aba42153fbc7cebb405467dadb9ab5e5f06669425d468b1a784b50";

fn asof() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 6, 1).unwrap()
}

fn config(seed: u64, applicants: usize) -> SeedConfig {
    SeedConfig {
        seed,
        applicants,
        schools: None,
        asof: asof(),
    }
}

fn render(config: &SeedConfig) -> Rendered {
    let world = generate(config).unwrap();
    Rendered::new(&world, Dist::vendored()).unwrap()
}

fn digest(rendered: &Rendered) -> String {
    let mut h = Sha256::new();
    for (name, body) in &rendered.files {
        h.update(name.as_bytes());
        h.update([0]);
        h.update(body.as_bytes());
        h.update([0]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The 10,000-applicant world, generated once for every test that needs it.
fn big_world() -> &'static (World, Rendered) {
    static BIG: OnceLock<(World, Rendered)> = OnceLock::new();
    BIG.get_or_init(|| {
        let world = generate(&config(1, 10_000)).unwrap();
        let rendered = Rendered::new(&world, Dist::vendored()).unwrap();
        (world, rendered)
    })
}

/// Percent share of each key among `items`.
fn shares<K: Ord>(items: impl Iterator<Item = K>) -> BTreeMap<K, f64> {
    let mut counts = BTreeMap::new();
    let mut total = 0usize;
    for k in items {
        *counts.entry(k).or_insert(0usize) += 1;
        total += 1;
    }
    counts
        .into_iter()
        .map(|(k, n)| (k, n as f64 * 100.0 / total as f64))
        .collect()
}

fn assert_within_two_points<K: Ord + Copy + std::fmt::Debug>(
    what: &str,
    weights: &BTreeMap<K, f64>,
    observed: &BTreeMap<K, f64>,
) {
    let total: f64 = weights.values().sum();
    for (k, w) in weights {
        let want = w * 100.0 / total;
        let got = observed.get(k).copied().unwrap_or(0.0);
        assert!(
            (got - want).abs() <= 2.0,
            "{what} {k:?}: {got:.2}% vs {want:.2}% in dist.toml"
        );
    }
}

// ---------------------------------------------------------------------------
// Determinism
// ---------------------------------------------------------------------------

#[test]
fn seed_1_with_50_applicants_gives_the_same_bytes_every_time() {
    let first = render(&config(1, 50));
    let second = render(&config(1, 50));
    assert_eq!(first.files, second.files);
    assert_eq!(digest(&first), SEED_1_50_APPLICANTS_SHA256);
}

#[test]
fn a_different_seed_gives_a_different_world() {
    assert_ne!(
        digest(&render(&config(1, 50))),
        digest(&render(&config(2, 50)))
    );
}

#[test]
fn ids_are_sequential_and_dates_derive_from_asof() {
    let world = generate(&config(1, 50)).unwrap();
    let ids: Vec<&str> = world.applicants.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids[0], "app:00001");
    assert_eq!(ids[49], "app:00050");
    assert!(world.vacancies.iter().all(|v| v
        .id
        .starts_with(&format!("vac:{}:", world.schools[v.school].school.dbn))));

    // Moving --asof a year later moves every posting window a year later.
    let later = generate(&SeedConfig {
        asof: NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
        ..config(1, 50)
    })
    .unwrap();
    let shift = later.vacancies[0].posting_start - world.vacancies[0].posting_start;
    assert_eq!(shift.num_days(), 365);
}

// ---------------------------------------------------------------------------
// Ten thousand applicants: distributions, shortages, validation, ingest
// ---------------------------------------------------------------------------

#[test]
fn at_ten_thousand_applicants_category_shares_are_within_two_points_of_dist_toml() {
    let (world, _) = big_world();
    let dist = Dist::vendored();
    let apps = &world.applicants;

    let area = shares(apps.iter().map(|a| a.primary().area));
    assert_within_two_points("certificate area", &dist.applicant.cert_area, &area);

    let cert_type = shares(apps.iter().map(|a| a.primary().cert_type));
    assert_within_two_points("certificate type", &dist.applicant.cert_type, &cert_type);

    let status = shares(apps.iter().map(|a| a.status));
    assert_within_two_points("status", &dist.applicant.status, &status);

    // Languages are percent of all applicants; the rest speak English only.
    let language = shares(apps.iter().map(|a| a.language));
    for (lang, pct) in &dist.applicant.language {
        let got = language.get(&Some(*lang)).copied().unwrap_or(0.0);
        assert!((got - pct).abs() <= 2.0, "language {lang:?}: {got:.2}%");
    }

    // 6% of Initial certificates have expired.
    let initial = apps
        .iter()
        .map(|a| a.primary())
        .filter(|c| c.cert_type == CertType::Initial);
    let expired = shares(initial.map(|c| c.is_expired(asof())));
    let want = dist.applicant.certs.initial_expired_pct;
    assert!(
        (expired[&true] - want).abs() <= 2.0,
        "expired {}",
        expired[&true]
    );

    // Only applicants with a language hold the bilingual extension.
    assert!(apps
        .iter()
        .all(|a| a.bilingual_ext.is_none() || a.language.is_some()));

    // Seniority of experienced applicants has a median of about six years.
    let mut years: Vec<u32> = apps
        .iter()
        .filter(|a| a.status != Status::NewHire)
        .map(|a| a.seniority)
        .collect();
    years.sort();
    let median = years[years.len() / 2];
    assert!((5..=7).contains(&median), "median seniority {median}");
    assert!(years.iter().all(|&y| (1..=30).contains(&y)));

    // About 0.8 seats per applicant.
    let seats: u64 = world.vacancies.iter().map(|v| u64::from(v.seats)).sum();
    let per = seats as f64 / apps.len() as f64;
    assert!((0.8..0.81).contains(&per), "{per} seats per applicant");
}

#[test]
fn at_ten_thousand_applicants_demand_exceeds_supply_in_swd_bilingual_and_stem() {
    let (world, _) = big_world();
    let supply = |holds: &dyn Fn(&gale_seed::SeedApplicant) -> bool| {
        world.applicants.iter().filter(|a| holds(a)).count() as u64
    };
    let demand = |needs: &dyn Fn(&gale_seed::SeedVacancy) -> bool| -> u64 {
        world
            .vacancies
            .iter()
            .filter(|v| needs(v))
            .map(|v| u64::from(v.seats))
            .sum()
    };

    let swd = (
        supply(&|a| a.certs.iter().any(|c| c.area == CertArea::Swd)),
        demand(&|v| v.area == CertArea::Swd),
    );
    let stem = (
        supply(&|a| a.certs.iter().any(|c| c.area.is_stem())),
        demand(&|v| v.area.is_stem()),
    );
    let bilingual = (
        supply(&|a| a.bilingual_ext.is_some()),
        demand(&|v| v.bilingual.is_some()),
    );
    for (name, (have, want)) in [("SWD", swd), ("STEM", stem), ("bilingual", bilingual)] {
        assert!(want > have, "{name}: {want} seats for {have} applicants");
    }

    // Elementary common branch is the surplus area.
    let childhood = (
        supply(&|a| a.primary().area == CertArea::Childhood),
        demand(&|v| v.area == CertArea::Childhood),
    );
    assert!(childhood.0 > childhood.1);
}

#[test]
fn every_vacancy_fits_its_school_and_ict_classes_take_content_or_swd_co_teachers() {
    let (world, _) = big_world();
    let mut ict_content = 0;
    let mut ict_swd = 0;
    for v in &world.vacancies {
        let band = world.schools[v.school].school.band;
        assert!(
            gale_seed_levels(band).contains(&v.level),
            "{} posts {:?} at a {band} school",
            v.id,
            v.level
        );
        if v.setting == gale_doe::InstructionalSetting::Ict {
            if v.area == CertArea::Swd {
                ict_swd += 1;
            } else {
                ict_content += 1;
            }
        }
        if let Some(lang) = v.bilingual {
            assert!(matches!(lang, Lang::Es | Lang::Zh));
        }
    }
    assert!(ict_content > 0 && ict_swd >= ict_content);
    assert!(world.vacancies.iter().any(|v| v.bilingual.is_some()));
}

fn gale_seed_levels(band: gale_doe::data::SchoolBand) -> Vec<gale_seed::Level> {
    use gale_doe::data::SchoolBand as B;
    use gale_seed::Level as L;
    match band {
        B::Elementary => vec![L::Elementary],
        B::Middle => vec![L::Middle],
        B::High => vec![L::High],
        B::K8 => vec![L::Elementary, L::Middle],
        B::Grades6To12 => vec![L::Middle, L::High],
        B::K12 => vec![L::Elementary, L::Middle, L::High],
    }
}

#[test]
fn at_ten_thousand_applicants_every_file_goes_straight_into_gale_ingest() {
    let (world, rendered) = big_world();
    let dir = tempfile::tempdir().unwrap();
    let mut db = Database::open(&dir.path().join("gale.db")).unwrap();
    let opts = IngestOptions::new("test", Utc::now());

    // Applicants first: each file declares every node it references.
    let mut applicant_nodes = 0;
    for name in ["applicants.jsonl", "schools.jsonl", "vacancies.jsonl"] {
        let report = ingest_reader_with_validator(
            &mut db,
            rendered.files[name].as_bytes(),
            &opts,
            &DoeSchema,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(report.changed);
        if name == "applicants.jsonl" {
            applicant_nodes = report.nodes_created;
        }
    }
    assert!(applicant_nodes > world.applicants.len());

    // Ingesting the same files again changes nothing.
    let again = ingest_reader_with_validator(
        &mut db,
        rendered.files["applicants.jsonl"].as_bytes(),
        &opts,
        &DoeSchema,
    )
    .unwrap();
    assert!(!again.changed);
}

// ---------------------------------------------------------------------------
// Truth
// ---------------------------------------------------------------------------

#[test]
fn truth_json_is_written_listed_in_the_manifest_and_identical_across_runs() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    render(&config(1, 50)).write_to(first.path()).unwrap();
    render(&config(1, 50)).write_to(second.path()).unwrap();

    let a = std::fs::read(first.path().join(TRUTH_FILE)).unwrap();
    let b = std::fs::read(second.path().join(TRUTH_FILE)).unwrap();
    assert_eq!(a, b);

    // It has exactly the suggested shape (unknown fields are rejected).
    let truth: Truth = serde_json::from_slice(&a).unwrap();
    assert_eq!(truth.version, 1);
    assert_eq!(truth.seed, 1);
    assert_eq!(truth.noise, "gumbel");
    assert_eq!(truth.scale, 1.0);
    assert_eq!(truth.outside_option, 0.0);
    let raw: serde_json::Value = serde_json::from_slice(&a).unwrap();
    let keys: Vec<&str> = raw
        .as_object()
        .unwrap()
        .keys()
        .map(|k| k.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "noise",
            "outside_option",
            "scale",
            "school",
            "seed",
            "teacher",
            "version"
        ]
    );

    // The manifest lists it with its hash.
    let manifest: gale_seed::Manifest =
        serde_json::from_slice(&std::fs::read(first.path().join(MANIFEST_FILE)).unwrap()).unwrap();
    let entry = &manifest.files[TRUTH_FILE];
    let hash: String = Sha256::digest(&a)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(entry.sha256, hash);
}

#[test]
fn truth_names_exactly_the_features_every_utility_is_computed_from() {
    // Alice (the first applicant) looks at the first vacancy, and its school at her.
    let world = generate(&config(1, 50)).unwrap();
    let truth = Truth::from_dist(Dist::vendored(), 1);
    let alice = &world.applicants[0];
    let vacancy = &world.vacancies[0];
    let school = &world.schools[vacancy.school];

    let u = features::teacher(alice, vacancy, school);
    let v = features::school(alice, vacancy);
    let names = |m: &BTreeMap<String, f64>| m.keys().cloned().collect::<Vec<_>>();
    let feature_names =
        |f: &features::Features| f.keys().map(|k| k.to_string()).collect::<Vec<_>>();
    assert_eq!(names(&truth.teacher), feature_names(&u));
    assert_eq!(names(&truth.school), feature_names(&v));

    // Alice likes the school she works at 1.5 more than she would as a new hire.
    let mut incumbent = alice.clone();
    incumbent.status = Status::CurrentDoe;
    incumbent.school = Some(vacancy.school);
    let mut newcomer = incumbent.clone();
    newcomer.status = Status::NewHire;
    let diff = features::utility(
        &truth.teacher,
        &features::teacher(&incumbent, vacancy, school),
    ) - features::utility(
        &truth.teacher,
        &features::teacher(&newcomer, vacancy, school),
    );
    assert!((diff - truth.teacher["incumbent"]).abs() < 1e-9);
}
