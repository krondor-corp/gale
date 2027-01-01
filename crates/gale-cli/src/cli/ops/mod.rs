//! Top-level CLI operations.

pub mod db;
pub mod diff;
pub mod embed;
pub mod explain;
pub mod graph;
pub mod history;
pub mod ingest;
pub mod match_cmd;
pub mod runs;
pub mod seed;
pub mod sim;
pub mod similar;
pub mod trait_cmd;
pub mod version;
pub mod watch;

pub use db::Db;
pub use diff::Diff;
pub use embed::Embed;
pub use explain::Explain;
pub use graph::Graph;
pub use history::History;
pub use ingest::Ingest;
pub use match_cmd::Match;
pub use runs::Runs;
pub use seed::Seed;
pub use sim::Sim;
pub use similar::Similar;
pub use trait_cmd::Trait;
pub use version::Version;
pub use watch::Watch;
