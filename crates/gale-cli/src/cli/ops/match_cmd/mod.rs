//! `gale match [--as-of <ts|rev>] [--proposer applicants|employers] [--policy <file>] [--seed <n>] [--list-len <n>]`

pub mod render;

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use chrono::Utc;
use clap::{Args, ValueEnum};
use gale_engine::Proposer;
use gale_match::{
    run_match, AsOf, BuildOptions, MatchError, MatchPolicy, MatchRequest, MatchRun,
    DEFAULT_LIST_LEN,
};
use gale_semantic::SemanticStore;

use crate::cli::op::Op;
use crate::cli::ops::embed::{build_embedder, EmbedderChoice, EmbedderError};
use crate::cli::ui;
use crate::context::policy::{load_policy, LoadPolicyError};
use crate::context::store::{open_match_store, OpenMatchStoreError};

/// Which side proposes in deferred acceptance.
#[derive(ValueEnum, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ProposerChoice {
    /// Applicants propose (applicant-optimal stable matching).
    #[default]
    Applicants,
    /// Schools propose for their vacancies (employer-optimal stable matching).
    Employers,
}

impl From<ProposerChoice> for Proposer {
    fn from(p: ProposerChoice) -> Self {
        match p {
            ProposerChoice::Applicants => Proposer::Applicants,
            ProposerChoice::Employers => Proposer::Employers,
        }
    }
}

/// How a run is built, shared by `gale match` and `gale watch`.
#[derive(Args, Debug, Clone)]
pub struct MatchArgs {
    /// Which side proposes.
    #[arg(long, value_enum, default_value_t = ProposerChoice::Applicants)]
    pub proposer: ProposerChoice,
    /// Match policy TOML (default: `$GALE_HOME/gale.toml` if present, else the DOE default).
    #[arg(long, value_name = "FILE")]
    pub policy: Option<PathBuf>,
    /// Seed of the lottery that breaks exact score ties.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
    /// How many counterparts each ranked list keeps.
    #[arg(long, default_value_t = DEFAULT_LIST_LEN)]
    pub list_len: usize,
    /// Embedding backend whose stored vectors give semantic similarity.
    #[arg(long, value_enum, default_value_t = EmbedderChoice::Hash)]
    pub embedder: EmbedderChoice,
}

impl MatchArgs {
    /// The request for a run at `as_of` under `policy`.
    pub fn request(&self, as_of: AsOf, policy: MatchPolicy) -> MatchRequest {
        MatchRequest {
            as_of,
            proposer: self.proposer.into(),
            policy,
            options: BuildOptions {
                list_len: self.list_len,
                seed: self.seed,
            },
        }
    }
}

#[derive(Args, Debug, Clone)]
pub struct Match {
    /// Pin the run to a revision number (`12`) or an RFC 3339 timestamp (default: latest).
    #[arg(long, value_name = "TS|REV")]
    pub as_of: Option<AsOf>,
    #[command(flatten)]
    pub args: MatchArgs,
}

/// A fresh run, as stored.
#[derive(Debug, serde::Serialize)]
pub struct MatchOutput {
    #[serde(flatten)]
    pub run: MatchRun,
}

#[derive(Debug, thiserror::Error)]
pub enum MatchCmdError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Policy(#[from] LoadPolicyError),
    #[error(transparent)]
    Embedder(#[from] EmbedderError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Match {
    type Context = (SemanticStore, MatchPolicy);
    type Output = MatchOutput;
    type Error = MatchCmdError;

    async fn build_context(&self) -> Result<Self::Context, Self::Error> {
        Ok((
            open_match_store()?,
            load_policy(self.args.policy.as_deref())?,
        ))
    }

    async fn run(&self, (mut store, policy): Self::Context) -> Result<Self::Output, Self::Error> {
        let embedder = build_embedder(self.args.embedder)?;
        let request = self.args.request(self.as_of.unwrap_or_default(), policy);
        let run = run_match(&mut store, embedder.as_ref(), &request, Utc::now())?;
        Ok(MatchOutput { run })
    }
}

impl fmt::Display for MatchOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let run = &self.run.run;
        writeln!(f, "{}", render::header(run))?;
        writeln!(f, "  {}", render::stability(run))?;
        render::summary(f, &run.summary)?;
        for issue in self.run.issues.iter().take(render::PREVIEW) {
            writeln!(
                f,
                "  {} {}",
                ui::ident(issue.node.as_str()),
                ui::dim(&issue.problem)
            )?;
        }
        write!(
            f,
            "{}",
            ui::dim(format!(
                "explain with `gale explain {} <applicant|vacancy>`",
                run.id
            ))
        )
    }
}
