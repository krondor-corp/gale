//! `gale runs show <id>`

use std::collections::BTreeMap;
use std::fmt;

use async_trait::async_trait;
use clap::Args;
use gale_match::{MatchError, RunApplicant, RunId, RunRecord, RunVacancy};
use gale_semantic::SemanticStore;
use gale_store::ExternalId;

use crate::cli::op::Op;
use crate::cli::ops::match_cmd::render;
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Show {
    /// The run's id (see `gale runs list`).
    pub id: RunId,
}

#[derive(Debug, serde::Serialize)]
pub struct ShowOutput {
    pub run: RunRecord,
    pub applicants: Vec<RunApplicant>,
    pub vacancies: Vec<RunVacancy>,
}

#[derive(Debug, thiserror::Error)]
pub enum ShowError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Show {
    type Context = SemanticStore;
    type Output = ShowOutput;
    type Error = ShowError;

    async fn build_context(&self) -> Result<SemanticStore, Self::Error> {
        Ok(open_match_store()?)
    }

    async fn run(&self, store: SemanticStore) -> Result<Self::Output, Self::Error> {
        let db = store.db();
        Ok(ShowOutput {
            run: RunRecord::get(self.id, db)?,
            applicants: RunApplicant::for_run(self.id, db)?,
            vacancies: RunVacancy::for_run(self.id, db)?,
        })
    }
}

impl fmt::Display for ShowOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", render::header(&self.run))?;
        writeln!(f, "  {}", render::stability(&self.run))?;
        render::summary(f, &self.run.summary)?;
        let labels: BTreeMap<ExternalId, String> = self
            .vacancies
            .iter()
            .map(|v| (v.vacancy.clone(), v.label.clone()))
            .collect();
        writeln!(f, "assignments:")?;
        for (i, a) in self.applicants.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "  {:<12} ", ui::ident(a.applicant.as_str()))?;
            match &a.vacancy {
                Some(v) => write!(
                    f,
                    "→ {}  {}",
                    render::named(v, &labels),
                    ui::dim(format!(
                        "(rank {} on own list, {} on theirs)",
                        a.applicant_rank.map_or("-".into(), |r| r.to_string()),
                        a.vacancy_rank.map_or("-".into(), |r| r.to_string()),
                    )),
                )?,
                None if a.eligible == 0 => {
                    write!(f, "{}", ui::dim("unmatched: eligible for nothing"))?
                }
                None => write!(
                    f,
                    "{}",
                    ui::dim(format!("unmatched: lost out (eligible for {})", a.eligible))
                )?,
            }
        }
        Ok(())
    }
}
