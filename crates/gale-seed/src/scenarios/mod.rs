//! Planted scenarios: tiny hand-built markets whose right answer is known.
//!
//! Each scenario lives in its own file here: a handful of `gale ingest` rows
//! in the `--schema doe` vocabulary, `expect.json` (what `gale match` must
//! produce: who is matched where, who is not and why, which vacancies stay
//! open and why) and `truth.json` (the ranked lists both sides were planted
//! with). `gale seed scenario <name> --out DIR` writes the three files;
//! `gale-match`'s scenario test loads each one into a fresh store, matches it
//! and checks `expect.json`.

mod capacity_two;
mod excessed_priority;
mod expect;
mod expired_initial_excluded;
mod nobody_licensed;
mod omt_window_closed;
mod seniority_tiebreak;
mod sole_eligible_ranks_last;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::error::SeedError;
use crate::output::{pretty, write_files, TRUTH_FILE};

pub use expect::{Expect, ExpectIneligible, ExpectOpen, ScenarioTruth};

pub const INGEST_FILE: &str = "ingest.jsonl";
pub const EXPECT_FILE: &str = "expect.json";

/// Every planted scenario, in the order `gale seed scenario --list` shows.
pub const SCENARIOS: &[Scenario] = &[
    sole_eligible_ranks_last::SCENARIO,
    nobody_licensed::SCENARIO,
    expired_initial_excluded::SCENARIO,
    excessed_priority::SCENARIO,
    omt_window_closed::SCENARIO,
    capacity_two::SCENARIO,
    seniority_tiebreak::SCENARIO,
];

/// The scenario called `name`.
pub fn scenario(name: &str) -> Result<&'static Scenario, SeedError> {
    SCENARIOS
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| SeedError::UnknownScenario(name.to_string()))
}

/// One planted scenario, as written in its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scenario {
    pub name: &'static str,
    /// The market in one sentence.
    pub setup: &'static str,
    /// What the right answer is, in one sentence.
    pub answer: &'static str,
    rows: &'static str,
    expect: &'static str,
    truth: &'static str,
}

/// What `gale seed scenario --list` shows of a scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioSummary {
    pub name: String,
    pub setup: String,
    pub answer: String,
    pub rows: usize,
}

/// A scenario's files, by name, ready to write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioFiles {
    pub files: BTreeMap<&'static str, String>,
}

impl Scenario {
    /* Getters */

    /// The ingest rows, one per line, with a trailing newline.
    pub fn rows(&self) -> String {
        let mut out = String::new();
        for line in self.rows.lines().map(str::trim).filter(|l| !l.is_empty()) {
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    pub fn expect(&self) -> Result<Expect, SeedError> {
        serde_json::from_str(self.expect).map_err(|e| self.invalid(EXPECT_FILE, e))
    }

    pub fn truth(&self) -> Result<ScenarioTruth, SeedError> {
        serde_json::from_str(self.truth).map_err(|e| self.invalid(TRUTH_FILE, e))
    }

    pub fn summary(&self) -> ScenarioSummary {
        ScenarioSummary {
            name: self.name.to_string(),
            setup: self.setup.to_string(),
            answer: self.answer.to_string(),
            rows: self.rows().lines().count(),
        }
    }

    /// The scenario's files, after checking that `expect.json` and
    /// `truth.json` name this scenario and only applicants and vacancies
    /// its rows declare.
    pub fn render(&self) -> Result<ScenarioFiles, SeedError> {
        let rows = self.rows();
        let nodes = declared_nodes(&rows).map_err(|e| self.invalid(INGEST_FILE, e))?;
        let expect = self.expect()?;
        let truth = self.truth()?;
        expect
            .check(self.name, &nodes)
            .map_err(|e| self.invalid(EXPECT_FILE, e))?;
        truth
            .check(self.name, &nodes)
            .map_err(|e| self.invalid(TRUTH_FILE, e))?;
        Ok(ScenarioFiles {
            files: BTreeMap::from([
                (INGEST_FILE, rows),
                (EXPECT_FILE, pretty(&expect)?),
                (TRUTH_FILE, pretty(&truth)?),
            ]),
        })
    }

    fn invalid(&self, file: &str, reason: impl ToString) -> SeedError {
        SeedError::InvalidScenario {
            scenario: self.name.to_string(),
            file: file.to_string(),
            reason: reason.to_string(),
        }
    }
}

impl ScenarioFiles {
    /// Write every file into `dir`, creating it if needed.
    pub fn write_to(&self, dir: &Path) -> Result<(), SeedError> {
        write_files(dir, self.files.iter().map(|(n, b)| (*n, b.as_str())))
    }
}

/// Node external ids declared in `rows`, by kind.
pub(crate) type Declared = BTreeMap<String, BTreeSet<String>>;

fn declared_nodes(rows: &str) -> Result<Declared, String> {
    let mut nodes = Declared::new();
    for (n, line) in rows.lines().enumerate() {
        let row: Value = serde_json::from_str(line).map_err(|e| format!("line {}: {e}", n + 1))?;
        if row["type"] == "node" {
            let (Some(kind), Some(id)) = (row["kind"].as_str(), row["external_id"].as_str()) else {
                return Err(format!("line {}: a node needs a kind and an id", n + 1));
            };
            nodes
                .entry(kind.to_string())
                .or_default()
                .insert(id.to_string());
        }
    }
    Ok(nodes)
}
