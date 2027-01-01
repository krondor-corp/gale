//! `gale seed world` — write a deterministic mock NYC hiring world to `--out DIR`.

use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use chrono::NaiveDate;
use clap::Args;
use gale_seed::{generate, Manifest, Rendered, SeedConfig, DEFAULT_ASOF};

use crate::cli::op::Op;
use crate::cli::ui;

#[derive(Args, Debug, Clone)]
pub struct World {
    /// Seed for every random stream; the same seed gives the same bytes.
    #[arg(long)]
    pub seed: u64,
    /// Number of applicants.
    #[arg(long)]
    pub applicants: usize,
    /// Number of schools sampled from the NYC skeleton (default: one per 6 applicants).
    #[arg(long)]
    pub schools: Option<usize>,
    /// The day the world describes (YYYY-MM-DD); every date derives from it.
    #[arg(long, default_value = DEFAULT_ASOF)]
    pub asof: NaiveDate,
    /// Directory to write applicants.jsonl, schools.jsonl, vacancies.jsonl,
    /// truth.json and manifest.json into (created if missing).
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Debug, serde::Serialize)]
pub struct WorldOutput {
    pub out: PathBuf,
    #[serde(flatten)]
    pub manifest: Manifest,
}

#[derive(Debug, thiserror::Error)]
pub enum WorldError {
    #[error(transparent)]
    Seed(#[from] gale_seed::SeedError),
}

#[async_trait]
impl Op for World {
    type Context = ();
    type Output = WorldOutput;
    type Error = WorldError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        let config = SeedConfig {
            seed: self.seed,
            applicants: self.applicants,
            schools: self.schools,
            asof: self.asof,
        };
        let world = generate(&config)?;
        let rendered = Rendered::new(&world, gale_seed::Dist::vendored())?;
        rendered.write_to(&self.out)?;
        Ok(WorldOutput {
            out: self.out.clone(),
            manifest: rendered.manifest,
        })
    }
}

impl fmt::Display for WorldOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.manifest;
        let c = &m.counts;
        writeln!(
            f,
            "{} {}",
            ui::ok(format!("seeded world (seed {}, as of {})", m.seed, m.asof)),
            ui::ident(self.out.display().to_string())
        )?;
        writeln!(
            f,
            "  {}  {}  {}  {}",
            ui::label("applicants", &c.applicants.to_string()),
            ui::label("schools", &c.schools.to_string()),
            ui::label("vacancies", &c.vacancies.to_string()),
            ui::label("seats", &c.seats.to_string()),
        )?;
        for (name, file) in &m.files {
            writeln!(
                f,
                "  {} {}",
                ui::ident(name),
                ui::dim(format!(
                    "{} lines, sha256 {}",
                    file.lines,
                    &file.sha256[..12]
                ))
            )?;
        }
        Ok(())
    }
}
