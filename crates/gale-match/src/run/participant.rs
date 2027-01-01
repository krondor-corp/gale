//! Every applicant and vacancy in a run, and where each ended up.

use std::fmt;

use gale_store::{Database, ExternalId};
use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};

use crate::error::MatchError;
use crate::run::RunId;

/// The side of the market a participant or a list belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Applicant,
    Vacancy,
}

impl Side {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applicant => "applicant",
            Self::Vacancy => "vacancy",
        }
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

pub(super) fn ext(raw: String) -> Result<ExternalId, MatchError> {
    ExternalId::new(raw).map_err(|e| MatchError::Corrupt(e.to_string()))
}

fn opt_ext(raw: Option<String>) -> Result<Option<ExternalId>, MatchError> {
    raw.map(ext).transpose()
}

fn rank(raw: Option<i64>) -> Option<u32> {
    raw.map(|r| r as u32)
}

/// An applicant in a run, and where it ended up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunApplicant {
    pub applicant: ExternalId,
    pub label: String,
    /// How many vacancies it was eligible for.
    pub eligible: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacancy: Option<ExternalId>,
    /// 1-based rank of its vacancy on its own list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applicant_rank: Option<u32>,
    /// 1-based rank of the applicant on its vacancy's list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacancy_rank: Option<u32>,
}

const APPLICANT_COLUMNS: &str = "applicant, label, eligible, vacancy, applicant_rank, vacancy_rank";

impl RunApplicant {
    pub(crate) fn log(&self, run: RunId, tx: &Transaction<'_>) -> Result<(), MatchError> {
        tx.execute(
            "INSERT OR IGNORE INTO match_applicants
                 (run_id, applicant, label, eligible, vacancy, applicant_rank, vacancy_rank)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                run.as_i64(),
                self.applicant.as_str(),
                self.label,
                self.eligible as i64,
                self.vacancy.as_ref().map(ExternalId::as_str),
                self.applicant_rank,
                self.vacancy_rank,
            ],
        )?;
        Ok(())
    }

    /// Every applicant in `run`, by external id.
    pub fn for_run(run: RunId, db: &Database) -> Result<Vec<Self>, MatchError> {
        let mut stmt = db.conn().prepare(&format!(
            "SELECT {APPLICANT_COLUMNS} FROM match_applicants WHERE run_id = ?1
             ORDER BY applicant ASC"
        ))?;
        let rows = stmt.query_map(params![run.as_i64()], row_to_applicant)?;
        rows.map(|r| r?).collect()
    }

    /// Applicant `id` in `run`, if it took part.
    pub fn get(run: RunId, id: &str, db: &Database) -> Result<Option<Self>, MatchError> {
        db.conn()
            .query_row(
                &format!(
                    "SELECT {APPLICANT_COLUMNS} FROM match_applicants
                     WHERE run_id = ?1 AND applicant = ?2"
                ),
                params![run.as_i64(), id],
                row_to_applicant,
            )
            .optional()?
            .transpose()
    }
}

fn row_to_applicant(row: &Row<'_>) -> rusqlite::Result<Result<RunApplicant, MatchError>> {
    let applicant: String = row.get(0)?;
    let label: String = row.get(1)?;
    let eligible: i64 = row.get(2)?;
    let vacancy: Option<String> = row.get(3)?;
    let applicant_rank: Option<i64> = row.get(4)?;
    let vacancy_rank: Option<i64> = row.get(5)?;
    Ok((|| {
        Ok(RunApplicant {
            applicant: ext(applicant)?,
            label,
            eligible: eligible as usize,
            vacancy: opt_ext(vacancy)?,
            applicant_rank: rank(applicant_rank),
            vacancy_rank: rank(vacancy_rank),
        })
    })())
}

/// A vacancy in a run, and how many of its seats were filled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunVacancy {
    pub vacancy: ExternalId,
    pub label: String,
    pub school: ExternalId,
    pub license_area: String,
    /// Borough code (`M`, `X`, `K`, `Q`, `R`).
    pub borough: String,
    pub seats: u32,
    pub filled: u32,
    /// How many applicants were eligible for it.
    pub eligible: usize,
}

const VACANCY_COLUMNS: &str =
    "vacancy, label, school, license_area, borough, seats, filled, eligible";

impl RunVacancy {
    pub(crate) fn log(&self, run: RunId, tx: &Transaction<'_>) -> Result<(), MatchError> {
        tx.execute(
            "INSERT OR IGNORE INTO match_vacancies
                 (run_id, vacancy, label, school, license_area, borough, seats, filled, eligible)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                run.as_i64(),
                self.vacancy.as_str(),
                self.label,
                self.school.as_str(),
                self.license_area,
                self.borough,
                self.seats,
                self.filled,
                self.eligible as i64,
            ],
        )?;
        Ok(())
    }

    /// Every vacancy in `run`, by external id.
    pub fn for_run(run: RunId, db: &Database) -> Result<Vec<Self>, MatchError> {
        let mut stmt = db.conn().prepare(&format!(
            "SELECT {VACANCY_COLUMNS} FROM match_vacancies WHERE run_id = ?1
             ORDER BY vacancy ASC"
        ))?;
        let rows = stmt.query_map(params![run.as_i64()], row_to_vacancy)?;
        rows.map(|r| r?).collect()
    }

    /// Vacancy `id` in `run`, if it took part.
    pub fn get(run: RunId, id: &str, db: &Database) -> Result<Option<Self>, MatchError> {
        db.conn()
            .query_row(
                &format!(
                    "SELECT {VACANCY_COLUMNS} FROM match_vacancies
                     WHERE run_id = ?1 AND vacancy = ?2"
                ),
                params![run.as_i64(), id],
                row_to_vacancy,
            )
            .optional()?
            .transpose()
    }
}

fn row_to_vacancy(row: &Row<'_>) -> rusqlite::Result<Result<RunVacancy, MatchError>> {
    let vacancy: String = row.get(0)?;
    let label: String = row.get(1)?;
    let school: String = row.get(2)?;
    let license_area: String = row.get(3)?;
    let borough: String = row.get(4)?;
    let seats: u32 = row.get(5)?;
    let filled: u32 = row.get(6)?;
    let eligible: i64 = row.get(7)?;
    Ok((|| {
        Ok(RunVacancy {
            vacancy: ext(vacancy)?,
            label,
            school: ext(school)?,
            license_area,
            borough,
            seats,
            filled,
            eligible: eligible as usize,
        })
    })())
}
