//! `gale` — CLI for the gale matching engine.
//!
//! Crate layout:
//!
//! - [`cli`] — clap args + `Op` trait + per-command ops + UI helpers
//! - [`context`] — path resolution (`$GALE_HOME`, the database file)
//! - [`version`] — `BuildInfo` populated by `build.rs`
//!
//! The `command_enum!` macro at the crate root is exported from
//! [`cli::op`] and wires up the top-level `Command` enum below.

pub mod cli;
pub mod context;
pub mod version;

use crate::cli::ops;

crate::command_enum! {
    /// Inspect the SQLite knowledge graph.
    #[command(subcommand)] (Db, ops::Db),
    /// Show version and build information.
    (Version, ops::Version),
}
