//! Which match policy a run uses: `--policy <file>`, else
//! `$GALE_HOME/gale.toml` if it exists, else the DOE default.

use std::path::{Path, PathBuf};

use gale_match::{MatchError, MatchPolicy};

use crate::context::paths::{self, PathsError};

#[derive(Debug, thiserror::Error)]
pub enum LoadPolicyError {
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

/// Load the policy for a run.
pub fn load_policy(explicit: Option<&Path>) -> Result<MatchPolicy, LoadPolicyError> {
    let home_file = match explicit {
        Some(_) => PathBuf::new(),
        None => paths::policy_path(&paths::home_dir()?),
    };
    resolve(explicit, &home_file)
}

/// Pure half of [`load_policy`] for a resolved home file.
fn resolve(explicit: Option<&Path>, home_file: &Path) -> Result<MatchPolicy, LoadPolicyError> {
    match explicit {
        Some(path) => Ok(MatchPolicy::load(path)?),
        None if home_file.exists() => Ok(MatchPolicy::load(home_file)?),
        None => Ok(MatchPolicy::doe_default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alice_without_a_policy_file_gets_the_doe_default() {
        let home = tempfile::tempdir().unwrap();
        let policy = resolve(None, &home.path().join("gale.toml")).unwrap();
        assert_eq!(policy, MatchPolicy::doe_default());
    }

    #[test]
    fn a_gale_toml_under_gale_home_is_used_and_an_explicit_file_wins() {
        let home = tempfile::tempdir().unwrap();
        let home_file = home.path().join("gale.toml");
        std::fs::write(&home_file, "name = \"home\"\n").unwrap();
        let explicit = home.path().join("other.toml");
        std::fs::write(&explicit, "name = \"explicit\"\n").unwrap();

        assert_eq!(resolve(None, &home_file).unwrap().name, "home");
        assert_eq!(
            resolve(Some(&explicit), &home_file).unwrap().name,
            "explicit"
        );
    }
}
