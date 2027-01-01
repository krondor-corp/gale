//! Which hiring-history event kinds the store holds, how many, and over which
//! dates.

use chrono::{DateTime, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::StoreError;
use crate::time::parse_timestamp;

use super::kind::HistKind;

/// Coverage of one event kind. `first` and `last` are `None` when `count` is 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistKindCoverage {
    pub kind: HistKind,
    pub count: u64,
    /// Events of this kind that correct an earlier one (`payload.supersedes`).
    pub corrections: u64,
    pub first: Option<DateTime<Utc>>,
    pub last: Option<DateTime<Utc>>,
}

/// Coverage of every event kind, in [`HistKind::ALL`] order, with the overall
/// date range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistCoverage {
    pub kinds: Vec<HistKindCoverage>,
    pub total: u64,
    pub first: Option<DateTime<Utc>>,
    pub last: Option<DateTime<Utc>>,
}

impl HistCoverage {
    /// Count events per kind. Kinds with no events are listed with a count of 0.
    pub fn read(db: &Database) -> Result<Self, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT COUNT(*),
                    COUNT(json_extract(payload_json, '$.supersedes')),
                    MIN(occurred_at), MAX(occurred_at)
             FROM hist_event
             WHERE kind = ?1",
        )?;
        let mut kinds = Vec::with_capacity(HistKind::ALL.len());
        for kind in HistKind::ALL {
            let (count, corrections, first, last): (i64, i64, Option<String>, Option<String>) =
                stmt.query_row(params![kind.as_str()], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })?;
            kinds.push(HistKindCoverage {
                kind,
                count: count.unsigned_abs(),
                corrections: corrections.unsigned_abs(),
                first: first.as_deref().map(parse_timestamp).transpose()?,
                last: last.as_deref().map(parse_timestamp).transpose()?,
            });
        }
        Ok(Self {
            total: kinds.iter().map(|k| k.count).sum(),
            first: kinds.iter().filter_map(|k| k.first).min(),
            last: kinds.iter().filter_map(|k| k.last).max(),
            kinds,
        })
    }

    /* Getters */

    /// Kinds with no events at all.
    pub fn missing(&self) -> impl Iterator<Item = HistKind> + '_ {
        self.kinds.iter().filter(|k| k.count == 0).map(|k| k.kind)
    }
}
