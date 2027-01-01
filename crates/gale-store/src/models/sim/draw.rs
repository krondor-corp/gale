//! Kept simulation draws: one matching's assignments for one draw of a run.
//!
//! Only written when a run keeps its draws (`--keep-draws`).

use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{SimDrawId, SimRunId};
use crate::models::sim::result::SimMatching;

/// One draw's assignments under one matching, kept opaque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimDraw {
    pub id: SimDrawId,
    pub run_id: SimRunId,
    pub draw: u32,
    pub matching: SimMatching,
    pub assignments: Vec<u8>,
}

impl SimDraw {
    /// Store one draw's assignments. A run has at most one row per draw and matching.
    pub fn insert(
        run_id: SimRunId,
        draw: u32,
        matching: SimMatching,
        assignments: &[u8],
        db: &Database,
    ) -> Result<Self, StoreError> {
        db.conn().execute(
            "INSERT INTO sim_draw (run_id, draw, matching, assignments)
             VALUES (?1, ?2, ?3, ?4)",
            params![run_id.as_i64(), draw, matching.as_str(), assignments],
        )?;
        Ok(Self {
            id: SimDrawId::new(db.conn().last_insert_rowid()),
            run_id,
            draw,
            matching,
            assignments: assignments.to_vec(),
        })
    }

    /// A run's kept draws, ordered by draw then matching.
    pub fn list_for_run(run_id: SimRunId, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, run_id, draw, matching, assignments
             FROM sim_draw
             WHERE run_id = ?1
             ORDER BY draw ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![run_id.as_i64()], row_to_draw)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }
}

fn row_to_draw(row: &Row<'_>) -> rusqlite::Result<Result<SimDraw, StoreError>> {
    let raw_matching: String = row.get(3)?;
    let id = SimDrawId::new(row.get(0)?);
    let run_id = SimRunId::new(row.get(1)?);
    let draw: u32 = row.get(2)?;
    let assignments: Vec<u8> = row.get(4)?;
    Ok(SimMatching::from_db(&raw_matching).map(|matching| SimDraw {
        id,
        run_id,
        draw,
        matching,
        assignments,
    }))
}
