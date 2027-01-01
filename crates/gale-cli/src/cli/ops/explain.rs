//! `gale explain <run> <applicant|vacancy>`

use std::fmt;

use async_trait::async_trait;
use clap::Args;
use gale_match::{explain, Explanation, MatchError, ProposalOutcome, RunId, Side};
use gale_semantic::SemanticStore;

use crate::cli::op::Op;
use crate::cli::ops::match_cmd::render;
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Explain {
    /// The run's id (see `gale runs list`).
    pub run: RunId,
    /// External id of an applicant or a vacancy in that run.
    pub participant: String,
}

#[derive(Debug, serde::Serialize)]
pub struct ExplainOutput {
    #[serde(flatten)]
    pub explanation: Explanation,
}

#[derive(Debug, thiserror::Error)]
pub enum ExplainError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Explain {
    type Context = SemanticStore;
    type Output = ExplainOutput;
    type Error = ExplainError;

    async fn build_context(&self) -> Result<SemanticStore, Self::Error> {
        Ok(open_match_store()?)
    }

    async fn run(&self, store: SemanticStore) -> Result<Self::Output, Self::Error> {
        Ok(ExplainOutput {
            explanation: explain(store.db(), self.run, &self.participant)?,
        })
    }
}

impl fmt::Display for ExplainOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let e = &self.explanation;
        let name = |id: &gale_store::ExternalId| render::named(id, &e.labels);
        writeln!(f, "{}", render::header(&e.run))?;

        // Outcome.
        write!(f, "{} {}: ", name(&e.id), ui::dim(format!("({})", e.side)))?;
        match (e.side, e.matched.as_slice()) {
            (Side::Applicant, [v]) => writeln!(f, "{} {}", ui::ok("matched to"), name(v))?,
            (Side::Applicant, _) if e.eligible == 0 => {
                writeln!(f, "unmatched, {}", ui::bad("eligible for nothing"))?
            }
            (Side::Applicant, _) => writeln!(f, "unmatched, {}", ui::bad("lost out"))?,
            (Side::Vacancy, held) => {
                let names: Vec<String> = held.iter().map(name).collect();
                writeln!(
                    f,
                    "{} of {} seats filled{}{}",
                    held.len(),
                    e.seats.unwrap_or(0),
                    if held.is_empty() { "" } else { ": " },
                    names.join(", ")
                )?
            }
        }
        let other = match e.side {
            Side::Applicant => "vacancies",
            Side::Vacancy => "applicants",
        };
        writeln!(
            f,
            "  {}",
            ui::label(
                &format!("eligible {other}"),
                &format!("{} (list keeps {})", e.eligible, e.run.list_len)
            )
        )?;

        // The ranked list.
        writeln!(f, "list:")?;
        if e.list.is_empty() {
            writeln!(f, "  {}", ui::dim("(empty)"))?;
        }
        for entry in &e.list {
            let mark = if e.matched.contains(&entry.candidate) {
                format!(" {}", ui::ok("◀ matched"))
            } else {
                String::new()
            };
            let parts: Vec<String> = entry
                .parts
                .iter()
                .map(|(k, v)| format!("{k} {v:+.2}"))
                .collect();
            writeln!(
                f,
                "  {:>2}. {}  {}{}{}",
                entry.rank,
                name(&entry.candidate),
                ui::label("score", &format!("{:.3}", entry.score)),
                if entry.priority {
                    format!(" {}", ui::rel("[priority]"))
                } else {
                    String::new()
                },
                mark,
            )?;
            writeln!(f, "      {}", ui::dim(parts.join("  ")))?;
        }

        // Proposals.
        writeln!(f, "proposals:")?;
        if e.proposals.is_empty() {
            writeln!(f, "  {}", ui::dim("(none)"))?;
        }
        for p in &e.proposals {
            let outcome = match &p.outcome {
                ProposalOutcome::Held => ui::ok("held to the end"),
                ProposalOutcome::Rejected {
                    reason,
                    in_favor_of,
                } => {
                    let favored: Vec<String> = in_favor_of.iter().map(name).collect();
                    let tail = if favored.is_empty() {
                        String::new()
                    } else {
                        format!(" in favour of {}", favored.join(", "))
                    };
                    format!("{} ({reason:?}){tail}", ui::bad("rejected"))
                }
                ProposalOutcome::Displaced { round, by } => {
                    format!("{} in round {round} by {}", ui::bad("displaced"), name(by))
                }
            };
            writeln!(
                f,
                "  round {:>2}  {} → {}  {}",
                p.round,
                name(&p.from),
                name(&p.to),
                outcome
            )?;
        }

        // Hard-rule failures.
        write!(f, "ineligible for {} {other}", e.ineligible.len())?;
        for i in &e.ineligible {
            let reasons: Vec<String> = i.reasons.iter().map(ToString::to_string).collect();
            write!(
                f,
                "\n  {}  {}",
                name(&i.counterpart),
                ui::dim(reasons.join("; "))
            )?;
        }
        Ok(())
    }
}
