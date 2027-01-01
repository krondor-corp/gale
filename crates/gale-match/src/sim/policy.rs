//! A simulation policy file: a match policy (the GALE-6 TOML format) plus a
//! `[sim]` table of what-if knobs.
//!
//! ```toml
//! name = "hts-incentive"
//!
//! [sim]
//! hts_bonus = 1.5     # utility a teacher gains at a hard-to-staff school
//! taste_noise = 1.0   # scale of each draw's Gumbel taste noise
//! ```
//!
//! The match weights (`[applicant]`, `[school]`) score every pair, so they
//! shape the simulated [`gale_sim::World`]; `[school] excessed_priority`
//! and `[sim] hts_bonus` become the [`gale_sim::Policy`] a draw applies on
//! top of it. `[sim]` is optional and every key in it has a default.

use std::path::Path;

use gale_sim::{ExcessedPriority as SimPriority, Policy};
use serde::Deserialize;

use crate::error::MatchError;
use crate::policy::{ExcessedPriority, MatchPolicy};

/// A parsed simulation policy, with the text it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct SimPolicyFile {
    /// The file's text, verbatim: what a run stores and a replay re-reads.
    pub toml: String,
    /// The match weights, over the DOE default.
    pub matching: MatchPolicy,
    pub knobs: SimKnobs,
}

/// The `[sim]` table.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SimKnobs {
    /// Utility added to a teacher's score of every hard-to-staff vacancy.
    pub hts_bonus: f64,
    /// Scale of the Gumbel taste noise each draw adds to both sides'
    /// scores; the match weights are on the logit scale, where it is 1.
    pub taste_noise: f64,
}

impl Default for SimKnobs {
    fn default() -> Self {
        Self {
            hts_bonus: 0.0,
            taste_noise: 1.0,
        }
    }
}

impl SimPolicyFile {
    /// Parse a simulation policy file's text.
    pub fn from_toml(text: &str) -> Result<Self, MatchError> {
        let mut table: toml::Table = toml::from_str(text).map_err(MatchError::PolicyToml)?;
        let knobs: SimKnobs = match table.remove("sim") {
            Some(sim) => sim.try_into().map_err(MatchError::PolicyToml)?,
            None => SimKnobs::default(),
        };
        if !knobs.hts_bonus.is_finite() {
            return Err(MatchError::PolicyWeight {
                key: "sim.hts_bonus",
                weight: knobs.hts_bonus,
            });
        }
        if !(knobs.taste_noise.is_finite() && knobs.taste_noise >= 0.0) {
            return Err(MatchError::PolicyWeight {
                key: "sim.taste_noise",
                weight: knobs.taste_noise,
            });
        }
        Ok(Self {
            toml: text.to_string(),
            matching: MatchPolicy::from_table(table)?,
            knobs,
        })
    }

    /// Read a simulation policy file (see [`SimPolicyFile::from_toml`]).
    pub fn load(path: &Path) -> Result<Self, MatchError> {
        let text = std::fs::read_to_string(path).map_err(|source| MatchError::PolicyFile {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml(&text)
    }

    /* Getters */

    pub fn name(&self) -> &str {
        &self.matching.name
    }

    /// The knobs a draw applies on top of the world.
    pub fn sim_policy(&self) -> Policy {
        Policy {
            hts_bonus: self.knobs.hts_bonus,
            excessed_priority: match self.matching.school.excessed_priority {
                ExcessedPriority::None => SimPriority::None,
                ExcessedPriority::First => SimPriority::First,
            },
            cert_rules: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_match_policy_is_a_simulation_policy_with_default_knobs() {
        let policy = SimPolicyFile::from_toml("name = \"default\"\n").unwrap();

        assert_eq!(policy.name(), "default");
        assert_eq!(policy.knobs, SimKnobs::default());
        assert_eq!(policy.matching.school, MatchPolicy::doe_default().school);
        // The DOE default ranks excessed teachers first; so does the draw.
        assert_eq!(policy.sim_policy().excessed_priority, SimPriority::First);
        assert_eq!(policy.sim_policy().hts_bonus, 0.0);
    }

    #[test]
    fn the_hts_incentive_sets_a_bonus_and_keeps_its_text() {
        let text = "name = \"hts-incentive\"\n[sim]\nhts_bonus = 1.5\n\
                    [school]\nexcessed_priority = \"none\"\n";
        let policy = SimPolicyFile::from_toml(text).unwrap();

        assert_eq!(policy.toml, text);
        assert_eq!(policy.knobs.hts_bonus, 1.5);
        assert_eq!(policy.knobs.taste_noise, 1.0);
        assert_eq!(policy.sim_policy().excessed_priority, SimPriority::None);
    }

    #[test]
    fn a_typo_in_sim_or_a_negative_noise_is_an_error() {
        assert!(matches!(
            SimPolicyFile::from_toml("[sim]\nhts_bonsu = 1.5\n"),
            Err(MatchError::PolicyToml(_))
        ));
        assert!(matches!(
            SimPolicyFile::from_toml("[sim]\ntaste_noise = -1.0\n"),
            Err(MatchError::PolicyWeight {
                key: "sim.taste_noise",
                ..
            })
        ));
    }
}
