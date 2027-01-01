//! Both sides' stored ranked lists, with each entry's score and its parts.

use std::collections::BTreeMap;

use gale_store::{Database, ExternalId};
use rusqlite::{params, Transaction};
use serde::{Deserialize, Serialize};

use super::participant::{ext, Side};
use crate::error::MatchError;
use crate::run::RunId;

/// One entry of a stored ranked list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListEntry {
    /// 1-based.
    pub rank: u32,
    pub candidate: ExternalId,
    pub score: f64,
    pub priority: bool,
    pub parts: BTreeMap<String, f64>,
}

impl ListEntry {
    pub(crate) fn log(
        &self,
        run: RunId,
        side: Side,
        owner: &ExternalId,
        tx: &Transaction<'_>,
    ) -> Result<(), MatchError> {
        tx.execute(
            "INSERT OR IGNORE INTO match_lists
                 (run_id, side, owner, rank, candidate, score, priority, parts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                run.as_i64(),
                side.as_str(),
                owner.as_str(),
                self.rank,
                self.candidate.as_str(),
                self.score,
                self.priority,
                serde_json::to_string(&self.parts)?,
            ],
        )?;
        Ok(())
    }

    /// `owner`'s list on `side` in `run`, best first.
    pub fn for_owner(
        run: RunId,
        side: Side,
        owner: &str,
        db: &Database,
    ) -> Result<Vec<Self>, MatchError> {
        let mut stmt = db.conn().prepare(
            "SELECT rank, candidate, score, priority, parts FROM match_lists
             WHERE run_id = ?1 AND side = ?2 AND owner = ?3 ORDER BY rank ASC",
        )?;
        let rows = stmt.query_map(params![run.as_i64(), side.as_str(), owner], |row| {
            let rank: u32 = row.get(0)?;
            let candidate: String = row.get(1)?;
            let score: f64 = row.get(2)?;
            let priority: bool = row.get(3)?;
            let parts: String = row.get(4)?;
            Ok((|| {
                Ok(ListEntry {
                    rank,
                    candidate: ext(candidate)?,
                    score,
                    priority,
                    parts: serde_json::from_str(&parts)?,
                })
            })())
        })?;
        rows.map(|r| r?).collect()
    }
}
