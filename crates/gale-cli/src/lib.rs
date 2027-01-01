//! `gale` — CLI for the gale matching engine.
//!
//! Crate layout:
//!
//! - [`cli`] — clap args + `Op` trait + per-command ops + UI helpers
//! - [`context`] — path resolution (`$GALE_HOME`, the database file) and store opening
//! - [`version`] — `BuildInfo` populated by `build.rs`
//!
//! The `command_enum!` macro at the crate root is exported from
//! [`cli::op`] and wires up the top-level `Command` enum below.

pub mod cli;
pub mod context;
pub mod version;

use crate::cli::ops;

crate::command_enum! {
    /// Fill the market two ways, deferred acceptance and a random draw among the qualified, and measure both.
    (Compare, ops::Compare),
    /// Manage and inspect the SQLite knowledge graph database.
    #[command(subcommand)] (Db, ops::Db),
    /// Compare two runs: who moved, and which trait changes plausibly caused it.
    (Diff, ops::Diff),
    /// Explain a run for one applicant or vacancy: its list, eligibility, proposals and rejections.
    (Explain, ops::Explain),
    /// Inspect the trait knowledge graph.
    #[command(subcommand)] (Graph, ops::Graph),
    /// Ingest nodes, edges and attributes from a JSONL file.
    (Ingest, ops::Ingest),
    /// Build preferences from the graph, run deferred acceptance, and store the run.
    (Match, ops::Match),
    /// List and show stored match runs.
    #[command(subcommand)] (Runs, ops::Runs),
    /// Generate deterministic mock data.
    #[command(subcommand)] (Seed, ops::Seed),
    /// Set, unset or inspect traits on a node.
    #[command(subcommand)] (Trait, ops::Trait),
    /// Show version and build information.
    (Version, ops::Version),
    /// Re-run and diff the match whenever the graph changes.
    (Watch, ops::Watch),
}
