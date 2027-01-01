//! Render a world into its files and write them to `--out DIR`.
//!
//! `applicants.jsonl`, `schools.jsonl` and `vacancies.jsonl` are ingest JSONL;
//! `truth.json` holds the planted utility parameters; `manifest.json` records
//! the seed, version, data hashes, counts and the hash of every other file.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::dist::Dist;
use crate::error::SeedError;
use crate::rows::{self, RowSet};
use crate::world::{SeedConfig, World};
use crate::{DIST_TOML, LICENSE_RULES_CSV, SCHOOLS_CSV, TITLES_CSV};

pub const APPLICANTS_FILE: &str = "applicants.jsonl";
pub const SCHOOLS_FILE: &str = "schools.jsonl";
pub const VACANCIES_FILE: &str = "vacancies.jsonl";
pub const TRUTH_FILE: &str = "truth.json";
pub const MANIFEST_FILE: &str = "manifest.json";

/// The planted utility parameters (`truth.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Truth {
    pub version: u32,
    pub seed: u64,
    pub teacher: BTreeMap<String, f64>,
    pub school: BTreeMap<String, f64>,
    pub outside_option: f64,
    pub noise: String,
    pub scale: f64,
}

impl Truth {
    /// The coefficients in `dist`, resolved for a world seeded with `seed`.
    pub fn from_dist(dist: &Dist, seed: u64) -> Self {
        let t = &dist.truth;
        Self {
            version: 1,
            seed,
            teacher: t.teacher.clone(),
            school: t.school.clone(),
            outside_option: t.outside_option,
            noise: t.noise.clone(),
            scale: t.scale,
        }
    }
}

/// How many of each entity the world has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub applicants: usize,
    pub schools: usize,
    pub vacancies: usize,
    pub seats: u64,
}

/// One file written next to the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub sha256: String,
    pub bytes: usize,
    pub lines: usize,
}

/// `manifest.json`: how the world was made and what was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub generator: String,
    pub version: String,
    pub seed: u64,
    pub asof: NaiveDate,
    pub counts: Counts,
    /// SHA-256 of each vendored data file the generator read.
    pub data: BTreeMap<String, String>,
    pub files: BTreeMap<String, FileEntry>,
}

/// A rendered world: every file's bytes, by name, plus the manifest.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub files: BTreeMap<&'static str, String>,
    pub manifest: Manifest,
}

impl Rendered {
    /// Render `world`, validating every row against the DOE schema.
    pub fn new(world: &World, dist: &Dist) -> Result<Self, SeedError> {
        let mut applicants = RowSet::default();
        for a in &world.applicants {
            applicants.merge(rows::applicant(a, &world.schools));
        }
        let mut schools = RowSet::default();
        for s in &world.schools {
            schools.merge(rows::school(s));
        }
        let mut vacancies = RowSet::default();
        for v in &world.vacancies {
            vacancies.merge(rows::vacancy(v, &world.schools[v.school]));
        }
        for set in [&applicants, &schools, &vacancies] {
            set.validate().map_err(SeedError::InvalidRow)?;
        }

        let truth = Truth::from_dist(dist, world.config.seed);
        let mut files = BTreeMap::from([
            (APPLICANTS_FILE, applicants.to_jsonl()?),
            (SCHOOLS_FILE, schools.to_jsonl()?),
            (VACANCIES_FILE, vacancies.to_jsonl()?),
            (TRUTH_FILE, pretty(&truth)?),
        ]);

        let manifest = Manifest {
            generator: "gale-seed".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            seed: world.config.seed,
            asof: world.config.asof,
            counts: Counts {
                applicants: world.applicants.len(),
                schools: world.schools.len(),
                vacancies: world.vacancies.len(),
                seats: world.vacancies.iter().map(|v| u64::from(v.seats)).sum(),
            },
            data: BTreeMap::from([
                (
                    "data/doe/license_rules.csv".to_string(),
                    sha256(LICENSE_RULES_CSV),
                ),
                ("data/nyc/schools.csv".to_string(), sha256(SCHOOLS_CSV)),
                ("data/nysed/titles.csv".to_string(), sha256(TITLES_CSV)),
                ("data/seed/dist.toml".to_string(), sha256(DIST_TOML)),
            ]),
            files: files
                .iter()
                .map(|(name, body)| {
                    let entry = FileEntry {
                        sha256: sha256(body),
                        bytes: body.len(),
                        lines: body.lines().count(),
                    };
                    (name.to_string(), entry)
                })
                .collect(),
        };
        files.insert(MANIFEST_FILE, pretty(&manifest)?);
        Ok(Self { files, manifest })
    }

    /// Write every file into `dir`, creating it if needed.
    pub fn write_to(&self, dir: &Path) -> Result<(), SeedError> {
        write_files(dir, self.files.iter().map(|(n, b)| (*n, b.as_str())))
    }
}

/// Read back the world `gale seed world` wrote into `dir`, with its planted
/// truth: the world is regenerated from the seed and counts in
/// `manifest.json`, and every file must match what is on disk, so the feed
/// builds on exactly the world that was written.
pub fn load_world(dir: &Path) -> Result<(World, Truth), SeedError> {
    let read = |name: &str| {
        let path = dir.join(name);
        std::fs::read_to_string(&path).map_err(|source| SeedError::Read {
            path: path.display().to_string(),
            source,
        })
    };
    let manifest: Manifest = serde_json::from_str(&read(MANIFEST_FILE)?)?;
    let config = SeedConfig {
        seed: manifest.seed,
        applicants: manifest.counts.applicants,
        schools: Some(manifest.counts.schools),
        asof: manifest.asof,
    };
    let world = crate::generate(&config)?;
    let rendered = Rendered::new(&world, Dist::vendored())?;
    for (name, body) in &rendered.files {
        if read(name)? != *body {
            return Err(SeedError::WorldMismatch {
                dir: dir.display().to_string(),
                file: name.to_string(),
            });
        }
    }
    let truth: Truth = serde_json::from_str(&rendered.files[TRUTH_FILE])?;
    Ok((world, truth))
}

/// Write `(name, body)` files into `dir`, creating it if needed.
pub(crate) fn write_files<'a>(
    dir: &Path,
    files: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<(), SeedError> {
    let io = |path: &Path| {
        let path = path.display().to_string();
        move |source| SeedError::Io { path, source }
    };
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    for (name, body) in files {
        let path = dir.join(name);
        std::fs::write(&path, body).map_err(io(&path))?;
    }
    Ok(())
}

pub(crate) fn pretty<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut s = serde_json::to_string_pretty(value)?;
    s.push('\n');
    Ok(s)
}

pub(crate) fn sha256(bytes: impl AsRef<[u8]>) -> String {
    Sha256::digest(bytes.as_ref())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
