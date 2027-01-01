//! Build-time information for the `gale` binary.
//!
//! Populated by `build.rs` via `cargo:rustc-env=` directives and
//! surfaced by `gale version`.

use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildInfo {
    pub version: String,
    pub git_hash: String,
    pub build_profile: String,
    pub build_timestamp: String,
    pub rust_version: String,
    pub target: String,
    pub host: String,
}

impl BuildInfo {
    pub fn new() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_string(),
            git_hash: option_env!("REPO_VERSION").unwrap_or("unknown").to_string(),
            build_profile: option_env!("BUILD_PROFILE")
                .unwrap_or("unknown")
                .to_string(),
            build_timestamp: option_env!("BUILD_TIMESTAMP")
                .unwrap_or("unknown")
                .to_string(),
            rust_version: option_env!("RUST_VERSION").unwrap_or("unknown").to_string(),
            target: option_env!("BUILD_TARGET").unwrap_or("unknown").to_string(),
            host: option_env!("BUILD_HOST").unwrap_or("unknown").to_string(),
        }
    }

    /* Getters */

    pub fn short_hash(&self) -> &str {
        match self.git_hash.char_indices().nth(7) {
            Some((i, _)) => &self.git_hash[..i],
            None => &self.git_hash,
        }
    }
}

impl Default for BuildInfo {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for BuildInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "gale {} ({}) built with {} on {} for {}",
            self.version,
            self.short_hash(),
            self.rust_version,
            self.build_timestamp,
            self.target
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_hash_keeps_seven_chars_of_a_long_hash() {
        let info = BuildInfo {
            git_hash: "a7226c2deadbeef".to_string(),
            ..BuildInfo::new()
        };
        assert_eq!(info.short_hash(), "a7226c2");
    }

    #[test]
    fn short_hash_leaves_a_short_hash_alone() {
        let info = BuildInfo {
            git_hash: "abc".to_string(),
            ..BuildInfo::new()
        };
        assert_eq!(info.short_hash(), "abc");
    }
}
