//! `gale runs list`

use std::fmt;

use async_trait::async_trait;
use clap::Args;
use gale_match::{proposer_str, MatchError, RunRecord};
use gale_store::format_timestamp;
use gale_store::Database;

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct List;

#[derive(Debug, serde::Serialize)]
pub struct ListOutput {
    pub runs: Vec<RunRecord>,
}

#[derive(Debug, thiserror::Error)]
pub enum ListError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for List {
    type Context = Database;
    type Output = ListOutput;
    type Error = ListError;

    async fn build_context(&self) -> Result<Database, Self::Error> {
        Ok(open_match_store()?)
    }

    async fn run(&self, store: Database) -> Result<Self::Output, Self::Error> {
        Ok(ListOutput {
            runs: RunRecord::list(&store)?,
        })
    }
}

impl fmt::Display for ListOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.runs.is_empty() {
            return write!(f, "{}", ui::dim("(no runs yet — run `gale match`)"));
        }
        for (i, r) in self.runs.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            let stable = if r.stability.stable {
                ui::ok("stable")
            } else {
                ui::bad("unstable")
            };
            write!(
                f,
                "{:>4}  {}  {}  {:<10}  {:<12}  {}/{} matched  {}",
                ui::ident(r.id.to_string()),
                ui::dim(format_timestamp(r.created_at)[..19].replace('T', " ")),
                ui::label("rev", &r.pin.revision.to_string()),
                proposer_str(r.proposer),
                r.policy_name,
                r.summary.matched,
                r.summary.applicants,
                stable,
            )?;
        }
        Ok(())
    }
}
