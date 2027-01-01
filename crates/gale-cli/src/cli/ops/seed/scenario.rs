//! `gale seed scenario <name> --out DIR` — write a planted scenario (ingest
//! rows, `expect.json`, `truth.json`); `gale seed scenario --list` lists them.

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use clap::Args;
use gale_seed::scenarios::{scenario, ScenarioSummary, SCENARIOS};

use crate::cli::op::Op;
use crate::cli::ui;

#[derive(Args, Debug, Clone)]
pub struct Scenario {
    /// The scenario to write (see `--list`).
    #[arg(required_unless_present = "list")]
    pub name: Option<String>,
    /// Directory to write ingest.jsonl, expect.json and truth.json into
    /// (created if missing).
    #[arg(long, required_unless_present = "list")]
    pub out: Option<PathBuf>,
    /// List every scenario instead of writing one.
    #[arg(long, conflicts_with_all = ["name", "out"])]
    pub list: bool,
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum ScenarioOutput {
    List {
        scenarios: Vec<ScenarioSummary>,
    },
    Written {
        scenario: ScenarioSummary,
        out: PathBuf,
        files: Vec<String>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum ScenarioError {
    #[error(transparent)]
    Seed(#[from] gale_seed::SeedError),
}

#[async_trait]
impl Op for Scenario {
    type Context = ();
    type Output = ScenarioOutput;
    type Error = ScenarioError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        let (Some(name), Some(out)) = (&self.name, &self.out) else {
            return Ok(ScenarioOutput::List {
                scenarios: SCENARIOS.iter().map(|s| s.summary()).collect(),
            });
        };
        let s = scenario(name)?;
        let files = s.render()?;
        files.write_to(out)?;
        Ok(ScenarioOutput::Written {
            scenario: s.summary(),
            out: out.clone(),
            files: files.files.keys().map(|f| f.to_string()).collect(),
        })
    }
}

impl fmt::Display for ScenarioOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::List { scenarios } => {
                for (i, s) in scenarios.iter().enumerate() {
                    if i > 0 {
                        writeln!(f)?;
                    }
                    write!(
                        f,
                        "{:<26} {}\n{:<26} {}",
                        ui::ident(&s.name),
                        s.setup,
                        "",
                        ui::dim(format!("→ {}", s.answer))
                    )?;
                }
                Ok(())
            }
            Self::Written {
                scenario,
                out,
                files,
            } => {
                writeln!(
                    f,
                    "{} {}",
                    ui::ok(format!(
                        "wrote scenario {} ({} rows)",
                        scenario.name, scenario.rows
                    )),
                    ui::ident(out.display().to_string())
                )?;
                writeln!(f, "  {}", ui::dim(files.join("  ")))?;
                write!(f, "  {}", ui::dim(format!("→ {}", scenario.answer)))
            }
        }
    }
}
