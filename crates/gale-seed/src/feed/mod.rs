//! `gale seed feed`: a world from `gale seed world`, replayed through NYC
//! DOE's hiring calendar as one ingest file and one history file per day.
//!
//! Each day, in order:
//!
//! 1. the first day only: every school and applicant of the world;
//! 2. on a hiring day, the matcher runs on the previous day's graph and its
//!    pairs become applications, offers, responses and hires ([`hiring`]);
//! 3. new applicants, certificates that expire, withdrawals;
//! 4. postings (the world's on their posting day, and each wave's);
//! 5. excessing, the Open Market window, resignations, and postings whose
//!    window ended yesterday closing unfilled.
//!
//! The day's graph rows go to the [`Matcher`] before the next day starts, so
//! the matcher's graph is the one a replay of the files builds. Randomness
//! comes from the `feed` streams only, and dates from the calendar: no wall
//! clock. The same world, seed, dates, calendar and matcher give the same
//! bytes.

mod day;
mod hiring;
mod state;
mod steps;

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Days, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

use crate::calendar::Calendar;
use crate::dist::Dist;
use crate::error::SeedError;
use crate::output::{sha256, write_files, Truth};
use crate::rng::Stream;
use crate::world::{Poster, Streams as ApplicantStreams, World};
use crate::{CALENDAR_TOML, DIST_TOML};
use day::{Day, EventIds};
use state::State;

/// Name of the feed's manifest, written next to the day files.
pub const FEED_MANIFEST_FILE: &str = "feed.json";

/// The time of day every row and event of a day is stamped with (UTC).
pub const FEED_TIME: NaiveTime = match NaiveTime::from_hms_opt(9, 0, 0) {
    Some(t) => t,
    None => panic!("09:00:00 is a time"),
};

/// What to replay: the CLI's `gale seed feed` arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedConfig {
    pub seed: u64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Provenance of every history event, `mock:gale-seed@<sha>`.
    pub source: String,
}

/// What the matcher made of a graph: the engine's `(applicant, vacancy)`
/// pairs, and each applicant's ranked list of vacancies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matched {
    pub pairs: Vec<(String, String)>,
    pub lists: Vec<(String, Vec<String>)>,
}

/// The matcher the feed hires through. It keeps its own graph: the feed
/// hands it each day's rows, and asks it to match on a hiring day.
pub trait Matcher {
    type Error: std::error::Error + Send + Sync + 'static;

    /// Load one day's ingest JSONL as `gale ingest --schema doe --at at` would.
    fn ingest(&mut self, at: DateTime<Utc>, jsonl: &str) -> Result<(), Self::Error>;

    /// Match on the graph as of `at`.
    fn run(&mut self, at: DateTime<Utc>) -> Result<Matched, Self::Error>;
}

/// The day's timestamp: `date` at [`FEED_TIME`] UTC.
pub fn stamp(date: NaiveDate) -> DateTime<Utc> {
    date.and_time(FEED_TIME).and_utc()
}

/// The name of `date`'s ingest file.
pub fn graph_file(date: NaiveDate) -> String {
    format!("{date}.jsonl")
}

/// The name of `date`'s history file.
pub fn history_file(date: NaiveDate) -> String {
    format!("{date}.history.jsonl")
}

/// `feed.json`: how the feed was made and what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedManifest {
    pub generator: String,
    pub version: String,
    pub seed: u64,
    pub world_seed: u64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub source: String,
    pub days: usize,
    /// Days whose ingest file has rows (each replays as one revision).
    pub graph_days: usize,
    /// Days whose history file has events (each replays as one revision).
    pub history_days: usize,
    pub hiring_days: usize,
    pub applicants: usize,
    pub vacancies: usize,
    /// Events per kind.
    pub events: BTreeMap<String, usize>,
    /// SHA-256 of the vendored files the feed read.
    pub data: BTreeMap<String, String>,
    /// SHA-256 over every day file (name, NUL, bytes, NUL), in name order.
    pub files_sha256: String,
}

/// A rendered feed: every day file by name, plus the manifest.
#[derive(Debug, Clone)]
pub struct RenderedFeed {
    pub files: BTreeMap<String, String>,
    pub manifest: FeedManifest,
}

impl RenderedFeed {
    /// Write every file and `feed.json` into `dir`, creating it if needed.
    pub fn write_to(&self, dir: &Path) -> Result<(), SeedError> {
        let manifest = crate::output::pretty(&self.manifest)?;
        let files = self
            .files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_str()))
            .chain([(FEED_MANIFEST_FILE, manifest.as_str())]);
        write_files(dir, files)
    }
}

/// The feed's random streams, one per purpose, all named `feed…`.
pub(crate) struct Streams {
    /// Calendar draws (counts, withdrawals, excessing, resignations) and
    /// teachers' taste noise.
    pub feed: Stream,
    /// New applicants.
    pub newcomers: ApplicantStreams,
    /// New postings.
    pub vacancies: Stream,
    /// Template text of new applicants and postings.
    pub text: Stream,
}

impl Streams {
    fn new(seed: u64) -> Self {
        Self {
            feed: Stream::new(seed, "feed"),
            newcomers: ApplicantStreams {
                applicants: Stream::new(seed, "feed/applicants"),
                certs: Stream::new(seed, "feed/certs"),
                home: Stream::new(seed, "feed/home"),
            },
            vacancies: Stream::new(seed, "feed/vacancies"),
            text: Stream::new(seed, "feed/text"),
        }
    }
}

/// What every step reads and never changes.
pub(crate) struct Ctx<'a> {
    pub calendar: &'a Calendar,
    pub dist: &'a Dist,
    pub truth: &'a Truth,
    pub poster: Poster<'a>,
    /// Rates are per 100 applicants: the world's applicants / 100.
    pub scale: f64,
}

/// Replay `world` from `config.from` to `config.to` through `calendar`,
/// hiring through `matcher`.
pub fn feed<M: Matcher>(
    world: &World,
    truth: &Truth,
    calendar: &Calendar,
    config: &FeedConfig,
    matcher: &mut M,
) -> Result<RenderedFeed, SeedError> {
    if config.to < config.from {
        return Err(SeedError::FeedDates {
            from: config.from,
            to: config.to,
        });
    }
    let dist = Dist::vendored();
    let ctx = Ctx {
        calendar,
        dist,
        truth,
        poster: Poster::new(dist, &world.schools),
        scale: world.applicants.len() as f64 / 100.0,
    };
    let mut state = State::new(world);
    let mut ids = EventIds::new(config.seed, &config.source);
    let mut rng = Streams::new(config.seed);
    let mut files = BTreeMap::new();
    let mut events: BTreeMap<String, usize> = BTreeMap::new();
    let (mut days, mut graph_days, mut history_days, mut hiring_days) = (0, 0, 0, 0);

    let mut date = config.from;
    while date <= config.to {
        let first = date == config.from;
        let mut day = Day::new(date, stamp(date));
        if first {
            steps::baseline(&mut day, &state);
        }
        if !first && calendar.is_hiring_day(date) {
            let yesterday = stamp(date - Days::new(1));
            let matched = matcher.run(yesterday).map_err(matcher_error)?;
            hiring::hire(&mut day, &mut state, &mut ids, &ctx, &matched, &mut rng)?;
            hiring_days += 1;
        }
        steps::newcomers(&mut day, &mut state, &ctx, &mut rng)?;
        steps::expiries(&mut day, &state);
        steps::withdrawals(&mut day, &mut state, &ctx, &mut rng);
        steps::postings(&mut day, &mut state, &mut ids, &ctx, first, &mut rng)?;
        steps::excessing(&mut day, &mut state, &mut ids, &ctx, &mut rng);
        steps::open_market(&mut day, &mut state, &ctx);
        steps::resignations(&mut day, &mut state, &mut ids, &ctx, &mut rng);
        steps::closings(&mut day, &mut state, &mut ids);

        day.rows
            .validate_with(&state.known)
            .map_err(SeedError::InvalidRow)?;
        for (id, kind) in day.rows.declared() {
            state.known.insert(id.clone(), kind);
        }
        let graph = day.rows.to_jsonl()?;
        let mut history = String::new();
        for e in &day.events {
            history.push_str(&serde_json::to_string(e)?);
            history.push('\n');
            *events.entry(e.kind.as_str().to_string()).or_default() += 1;
        }
        matcher.ingest(day.at, &graph).map_err(matcher_error)?;

        days += 1;
        graph_days += usize::from(!graph.is_empty());
        history_days += usize::from(!history.is_empty());
        files.insert(graph_file(date), graph);
        files.insert(history_file(date), history);
        date = date + Days::new(1);
    }

    let manifest = FeedManifest {
        generator: "gale-seed feed".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        seed: config.seed,
        world_seed: world.config.seed,
        from: config.from,
        to: config.to,
        source: config.source.clone(),
        days,
        graph_days,
        history_days,
        hiring_days,
        applicants: state.teachers.len(),
        vacancies: state.postings.iter().filter(|p| p.posted).count(),
        events,
        data: BTreeMap::from([
            ("data/seed/calendar.toml".to_string(), sha256(CALENDAR_TOML)),
            ("data/seed/dist.toml".to_string(), sha256(DIST_TOML)),
        ]),
        files_sha256: digest(&files),
    };
    Ok(RenderedFeed { files, manifest })
}

fn matcher_error<E: std::error::Error + Send + Sync + 'static>(e: E) -> SeedError {
    SeedError::Matcher(Box::new(e))
}

fn digest(files: &BTreeMap<String, String>) -> String {
    let mut all = Vec::new();
    for (name, body) in files {
        all.extend_from_slice(name.as_bytes());
        all.push(0);
        all.extend_from_slice(body.as_bytes());
        all.push(0);
    }
    sha256(all)
}
