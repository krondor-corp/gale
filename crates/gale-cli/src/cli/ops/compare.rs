//! `gale compare [--as-of <ts|rev>] [--policy <file>] [--seed <n>]`

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use clap::Args;
use gale_match::{compare, AsOf, CompareRequest, Comparison, MatchError, MatchPolicy, Quality};
use gale_store::{format_timestamp, Database};

use crate::cli::op::Op;
use crate::cli::ui;
use crate::context::policy::{load_policy, LoadPolicyError};
use crate::context::store::{open_match_store, OpenMatchStoreError};

#[derive(Args, Debug, Clone)]
pub struct Compare {
    /// Pin the comparison to a revision number (`12`) or an RFC 3339 timestamp (default: latest).
    #[arg(long, value_name = "TS|REV")]
    pub as_of: Option<AsOf>,
    /// Match policy TOML (default: `$GALE_HOME/gale.toml` if present, else the DOE default).
    #[arg(long, value_name = "FILE")]
    pub policy: Option<PathBuf>,
    /// Seed of the tie-breaking lottery and of the random draw.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
}

/// The market filled two ways. Under `--plain` this is the whole comparison:
/// both sides' lists, both outcomes and their blocking pairs.
#[derive(Debug, serde::Serialize)]
pub struct CompareOutput {
    #[serde(flatten)]
    pub comparison: Comparison,
}

#[derive(Debug, thiserror::Error)]
pub enum CompareError {
    #[error(transparent)]
    Open(#[from] OpenMatchStoreError),
    #[error(transparent)]
    Policy(#[from] LoadPolicyError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[async_trait]
impl Op for Compare {
    type Context = (Database, MatchPolicy);
    type Output = CompareOutput;
    type Error = CompareError;

    async fn build_context(&self) -> Result<Self::Context, Self::Error> {
        Ok((open_match_store()?, load_policy(self.policy.as_deref())?))
    }

    async fn run(&self, (store, policy): Self::Context) -> Result<Self::Output, Self::Error> {
        let request = CompareRequest {
            as_of: self.as_of.unwrap_or_default(),
            policy,
            seed: self.seed,
        };
        Ok(CompareOutput {
            comparison: compare(&store, &request)?,
        })
    }
}

fn rank(mean: Option<f64>) -> String {
    mean.map_or("-".to_string(), |m| format!("{m:.2}"))
}

/// One row of the table: a measure and its value under each outcome.
fn row(
    f: &mut fmt::Formatter<'_>,
    measure: &str,
    da: &Quality,
    random: &Quality,
    value: impl Fn(&Quality) -> String,
) -> fmt::Result {
    writeln!(f, "  {measure:<34}{:>10}{:>10}", value(da), value(random))
}

impl fmt::Display for CompareOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = &self.comparison;
        writeln!(
            f,
            "{}  {}  {}  {}",
            ui::ident("comparison"),
            ui::label(
                "revision",
                &format!("{} @ {}", c.pin.revision, format_timestamp(c.pin.valid_ts))
            ),
            ui::label("policy", &c.policy),
            ui::label("seed", &c.seed.to_string()),
        )?;
        writeln!(
            f,
            "  {}",
            ui::dim(format!(
                "{} applicants, {} seats in {} vacancies",
                c.applicants.len(),
                c.seats,
                c.vacancies.len()
            ))
        )?;
        writeln!(f, "  {:<34}{:>10}{:>10}", "", "matched", "random")?;
        let (da, random) = (&c.deferred_acceptance.quality, &c.random.quality);
        row(f, "applicants placed", da, random, |q| {
            q.matched.to_string()
        })?;
        row(f, "placed at their first choice", da, random, |q| {
            q.first_choice.to_string()
        })?;
        row(f, "mean rank, applicants' lists", da, random, |q| {
            rank(q.mean_applicant_rank)
        })?;
        row(f, "mean rank, vacancies' lists", da, random, |q| {
            rank(q.mean_vacancy_rank)
        })?;
        row(f, "mean distance home to school, km", da, random, |q| {
            rank(q.mean_distance_km)
        })?;
        row(f, "blocking pairs", da, random, |q| {
            q.blocking_pairs.to_string()
        })?;
        row(f, "applicants with a better offer", da, random, |q| {
            q.applicants_with_a_better_offer.to_string()
        })?;
        write!(
            f,
            "{}",
            ui::dim(
                "matched: deferred acceptance on both sides' preferences. \
                 random: a random open seat among those each applicant is qualified for."
            )
        )
    }
}
