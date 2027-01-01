//! `gale diff <run-a> <run-b>`

use std::fmt;

use async_trait::async_trait;
use clap::Args;
use gale_match::{diff_runs, CauseLink, MatchError, MoveKind, RunDiff, RunId, TraitChange};
use gale_semantic::SemanticStore;

use crate::cli::op::Op;
use crate::cli::ops::match_cmd::render;
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Diff {
    /// The earlier run.
    pub a: RunId,
    /// The later run.
    pub b: RunId,
}

#[derive(Debug, serde::Serialize)]
pub struct DiffOutput {
    #[serde(flatten)]
    pub diff: RunDiff,
}

#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Diff {
    type Context = SemanticStore;
    type Output = DiffOutput;
    type Error = DiffError;

    async fn build_context(&self) -> Result<SemanticStore, Self::Error> {
        Ok(open_match_store()?)
    }

    async fn run(&self, store: SemanticStore) -> Result<Self::Output, Self::Error> {
        Ok(DiffOutput {
            diff: diff_runs(store.db(), self.a, self.b)?,
        })
    }
}

fn value(v: &Option<serde_json::Value>) -> String {
    v.as_ref().map_or("∅".to_string(), ToString::to_string)
}

/// `app:00031 home_borough: "Q" → "K"`
pub fn change_line(c: &TraitChange) -> String {
    format!(
        "{} {}: {} → {}",
        ui::ident(c.node.as_str()),
        ui::rel(&c.trait_name),
        value(&c.before),
        value(&c.after)
    )
}

impl fmt::Display for DiffOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let d = &self.diff;
        let name = |id: &gale_store::ExternalId| render::named(id, &d.labels);
        let count = |k| d.moves.iter().filter(|m| m.kind == k).count();
        writeln!(f, "{}", render::header(&d.a))?;
        writeln!(f, "{}", render::header(&d.b))?;
        writeln!(
            f,
            "{} moved, {} gained a match, {} lost one, {} unchanged; {} trait changes between the pins",
            count(MoveKind::Moved),
            count(MoveKind::Gained),
            count(MoveKind::Lost),
            d.unchanged,
            d.changes.len(),
        )?;
        if d.policy_changed {
            writeln!(
                f,
                "  {}",
                ui::rel(format!(
                    "the policy changed: {} → {}",
                    d.a.policy_name, d.b.policy_name
                ))
            )?;
        }
        if d.proposer_changed {
            writeln!(f, "  {}", ui::rel("the proposing side changed"))?;
        }
        for m in &d.moves {
            let place = |v: &Option<gale_store::ExternalId>| {
                v.as_ref().map_or_else(|| ui::dim("unmatched"), name)
            };
            writeln!(
                f,
                "{}: {} → {}",
                name(&m.applicant),
                place(&m.from),
                place(&m.to)
            )?;
            if m.causes.is_empty() {
                writeln!(
                    f,
                    "    {}",
                    ui::dim("no trait change touches them, their vacancies or any chain of rivals")
                )?;
            }
            for c in &m.causes {
                let why = match &c.link {
                    CauseLink::Own => "own trait".to_string(),
                    CauseLink::OldVacancy => "the vacancy they left".to_string(),
                    CauseLink::NewVacancy => "the vacancy they got".to_string(),
                    CauseLink::OldSchool => "the school they left".to_string(),
                    CauseLink::NewSchool => "the school they joined".to_string(),
                    CauseLink::Rival { applicant } => format!("rival {}", applicant.as_str()),
                    CauseLink::Chain { via } => {
                        let path: Vec<&str> = via.iter().map(|v| v.as_str()).collect();
                        format!("chain via {}", path.join(" → "))
                    }
                };
                writeln!(
                    f,
                    "    {} {}",
                    ui::dim(format!("because ({why})")),
                    change_line(&d.changes[c.change])
                )?;
            }
        }
        write!(f, "trait changes:")?;
        if d.changes.is_empty() {
            write!(f, " {}", ui::dim("(none)"))?;
        }
        for c in d.changes.iter().take(50) {
            write!(f, "\n  {}", change_line(c))?;
        }
        if d.changes.len() > 50 {
            write!(
                f,
                "\n  {}",
                ui::dim(format!("… and {} more", d.changes.len() - 50))
            )?;
        }
        Ok(())
    }
}
