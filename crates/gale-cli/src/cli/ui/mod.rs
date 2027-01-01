//! Presentation helpers — plain mode, semantic colors, status lines.
//!
//! Ops never touch this directly; Display impls on Output types do.
//! Split by responsibility:
//!
//! - [`colors`] — semantic text colorers (`ident`, `dim`).
//! - [`output`] — key/value lines and the cause-chain error
//!   formatter.
//! - [`stream`] — the [`Emitter`] long-running ops stream items through.
//!
//! Everything is re-exported flat, so call sites keep `ui::dim(...)`.
//! All color goes through `owo_colors`' stream-aware guard (honours
//! `NO_COLOR` / non-tty), and the `--plain` flag strips decoration
//! entirely.

use std::sync::OnceLock;

pub mod colors;
pub mod output;
pub mod stream;

pub use colors::*;
pub use output::*;
pub use stream::Emitter;

// ── Plain mode ─────────────────────────────────────────────────────

static PLAIN_MODE: OnceLock<bool> = OnceLock::new();

/// Set once at startup from `--plain`.
pub fn set_plain(plain: bool) {
    let _ = PLAIN_MODE.set(plain);
}

/// Whether `--plain` was passed (JSON output, no color, no decoration).
pub fn is_plain() -> bool {
    PLAIN_MODE.get().copied().unwrap_or(false)
}
