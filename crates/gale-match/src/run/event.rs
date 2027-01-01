//! The engine's stored proposal trace, by external id.

use gale_engine::RejectionReason;
use gale_store::{Database, ExternalId};
use rusqlite::{params, Transaction};
use serde::{Deserialize, Serialize};

use super::participant::ext;
use crate::error::MatchError;
use crate::run::RunId;

/// What happened in one step of deferred acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Proposed,
    Accepted,
    Rejected,
}

impl EventKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
        }
    }
}

/// One stored trace event, by external id. Who proposed to whom depends on
/// the run's proposer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunEvent {
    pub seq: u32,
    pub round: u32,
    pub kind: EventKind,
    pub applicant: ExternalId,
    pub vacancy: ExternalId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<RejectionReason>,
}

impl RunEvent {
    pub(crate) fn log(&self, run: RunId, tx: &Transaction<'_>) -> Result<(), MatchError> {
        let reason = self.reason.map(|r| serde_json::to_string(&r)).transpose()?;
        tx.execute(
            "INSERT OR IGNORE INTO match_events
                 (run_id, seq, round, event, applicant, vacancy, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                run.as_i64(),
                self.seq,
                self.round,
                self.kind.as_str(),
                self.applicant.as_str(),
                self.vacancy.as_str(),
                reason,
            ],
        )?;
        Ok(())
    }

    /// Every event of `run`, in order.
    pub fn for_run(run: RunId, db: &Database) -> Result<Vec<Self>, MatchError> {
        let mut stmt = db.conn().prepare(
            "SELECT seq, round, event, applicant, vacancy, reason FROM match_events
             WHERE run_id = ?1 ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![run.as_i64()], |row| {
            let seq: u32 = row.get(0)?;
            let round: u32 = row.get(1)?;
            let event: String = row.get(2)?;
            let applicant: String = row.get(3)?;
            let vacancy: String = row.get(4)?;
            let reason: Option<String> = row.get(5)?;
            Ok((|| {
                let kind = match event.as_str() {
                    "proposed" => EventKind::Proposed,
                    "accepted" => EventKind::Accepted,
                    "rejected" => EventKind::Rejected,
                    other => return Err(MatchError::Corrupt(format!("unknown event `{other}`"))),
                };
                Ok(RunEvent {
                    seq,
                    round,
                    kind,
                    applicant: ext(applicant)?,
                    vacancy: ext(vacancy)?,
                    reason: reason.map(|r| serde_json::from_str(&r)).transpose()?,
                })
            })())
        })?;
        rows.map(|r| r?).collect()
    }
}
