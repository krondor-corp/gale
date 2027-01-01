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
    /// Manage and inspect the SQLite knowledge graph database.
    #[command(subcommand)] (Db, ops::Db),
    /// Compare two runs: who moved, and which trait changes plausibly caused it.
    (Diff, ops::Diff),
    /// Embed free-text node attributes into the sqlite-vec semantic index.
    (Embed, ops::Embed),
    /// Explain a run for one applicant or vacancy: its list, eligibility, proposals and rejections.
    (Explain, ops::Explain),
    /// Inspect the trait knowledge graph.
    #[command(subcommand)] (Graph, ops::Graph),
    /// Load and check dated hiring-history events.
    #[command(subcommand)] (History, ops::History),
    /// Ingest nodes, edges and attributes from a JSONL file.
    (Ingest, ops::Ingest),
    /// Build preferences from the graph, run deferred acceptance, and store the run.
    (Match, ops::Match),
    /// List and show stored match runs.
    #[command(subcommand)] (Runs, ops::Runs),
    /// Generate deterministic mock data.
    #[command(subcommand)] (Seed, ops::Seed),
    /// Simulate policies over many draws: applicant-optimal, school-optimal and welfare-max.
    #[command(subcommand)] (Sim, ops::Sim),
    /// Find nodes most similar to a node by semantic embeddings and shared graph neighbors.
    (Similar, ops::Similar),
    /// Set, unset or inspect traits on a node.
    #[command(subcommand)] (Trait, ops::Trait),
    /// Show version and build information.
    (Version, ops::Version),
    /// Re-run and diff the match whenever the graph changes.
    (Watch, ops::Watch),
}
