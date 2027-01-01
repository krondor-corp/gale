//! Summary results of a simulation run: one row per matching, metric and group.

use std::fmt;

use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{SimResultId, SimRunId};

/// Which matching a result or draw describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimMatching {
    /// Applicant-proposing deferred acceptance.
    ApplicantOpt,
    /// School-proposing deferred acceptance.
    SchoolOpt,
    /// The welfare-maximising assignment.
    WelfareMax,
}

impl SimMatching {
    pub(crate) fn from_db(raw: &str) -> Result<Self, StoreError> {
        match raw {
            "applicant_opt" => Ok(Self::ApplicantOpt),
            "school_opt" => Ok(Self::SchoolOpt),
            "welfare_max" => Ok(Self::WelfareMax),
            _ => Err(StoreError::CorruptEnum {
                field: "matching",
                raw: raw.to_string(),
            }),
        }
    }

    /* Getters */

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ApplicantOpt => "applicant_opt",
            Self::SchoolOpt => "school_opt",
            Self::WelfareMax => "welfare_max",
        }
    }
}

impl fmt::Display for SimMatching {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A stored summary of one metric over a run's draws.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimResult {
    pub id: SimResultId,
    pub run_id: SimRunId,
    pub matching: SimMatching,
    pub metric: String,
    /// Subgroup the metric is over (`None` for everyone).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grp: Option<String>,
    pub mean: f64,
    /// Lower end of the interval, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lo: Option<f64>,
    /// Upper end of the interval, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hi: Option<f64>,
}

/// A result to store: every [`SimResult`] field but the ids.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSimResult {
    pub matching: SimMatching,
    pub metric: String,
    pub grp: Option<String>,
    pub mean: f64,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
}

impl SimResult {
    /// Store a run's results in one transaction, in order.
    pub fn insert(
        run_id: SimRunId,
        results: &[NewSimResult],
        db: &mut Database,
    ) -> Result<Vec<Self>, StoreError> {
        let tx = db.conn_mut().transaction()?;
        let mut out = Vec::with_capacity(results.len());
        for result in results {
            tx.execute(
                "INSERT INTO sim_result (run_id, matching, metric, grp, mean, lo, hi)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    run_id.as_i64(),
                    result.matching.as_str(),
                    result.metric,
                    result.grp,
                    result.mean,
                    result.lo,
                    result.hi,
                ],
            )?;
            out.push(Self {
                id: SimResultId::new(tx.last_insert_rowid()),
                run_id,
                matching: result.matching,
                metric: result.metric.clone(),
                grp: result.grp.clone(),
                mean: result.mean,
                lo: result.lo,
                hi: result.hi,
            });
        }
        tx.commit()?;
        Ok(out)
    }

    /// A run's results, in the order they were stored.
    pub fn list_for_run(run_id: SimRunId, db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, run_id, matching, metric, grp, mean, lo, hi
             FROM sim_result
             WHERE run_id = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![run_id.as_i64()], row_to_result)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }
}

fn row_to_result(row: &Row<'_>) -> rusqlite::Result<Result<SimResult, StoreError>> {
    let raw_matching: String = row.get(2)?;
    let id = SimResultId::new(row.get(0)?);
    let run_id = SimRunId::new(row.get(1)?);
    let metric: String = row.get(3)?;
    let grp: Option<String> = row.get(4)?;
    let mean: f64 = row.get(5)?;
    let lo: Option<f64> = row.get(6)?;
    let hi: Option<f64> = row.get(7)?;
    Ok(
        SimMatching::from_db(&raw_matching).map(|matching| SimResult {
            id,
            run_id,
            matching,
            metric,
            grp,
            mean,
            lo,
            hi,
        }),
    )
}
