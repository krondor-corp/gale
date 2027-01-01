//! Streaming output for long-running ops (`gale watch`).
//!
//! An op that never returns cannot hand its output to `main.rs`, so it gets
//! an [`Emitter`] in its context and passes it typed items as they happen.
//! The emitter applies the boundary's rules: the item's `Display` form, or
//! under `--plain` one compact JSON object per line (JSON Lines). The op
//! still never formats anything itself.

use std::fmt::Display;
use std::io::Write;

use serde::Serialize;

use super::is_plain;

/// Prints streamed items the way `main.rs` prints an op's output.
#[derive(Debug, Default, Clone, Copy)]
pub struct Emitter;

impl Emitter {
    /// Print one item and flush, so a pipe sees it at once.
    pub fn emit<T: Display + Serialize>(&self, item: &T) {
        let mut out = std::io::stdout().lock();
        let _ = if is_plain() {
            let json = serde_json::to_string(item).expect("stream items serialize");
            writeln!(out, "{json}")
        } else {
            writeln!(out, "{item}")
        };
        let _ = out.flush();
    }
}
