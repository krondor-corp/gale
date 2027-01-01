//! `gale sim compare <a> <b> [--matching applicant-opt|school-opt|welfare-max]`

use std::fmt;

use async_trait::async_trait;
use clap::{Args, ValueEnum};
use gale_match::{compare_sims, MatchError, SimComparison};
use gale_semantic::SemanticStore;
use gale_store::{SimMatching, SimRunId};

use crate::cli::op::Op;
use crate::cli::ops::embed::{build_embedder, EmbedderChoice, EmbedderError};
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

/// How many applicants and vacancies the text lists; `--plain` has all.
const LIST: usize = 20;

#[derive(Args, Debug, Clone)]
pub struct Compare {
    /// The run compared from (printed by `gale sim run`); it must have `--keep-draws`.
    pub a: i64,
    /// The run compared to; same world, same draws kept.
    pub b: i64,
    /// Which matching of each draw to compare.
    #[arg(long, value_enum, default_value_t = MatchingChoice::ApplicantOpt)]
    pub matching: MatchingChoice,
    /// Embedding backend that re-reads the world to name participants; it must be the one the runs used.
    #[arg(long, value_enum, default_value_t = EmbedderChoice::Hash)]
    pub embedder: EmbedderChoice,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchingChoice {
    ApplicantOpt,
    SchoolOpt,
    WelfareMax,
}

impl From<MatchingChoice> for SimMatching {
    fn from(m: MatchingChoice) -> Self {
        match m {
            MatchingChoice::ApplicantOpt => SimMatching::ApplicantOpt,
            MatchingChoice::SchoolOpt => SimMatching::SchoolOpt,
            MatchingChoice::WelfareMax => SimMatching::WelfareMax,
        }
    }
}

/// Two saved runs compared draw by draw.
#[derive(Debug, serde::Serialize)]
pub struct CompareOutput {
    #[serde(flatten)]
    pub comparison: SimComparison,
}

#[derive(Debug, thiserror::Error)]
pub enum CompareError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Compare {
    type Context = SemanticStore;
    type Output = CompareOutput;
    type Error = CompareError;

    async fn build_context(&self) -> Result<SemanticStore, Self::Error> {
        Ok(open_match_store()?)
    }

    async fn run(&self, store: SemanticStore) -> Result<Self::Output, Self::Error> {
        let embedder = build_embedder(self.embedder)?;
        let comparison = compare_sims(
            &store,
            embedder.as_ref(),
            SimRunId::new(self.a),
            SimRunId::new(self.b),
            self.matching.into(),
        )?;
        Ok(CompareOutput { comparison })
    }
}

impl fmt::Display for CompareOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = &self.comparison;
        let seed = if c.same_seed {
            "same seed".to_string()
        } else {
            format!(
                "seeds {} and {}: draws do not share noise",
                c.a.seed, c.b.seed
            )
        };
        writeln!(
            f,
            "{} {} {} {}  {}  {}",
            ui::ident(format!("run {}", c.a.run)),
            ui::dim(format!("({})", c.a.policy)),
            ui::dim("→"),
            ui::ident(format!("run {} ({})", c.b.run, c.b.policy)),
            c.matching,
            ui::dim(format!("{} draws, {seed}", c.draws)),
        )?;
        let d = &c.per_draw;
        writeln!(
            f,
            "per draw: {:.1} moved, {:.1} gained, {:.1} lost, {:.1} unchanged  {}",
            d.moved,
            d.gained,
            d.lost,
            d.unchanged,
            ui::dim(format!("(of {} applicants)", c.teachers))
        )?;
        if c.applicants.is_empty() {
            return write!(f, "{}", ui::dim("no applicant's seat differs in any draw"));
        }

        let width = c
            .applicants
            .iter()
            .take(LIST)
            .map(|a| a.applicant.len())
            .chain(c.vacancy_changes.iter().take(LIST).map(|v| v.vacancy.len()))
            .max()
            .unwrap_or(0)
            .max("applicant".len())
            + 2;
        writeln!(
            f,
            "{:<width$}{:<7}{:<8}{:<6}{:<10}{:<10}usual a → usual b",
            "applicant", "moved", "gained", "lost", "placed a", "placed b"
        )?;
        let usual = |v: &Option<String>| v.clone().unwrap_or_else(|| "-".to_string());
        for a in c.applicants.iter().take(LIST) {
            writeln!(
                f,
                "{:<width$}{:<7}{:<8}{:<6}{:<10}{:<10}{} → {}",
                a.applicant,
                a.moved,
                a.gained,
                a.lost,
                format!("{}/{}", a.placed_a, c.draws),
                format!("{}/{}", a.placed_b, c.draws),
                usual(&a.usual_a),
                usual(&a.usual_b),
            )?;
        }
        more(f, c.applicants.len())?;

        writeln!(
            f,
            "{:<width$}{:<5}{:<7}{:<10}{:<10}{:<10}departures",
            "vacancy", "hts", "seats", "filled a", "filled b", "arrivals"
        )?;
        for v in c.vacancy_changes.iter().take(LIST) {
            writeln!(
                f,
                "{:<width$}{:<5}{:<7}{:<10.2}{:<10.2}{:<10.2}{:.2}",
                v.vacancy,
                if v.hard_to_staff { "yes" } else { "no" },
                v.seats,
                v.filled_a,
                v.filled_b,
                v.arrivals,
                v.departures,
            )?;
        }
        more(f, c.vacancy_changes.len())
    }
}

/// `… and N more` past the listed rows.
fn more(f: &mut fmt::Formatter<'_>, total: usize) -> fmt::Result {
    if total > LIST {
        writeln!(
            f,
            "{}",
            ui::dim(format!("… and {} more (`--plain` lists all)", total - LIST))
        )?;
    }
    Ok(())
}
