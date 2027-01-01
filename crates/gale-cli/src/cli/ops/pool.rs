//! `gale pool [--as-of <ts|rev>] [--policy <file>] [--seed <n>]`

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use clap::Args;
use gale_match::{pool, AsOf, MatchError, MatchPolicy, Pool as MatchedPool, PoolRequest};
use gale_store::{format_timestamp, Database};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::policy::{load_policy, LoadPolicyError};
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Pool {
    /// Pin the pool to a revision number (`12`) or an RFC 3339 timestamp (default: latest).
    #[arg(long, value_name = "TS|REV")]
    pub as_of: Option<AsOf>,
    /// Match policy TOML (default: `$GALE_HOME/gale.toml` if present, else the DOE default).
    #[arg(long, value_name = "FILE")]
    pub policy: Option<PathBuf>,
    /// Seed of the tie-breaking lottery.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
}

/// The pool and its match. Under `--plain` this is everything: every
/// profile, both sides' lists, the placements and the rounds.
#[derive(Debug, serde::Serialize)]
pub struct PoolOutput {
    #[serde(flatten)]
    pub pool: MatchedPool,
}

#[derive(Debug, thiserror::Error)]
pub enum PoolError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Policy(#[from] LoadPolicyError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Pool {
    type Context = (Database, MatchPolicy);
    type Output = PoolOutput;
    type Error = PoolError;

    async fn build_context(&self) -> Result<Self::Context, Self::Error> {
        Ok((open_match_store()?, load_policy(self.policy.as_deref())?))
    }

    async fn run(&self, (store, policy): Self::Context) -> Result<Self::Output, Self::Error> {
        let request = PoolRequest {
            as_of: self.as_of.unwrap_or_default(),
            policy,
            seed: self.seed,
        };
        Ok(PoolOutput {
            pool: pool(&store, &request)?,
        })
    }
}

fn mean(value: Option<f64>) -> String {
    value.map_or("-".to_string(), |m| format!("{m:.2}"))
}

impl fmt::Display for PoolOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let p = &self.pool;
        let q = &p.quality;
        writeln!(
            f,
            "{}  {}  {}  {}",
            ui::ident("pool"),
            ui::label(
                "revision",
                &format!("{} @ {}", p.pin.revision, format_timestamp(p.pin.valid_ts))
            ),
            ui::label("policy", &p.policy),
            ui::label("seed", &p.seed.to_string()),
        )?;
        writeln!(
            f,
            "  {}",
            ui::dim(format!(
                "{} applicants, {} seats in {} vacancies",
                p.applicants.len(),
                p.seats,
                p.vacancies.len()
            ))
        )?;
        let rows = [
            ("applicants placed", q.matched.to_string()),
            ("placed at their first choice", q.first_choice.to_string()),
            ("mean rank, applicants' lists", mean(q.mean_applicant_rank)),
            ("mean rank, vacancies' lists", mean(q.mean_vacancy_rank)),
            ("mean distance home to school, km", mean(q.mean_distance_km)),
            ("blocking pairs", q.blocking_pairs.to_string()),
            ("rounds", p.rounds.len().to_string()),
        ];
        for (measure, value) in rows {
            writeln!(f, "  {measure:<34}{value:>8}")?;
        }
        write!(
            f,
            "{}",
            ui::dim("full lists, profiles and rounds: `gale --plain pool`")
        )
    }
}
