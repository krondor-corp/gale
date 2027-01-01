//! Top-level CLI operations.

pub mod db;
pub mod embed;
pub mod graph;
pub mod history;
pub mod ingest;
pub mod seed;
pub mod similar;
pub mod trait_cmd;
pub mod version;

pub use db::Db;
pub use embed::Embed;
pub use graph::Graph;
pub use history::History;
pub use ingest::Ingest;
pub use seed::Seed;
pub use similar::Similar;
pub use trait_cmd::Trait;
pub use version::Version;
