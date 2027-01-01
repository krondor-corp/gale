//! Simulation bookkeeping: policies, runs, summary results and kept draws.
//!
//! The store keeps these opaque: a policy is TOML text, run parameters are
//! JSON, and a draw's assignments are a BLOB. It never interprets them; that
//! is `gale-sim`'s job. They live in the same database as the trait graph so a
//! run's `as_of` and `as_of_revision` join against the graph it was run on.

pub mod draw;
pub mod policy;
pub mod result;
pub mod run;

pub use draw::SimDraw;
pub use policy::SimPolicy;
pub use result::{NewSimResult, SimMatching, SimResult};
pub use run::{NewSimRun, SimRun, SimRunKind};
