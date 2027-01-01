//! Simulation run rows: what was run, on which policy, against which graph.

use std::fmt;

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{Revision, SimPolicyId, SimRunId};
use crate::time::{format_timestamp, parse_timestamp};

/// What a run was: one policy, a parameter sweep, or a backtest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimRunKind {
    Run,
    Sweep,
    Backtest,
}

impl SimRunKind {
    pub(crate) fn from_db(raw: &str) -> Result<Self, StoreError> {
        match raw {
            "run" => Ok(Self::Run),
            "sweep" => Ok(Self::Sweep),
            "backtest" => Ok(Self::Backtest),
            _ => Err(StoreError::CorruptEnum {
                field: "sim_run.kind",
                raw: raw.to_string(),
            }),
        }
    }

    /* Getters */

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Sweep => "sweep",
            Self::Backtest => "backtest",
        }
    }
}

impl fmt::Display for SimRunKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A stored simulation run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimRun {
    pub id: SimRunId,
    pub kind: SimRunKind,
    pub policy_id: SimPolicyId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_policy_id: Option<SimPolicyId>,
    /// Valid time the world was read at.
    pub as_of: DateTime<Utc>,
    /// Store revision the world was read at.
    pub as_of_revision: Revision,
    pub seed: u64,
    pub draws: u32,
    /// Run parameters, kept opaque.
    pub params: serde_json::Value,
    pub world_hash: String,
    pub engine_version: String,
    pub created_at: DateTime<Utc>,
}

/// A run to store: every [`SimRun`] field but the id the store assigns.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSimRun {
    pub kind: SimRunKind,
    pub policy_id: SimPolicyId,
    pub baseline_policy_id: Option<SimPolicyId>,
    pub as_of: DateTime<Utc>,
    pub as_of_revision: Revision,
    pub seed: u64,
    pub draws: u32,
    pub params: serde_json::Value,
    pub world_hash: String,
    pub engine_version: String,
    pub created_at: DateTime<Utc>,
}

impl SimRun {
    /// Store a run. Its policies must already be stored.
    pub fn insert(run: NewSimRun, db: &Database) -> Result<Self, StoreError> {
        db.conn().execute(
            "INSERT INTO sim_run (kind, policy_id, baseline_policy_id, as_of, as_of_revision,
                                  seed, draws, params_json, world_hash, engine_version, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                run.kind.as_str(),
                run.policy_id.as_i64(),
                run.baseline_policy_id.map(SimPolicyId::as_i64),
                format_timestamp(run.as_of),
                run.as_of_revision.as_i64(),
                // SQLite integers are signed; the seed's bits round-trip.
                i64::from_ne_bytes(run.seed.to_ne_bytes()),
                run.draws,
                run.params.to_string(),
                run.world_hash,
                run.engine_version,
                format_timestamp(run.created_at),
            ],
        )?;
        Ok(Self {
            id: SimRunId::new(db.conn().last_insert_rowid()),
            kind: run.kind,
            policy_id: run.policy_id,
            baseline_policy_id: run.baseline_policy_id,
            as_of: run.as_of,
            as_of_revision: run.as_of_revision,
            seed: run.seed,
            draws: run.draws,
            params: run.params,
            world_hash: run.world_hash,
            engine_version: run.engine_version,
            created_at: run.created_at,
        })
    }

    /// Fetch a run by id.
    pub fn get(id: SimRunId, db: &Database) -> Result<Option<Self>, StoreError> {
        db.conn()
            .query_row(
                &format!("{SELECT_RUN} WHERE id = ?1"),
                params![id.as_i64()],
                row_to_run,
            )
            .optional()?
            .transpose()
    }

    /// All stored runs, ordered by id.
    pub fn list(db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db
            .conn()
            .prepare(&format!("{SELECT_RUN} ORDER BY id ASC"))?;
        let rows = stmt.query_map([], row_to_run)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }
}

const SELECT_RUN: &str = "SELECT id, kind, policy_id, baseline_policy_id, as_of, as_of_revision,
        seed, draws, params_json, world_hash, engine_version, created_at
 FROM sim_run";

fn row_to_run(row: &Row<'_>) -> rusqlite::Result<Result<SimRun, StoreError>> {
    let raw_kind: String = row.get(1)?;
    let raw_as_of: String = row.get(4)?;
    let raw_seed: i64 = row.get(6)?;
    let raw_params: String = row.get(8)?;
    let raw_created_at: String = row.get(11)?;
    let id = SimRunId::new(row.get(0)?);
    let policy_id = SimPolicyId::new(row.get(2)?);
    let baseline_policy_id = row.get::<_, Option<i64>>(3)?.map(SimPolicyId::new);
    let as_of_revision = Revision::new(row.get(5)?);
    let draws: u32 = row.get(7)?;
    let world_hash: String = row.get(9)?;
    let engine_version: String = row.get(10)?;
    Ok((|| {
        Ok(SimRun {
            id,
            kind: SimRunKind::from_db(&raw_kind)?,
            policy_id,
            baseline_policy_id,
            as_of: parse_timestamp(&raw_as_of)?,
            as_of_revision,
            seed: u64::from_ne_bytes(raw_seed.to_ne_bytes()),
            draws,
            params: serde_json::from_str(&raw_params)
                .map_err(|source| StoreError::CorruptJson { source })?,
            world_hash,
            engine_version,
            created_at: parse_timestamp(&raw_created_at)?,
        })
    })())
}
