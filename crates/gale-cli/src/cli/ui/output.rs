//! Key/value lines and error rendering.
//!
//! These *return* strings — the op pattern formats in Display impls
//! and prints once, centrally (`main.rs`). Only [`format_error`] is
//! aimed at stderr.

use owo_colors::{OwoColorize, Stream};

use super::is_plain;

pub const FAILURE: &str = "\u{2717}"; // ✗

/// `label: value` with the label dimmed — key/value detail lines.
pub fn label(label: &str, value: &str) -> String {
    format!("{} {value}", super::dim(format!("{label}:")))
}

/// `✗ error` plus a `caused by:` line per source in the chain —
/// stderr-aimed, used once in `main.rs`. Plain mode drops the symbol
/// and the color so scripts see `error: …`.
pub fn format_error(err: &(dyn std::error::Error + 'static)) -> String {
    use std::fmt::Write;
    let plain = is_plain();
    let mut out = if plain {
        format!("error: {err}")
    } else {
        format!(
            "{} {err}",
            FAILURE.if_supports_color(Stream::Stderr, |s| s.red().to_string()),
        )
    };
    let mut source = err.source();
    while let Some(cause) = source {
        let caused_by = if plain {
            "caused by:".to_string()
        } else {
            "caused by:"
                .if_supports_color(Stream::Stderr, |s| s.yellow().to_string())
                .to_string()
        };
        let _ = write!(out, "\n  {caused_by} {cause}");
        source = cause.source();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, thiserror::Error)]
    #[error("disk on fire")]
    struct Root;

    #[derive(Debug, thiserror::Error)]
    #[error("could not open the database")]
    struct Outer(#[source] Root);

    #[test]
    fn error_chain_lists_every_cause() {
        let rendered = format_error(&Outer(Root));
        assert!(rendered.contains("could not open the database"));
        assert!(rendered.contains("caused by:"));
        assert!(rendered.contains("disk on fire"));
    }
}
