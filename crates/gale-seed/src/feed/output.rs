//! What the feed writes: the day files' names, `feed.json`, and writing
//! them out.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::error::SeedError;
use crate::output::{pretty, sha256, write_files};

/// Name of the feed's manifest, written next to the day files.
pub const FEED_MANIFEST_FILE: &str = "feed.json";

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
        let manifest = pretty(&self.manifest)?;
        let files = self
            .files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_str()))
            .chain([(FEED_MANIFEST_FILE, manifest.as_str())]);
        write_files(dir, files)
    }
}

/// SHA-256 over every file (name, NUL, bytes, NUL), in name order.
pub(crate) fn digest(files: &BTreeMap<String, String>) -> String {
    let mut all = Vec::new();
    for (name, body) in files {
        all.extend_from_slice(name.as_bytes());
        all.push(0);
        all.extend_from_slice(body.as_bytes());
        all.push(0);
    }
    sha256(all)
}
