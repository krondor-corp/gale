//! A stored match run: what it was pinned to, how it was scored, and whether
//! the matching it found is stable.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use gale_engine::Proposer;
use gale_store::{format_timestamp, parse_timestamp, Database, ExternalId, Revision};
use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};

use crate::error::MatchError;
use crate::pin::Pin;
use crate::policy::MatchPolicy;
use crate::summary::RunSummary;

/// A match run's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunId(i64);

impl RunId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for RunId {
    type Err = std::num::ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        t.strip_prefix('#').unwrap_or(t).parse().map(Self)
    }
}

/// Which side proposed, as stored and printed.
pub fn proposer_str(p: Proposer) -> &'static str {
    match p {
        Proposer::Applicants => "applicants",
        Proposer::Employers => "employers",
    }
}

fn parse_proposer(s: &str) -> Result<Proposer, MatchError> {
    match s {
        "applicants" => Ok(Proposer::Applicants),
        "employers" => Ok(Proposer::Employers),
        other => Err(MatchError::Corrupt(format!("unknown proposer `{other}`"))),
    }
}

/// A pair that blocks the stored matching, by external id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockingPairRef {
    pub applicant: ExternalId,
    pub vacancy: ExternalId,
    pub reason: String,
}

/// Whether the stored matching is stable for the lists it was built from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stability {
    pub stable: bool,
    pub blocking_pairs: Vec<BlockingPairRef>,
}

/// One stored run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunRecord {
    pub id: RunId,
    pub created_at: DateTime<Utc>,
    pub pin: Pin,
    #[serde(serialize_with = "ser_proposer")]
    pub proposer: Proposer,
    pub policy_name: String,
    pub policy_hash: String,
    pub seed: u64,
    pub list_len: usize,
    pub engine_version: String,
    pub stability: Stability,
    pub summary: RunSummary,
}

fn ser_proposer<S: serde::Serializer>(p: &Proposer, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(proposer_str(*p))
}

/// What a new run row holds.
pub(crate) struct NewRun<'a> {
    pub created_at: DateTime<Utc>,
    pub pin: Pin,
    pub proposer: Proposer,
    pub policy: &'a MatchPolicy,
    pub seed: u64,
    pub list_len: usize,
    pub stability: &'a Stability,
    pub summary: &'a RunSummary,
}

const COLUMNS: &str = "id, created_at, revision, valid_ts, proposer, policy_name, policy_hash,
     seed, list_len, engine_version, stable, blocking_pairs, summary";

impl RunRecord {
    /// Append a run row; runs are never rewritten.
    pub(crate) fn log(tx: &Transaction<'_>, run: &NewRun<'_>) -> Result<RunId, MatchError> {
        tx.execute(
            "INSERT INTO match_runs (created_at, revision, valid_ts, proposer, policy_name,
                 policy_hash, policy, seed, list_len, engine_version, stable, blocking_pairs,
                 summary)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                format_timestamp(run.created_at),
                run.pin.revision.as_i64(),
                format_timestamp(run.pin.valid_ts),
                proposer_str(run.proposer),
                run.policy.name,
                run.policy.hash(),
                serde_json::to_string(run.policy)?,
                // SQLite integers are signed; the seed round-trips bit for bit.
                run.seed as i64,
                run.list_len as i64,
                gale_engine::VERSION,
                run.stability.stable,
                serde_json::to_string(&run.stability.blocking_pairs)?,
                serde_json::to_string(run.summary)?,
            ],
        )?;
        Ok(RunId(tx.last_insert_rowid()))
    }

    /// The run with id `id`.
    pub fn get(id: RunId, db: &Database) -> Result<Self, MatchError> {
        db.conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM match_runs WHERE id = ?1"),
                params![id.0],
                row_to_record,
            )
            .optional()?
            .ok_or(MatchError::RunNotFound(id))?
    }

    /// Every run, oldest first.
    pub fn list(db: &Database) -> Result<Vec<Self>, MatchError> {
        let mut stmt = db
            .conn()
            .prepare(&format!("SELECT {COLUMNS} FROM match_runs ORDER BY id ASC"))?;
        let rows = stmt.query_map([], row_to_record)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// The policy the run was scored with.
    pub fn policy(&self, db: &Database) -> Result<MatchPolicy, MatchError> {
        let raw: String = db.conn().query_row(
            "SELECT policy FROM match_runs WHERE id = ?1",
            params![self.id.0],
            |row| row.get(0),
        )?;
        Ok(serde_json::from_str(&raw)?)
    }
}

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<Result<RunRecord, MatchError>> {
    let id: i64 = row.get(0)?;
    let created_at: String = row.get(1)?;
    let revision: i64 = row.get(2)?;
    let valid_ts: String = row.get(3)?;
    let proposer: String = row.get(4)?;
    let policy_name: String = row.get(5)?;
    let policy_hash: String = row.get(6)?;
    let seed: i64 = row.get(7)?;
    let list_len: i64 = row.get(8)?;
    let engine_version: String = row.get(9)?;
    let stable: bool = row.get(10)?;
    let blocking: String = row.get(11)?;
    let summary: String = row.get(12)?;
    Ok((|| {
        Ok(RunRecord {
            id: RunId(id),
            created_at: parse_timestamp(&created_at)?,
            pin: Pin {
                revision: Revision::new(revision),
                valid_ts: parse_timestamp(&valid_ts)?,
            },
            proposer: parse_proposer(&proposer)?,
            policy_name,
            policy_hash,
            seed: seed as u64,
            list_len: list_len as usize,
            engine_version,
            stability: Stability {
                stable,
                blocking_pairs: serde_json::from_str(&blocking)?,
            },
            summary: serde_json::from_str(&summary)?,
        })
    })())
}
