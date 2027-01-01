//! `gale-seed` — deterministic mock NYC DOE hiring worlds.
//!
//! [`generate`] samples schools from the vendored NYC skeleton, posts
//! vacancies weighted toward the shortage areas (SWD, bilingual, STEM), and
//! draws an applicant pool from the distributions in `data/seed/dist.toml`,
//! including expired certificates and excessed teachers. Free text comes from
//! sentence templates. [`Rendered`] turns the world into `gale ingest` JSONL,
//! `truth.json` (planted utility parameters) and `manifest.json`.
//!
//! [`feed`] replays a world through the hiring calendar in
//! `data/seed/calendar.toml`: one ingest file and one history file per day,
//! with hires made by the matcher (a [`Matcher`] the caller supplies).
//!
//! [`scenarios`] holds the planted scenarios: tiny hand-built markets, each
//! with `expect.json` (the known right answer) and `truth.json` (the ranked
//! lists it was planted with).
//!
//! Every random draw comes from a named stream seeded from `(seed, name)`,
//! ids are sequential, output is sorted, and dates derive from `asof`: the
//! same seed, data and binary give byte-identical files.

mod calendar;
mod dist;
mod error;
pub mod features;
mod feed;
mod output;
mod rng;
mod rows;
pub mod scenarios;
mod text;
mod world;

pub use calendar::{Calendar, MonthDay, Window};
pub use dist::{CertArea, CertType, Clearance, Dist, Lang, Level, Status};
pub use error::SeedError;
pub use feed::{
    feed, graph_file, history_file, stamp, FeedConfig, FeedManifest, Matched, Matcher,
    RenderedFeed, FEED_MANIFEST_FILE, FEED_TIME,
};
pub use output::{
    load_world, Counts, FileEntry, Manifest, Rendered, Truth, APPLICANTS_FILE, MANIFEST_FILE,
    SCHOOLS_FILE, TRUTH_FILE, VACANCIES_FILE,
};
pub use world::{
    generate_with, Home, SeedApplicant, SeedCert, SeedConfig, SeedSchool, SeedVacancy, World,
    DEFAULT_ASOF,
};

pub(crate) const CALENDAR_TOML: &str = include_str!("../../../data/seed/calendar.toml");
pub(crate) const DIST_TOML: &str = include_str!("../../../data/seed/dist.toml");
pub(crate) const SCHOOLS_CSV: &str = include_str!("../../../data/nyc/schools.csv");
pub(crate) const TITLES_CSV: &str = include_str!("../../../data/nysed/titles.csv");
pub(crate) const LICENSE_RULES_CSV: &str = include_str!("../../../data/doe/license_rules.csv");

/// Generate a world from the vendored distributions.
pub fn generate(config: &SeedConfig) -> Result<World, SeedError> {
    generate_with(config, Dist::vendored())
}
