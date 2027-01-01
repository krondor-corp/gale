//! Global CLI args.

use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "gale",
    version,
    about = "Gale — Gale–Shapley matching over a SQLite knowledge graph"
)]
pub struct Args {
    /// Emit machine-readable JSON instead of the pretty terminal
    /// output. Every op's response serializes to JSON; action ops
    /// with no return data emit nothing.
    #[arg(long, global = true)]
    pub plain: bool,

    #[command(subcommand)]
    pub command: crate::Command,
}
