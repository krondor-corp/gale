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
    /// Embed free-text node attributes into the sqlite-vec semantic index.
    (Embed, ops::Embed),
    /// Inspect the trait knowledge graph.
    #[command(subcommand)] (Graph, ops::Graph),
    /// Load and check dated hiring-history events.
    #[command(subcommand)] (History, ops::History),
    /// Ingest nodes, edges and attributes from a JSONL file.
    (Ingest, ops::Ingest),
    /// Generate deterministic mock data.
    #[command(subcommand)] (Seed, ops::Seed),
    /// Find nodes most similar to a node by semantic embeddings and shared graph neighbors.
    (Similar, ops::Similar),
    /// Set, unset or inspect traits on a node.
    #[command(subcommand)] (Trait, ops::Trait),
    /// Show version and build information.
    (Version, ops::Version),
}
