//! The TOML match policy: the weights each side scores the other with.
//!
//! The DOE default lives in `policy/doe.toml`, which documents every key. A
//! user policy (`$GALE_HOME/gale.toml` or `--policy <file>`) overrides the
//! keys it names and keeps the default for the rest.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::MatchError;

/// The DOE default policy, with a comment on every key.
pub const DOE_DEFAULT_TOML: &str = include_str!("../policy/doe.toml");

/// Where schools rank excessed (ATR) teachers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExcessedPriority {
    /// Ranked by score like everyone else.
    None,
    /// Ranked above every applicant who is not excessed.
    First,
}

/// What breaks an exact tie between two applicants a school scores the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tiebreak {
    /// More years of service in the vacancy's license area first (UFT
    /// seniority), then the seeded lottery.
    Seniority,
    /// The seeded lottery alone.
    Lottery,
}

/// How an applicant scores a vacancy. See `policy/doe.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicantWeights {
    pub stated: f64,
    pub distance_km: f64,
    pub same_borough: f64,
    pub hts: f64,
    pub enrolment: f64,
    pub need_index: f64,
    pub incumbent: f64,
    pub graph: f64,
    pub semantic: f64,
}

/// How a school scores an applicant for a vacancy. See `policy/doe.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchoolWeights {
    pub stated: f64,
    pub experience_years: f64,
    pub excessed: f64,
    pub bilingual_ext: f64,
    pub cert_match: f64,
    pub graph: f64,
    pub semantic: f64,
    pub excessed_priority: ExcessedPriority,
    pub tiebreak: Tiebreak,
}

/// A complete match policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchPolicy {
    pub name: String,
    pub applicant: ApplicantWeights,
    pub school: SchoolWeights,
}

impl MatchPolicy {
    /// The DOE default (`policy/doe.toml`).
    pub fn doe_default() -> Self {
        toml::from_str(DOE_DEFAULT_TOML).expect("the bundled DOE policy parses")
    }

    /// A policy from TOML: the keys it sets over the DOE default.
    pub fn from_toml(text: &str) -> Result<Self, MatchError> {
        Self::from_table(toml::from_str(text).map_err(MatchError::PolicyToml)?)
    }

    /// A policy from parsed TOML: the keys `user` sets over the DOE default.
    pub(crate) fn from_table(user: toml::Table) -> Result<Self, MatchError> {
        let mut merged: toml::Table =
            toml::from_str(DOE_DEFAULT_TOML).expect("the bundled DOE policy parses");
        merge(&mut merged, user);
        let policy: Self = merged.try_into().map_err(MatchError::PolicyToml)?;
        policy.validate()?;
        Ok(policy)
    }

    /// Read a policy file (see [`MatchPolicy::from_toml`]).
    pub fn load(path: &Path) -> Result<Self, MatchError> {
        let text = std::fs::read_to_string(path).map_err(|source| MatchError::PolicyFile {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml(&text)
    }

    /* Getters */

    /// SHA-256 of the policy's canonical JSON: the same weights give the
    /// same hash however the TOML was laid out.
    pub fn hash(&self) -> String {
        let canonical = serde_json::to_string(self).expect("policies serialize");
        Sha256::digest(canonical.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn validate(&self) -> Result<(), MatchError> {
        let a = &self.applicant;
        let s = &self.school;
        let weights = [
            ("applicant.stated", a.stated),
            ("applicant.distance_km", a.distance_km),
            ("applicant.same_borough", a.same_borough),
            ("applicant.hts", a.hts),
            ("applicant.enrolment", a.enrolment),
            ("applicant.need_index", a.need_index),
            ("applicant.incumbent", a.incumbent),
            ("applicant.graph", a.graph),
            ("applicant.semantic", a.semantic),
            ("school.stated", s.stated),
            ("school.experience_years", s.experience_years),
            ("school.excessed", s.excessed),
            ("school.bilingual_ext", s.bilingual_ext),
            ("school.cert_match", s.cert_match),
            ("school.graph", s.graph),
            ("school.semantic", s.semantic),
        ];
        match weights.iter().find(|(_, w)| !w.is_finite()) {
            Some((key, w)) => Err(MatchError::PolicyWeight { key, weight: *w }),
            None => Ok(()),
        }
    }
}

impl Default for MatchPolicy {
    fn default() -> Self {
        Self::doe_default()
    }
}

/// Overlay `user` on `base`, table by table.
fn merge(base: &mut toml::Table, user: toml::Table) {
    for (key, value) in user {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(b)), toml::Value::Table(u)) => merge(b, u),
            (_, v) => {
                base.insert(key, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_doe_default_gives_excessed_teachers_priority() {
        let policy = MatchPolicy::doe_default();
        assert_eq!(policy.name, "doe-default");
        assert_eq!(policy.school.excessed_priority, ExcessedPriority::First);
        assert_eq!(policy.school.tiebreak, Tiebreak::Seniority);
        assert_eq!(policy.applicant.incumbent, 1.5);
    }

    #[test]
    fn a_user_policy_overrides_only_the_keys_it_names() {
        let policy = MatchPolicy::from_toml(
            r#"
name = "no-priority"
[school]
excessed_priority = "none"
"#,
        )
        .unwrap();
        assert_eq!(policy.name, "no-priority");
        assert_eq!(policy.school.excessed_priority, ExcessedPriority::None);
        assert_eq!(policy.school.cert_match, 1.2);
        assert_ne!(policy.hash(), MatchPolicy::doe_default().hash());
    }

    #[test]
    fn the_hash_ignores_layout_and_an_unknown_key_is_an_error() {
        let spaced = MatchPolicy::from_toml("[applicant]\n\n   hts   =   -0.6\n").unwrap();
        assert_eq!(spaced.hash(), MatchPolicy::doe_default().hash());
        assert_eq!(spaced.hash().len(), 64);

        let typo = MatchPolicy::from_toml("[applicant]\nhst = 1.0\n");
        assert!(matches!(typo, Err(MatchError::PolicyToml(_))));
    }
}
