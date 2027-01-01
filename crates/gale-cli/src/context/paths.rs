//! Path helpers — where gale keeps its state.
//!
//! Resolution priority (highest first):
//!
//! 1. `$GALE_HOME` env var (used verbatim)
//! 2. `~/.gale`
//!
//! Layout under the resolved directory:
//!
//! ```text
//! $GALE_HOME/
//! ├── gale.db      # SQLite knowledge graph (gale-store) and match runs (gale-match)
//! └── gale.toml    # optional match policy (gale-match; DOE default when absent)
//! ```

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Env var that overrides the home directory.
pub const HOME_ENV: &str = "GALE_HOME";
/// Directory under the user's home used when `$GALE_HOME` is unset.
pub const DEFAULT_DIR: &str = ".gale";
/// Database file name under the home directory.
pub const DB_FILE: &str = "gale.db";
/// Match policy file name under the home directory.
pub const POLICY_FILE: &str = "gale.toml";

#[derive(Debug, thiserror::Error)]
pub enum PathsError {
    #[error("could not determine the home directory; set ${HOME_ENV}")]
    NoHome,
}

/// The gale home: `$GALE_HOME`, else `~/.gale`.
pub fn home_dir() -> Result<PathBuf, PathsError> {
    resolve_home(std::env::var_os(HOME_ENV), dirs::home_dir())
}

/// Pure half of [`home_dir`], so tests don't touch the process env.
/// An empty `$GALE_HOME` counts as unset.
fn resolve_home(
    gale_home: Option<OsString>,
    user_home: Option<PathBuf>,
) -> Result<PathBuf, PathsError> {
    match gale_home {
        Some(v) if !v.is_empty() => Ok(PathBuf::from(v)),
        _ => user_home
            .map(|h| h.join(DEFAULT_DIR))
            .ok_or(PathsError::NoHome),
    }
}

/// The database file under `home`.
pub fn db_path(home: &Path) -> PathBuf {
    home.join(DB_FILE)
}

/// The match policy file under `home`.
pub fn policy_path(home: &Path) -> PathBuf {
    home.join(POLICY_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gale_home_wins_over_the_user_home() {
        let home = resolve_home(
            Some(OsString::from("/srv/gale")),
            Some(PathBuf::from("/home/alice")),
        )
        .unwrap();
        assert_eq!(home, PathBuf::from("/srv/gale"));
        assert_eq!(db_path(&home), PathBuf::from("/srv/gale/gale.db"));
        assert_eq!(policy_path(&home), PathBuf::from("/srv/gale/gale.toml"));
    }

    #[test]
    fn without_gale_home_alice_gets_dot_gale() {
        let home = resolve_home(None, Some(PathBuf::from("/home/alice"))).unwrap();
        assert_eq!(home, PathBuf::from("/home/alice/.gale"));
    }

    #[test]
    fn empty_gale_home_counts_as_unset() {
        let home = resolve_home(Some(OsString::new()), Some(PathBuf::from("/home/alice"))).unwrap();
        assert_eq!(home, PathBuf::from("/home/alice/.gale"));
    }

    #[test]
    fn no_home_at_all_is_an_error() {
        assert!(matches!(resolve_home(None, None), Err(PathsError::NoHome)));
    }
}
