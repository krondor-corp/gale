//! A base [`Policy`] and the typed [`PolicyDelta`] overrides a sweep varies.
//!
//! The scoring DSL (the TOML policy format) belongs to the preference
//! builder; `gale-sim` only knows the knobs a what-if turns, each as one
//! typed [`Override`] such as `hts_bonus = 1.5`.

use std::collections::BTreeMap;
use std::str::FromStr;

use thiserror::Error;

/// The knobs a simulation reads when it turns a [`crate::World`] into an
/// engine `Instance`. The default changes nothing: no bonus, no priority,
/// every certification extension refused.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Policy {
    /// Utility added to a teacher's value of every hard-to-staff school.
    pub hts_bonus: f64,
    /// Where schools rank excessed teachers.
    pub excessed_priority: ExcessedPriority,
    /// How each certification rule treats extension-only pairs. A rule
    /// missing here is [`CertRuling::Strict`].
    pub cert_rules: BTreeMap<CertRule, CertRuling>,
}

/// Where schools rank excessed (ATR) teachers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExcessedPriority {
    /// Ranked by utility like everyone else.
    #[default]
    None,
    /// Ranked above every teacher who is not excessed, by utility within
    /// each group.
    First,
}

/// A named certification rule, such as `swd_7_12`. The domain owns the
/// names; the simulation only matches them between features and policy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CertRule(String);

/// How a certification rule treats pairs eligible only by extension.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CertRuling {
    /// Extension-only pairs are ineligible.
    #[default]
    Strict,
    /// Extension-only pairs are eligible.
    AllowExtension,
}

/// One typed override of a [`Policy`] field.
#[derive(Debug, Clone, PartialEq)]
pub enum Override {
    HtsBonus(f64),
    ExcessedPriority(ExcessedPriority),
    CertRule(CertRule, CertRuling),
}

/// Overrides applied in order on top of a base [`Policy`]; a later override
/// of the same field wins. The empty delta changes nothing, so a sweep is a
/// grid over deltas with the empty one as its baseline.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PolicyDelta(pub Vec<Override>);

/// An override that does not parse.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PolicyError {
    #[error("expected `key = value`, got `{0}`")]
    MissingEquals(String),

    #[error("unknown policy key `{0}`")]
    UnknownKey(String),

    #[error("invalid value `{value}` for `{key}`: expected {expected}")]
    InvalidValue {
        key: String,
        value: String,
        expected: &'static str,
    },
}

impl Policy {
    /// This policy with `delta` applied.
    pub fn with(&self, delta: &PolicyDelta) -> Policy {
        let mut policy = self.clone();
        for o in &delta.0 {
            match o {
                Override::HtsBonus(bonus) => policy.hts_bonus = *bonus,
                Override::ExcessedPriority(priority) => policy.excessed_priority = *priority,
                Override::CertRule(rule, ruling) => {
                    policy.cert_rules.insert(rule.clone(), *ruling);
                }
            }
        }
        policy
    }

    /* Getters */

    /// How `rule` treats extension-only pairs under this policy.
    pub fn ruling(&self, rule: &CertRule) -> CertRuling {
        self.cert_rules.get(rule).copied().unwrap_or_default()
    }
}

impl CertRule {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    /* Getters */

    pub fn name(&self) -> &str {
        &self.0
    }
}

/// Parses `hts_bonus = 1.5`, `excessed_priority = "first"` or
/// `cert_rule.swd_7_12 = "allow-extension"`. String values may be quoted.
impl FromStr for Override {
    type Err = PolicyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (key, value) = s
            .split_once('=')
            .ok_or_else(|| PolicyError::MissingEquals(s.to_string()))?;
        let key = key.trim();
        let value = value.trim().trim_matches('"');
        let invalid = |expected| PolicyError::InvalidValue {
            key: key.to_string(),
            value: value.to_string(),
            expected,
        };

        if key == "hts_bonus" {
            let bonus = value
                .parse::<f64>()
                .ok()
                .filter(|b| b.is_finite())
                .ok_or_else(|| invalid("a finite number"))?;
            return Ok(Override::HtsBonus(bonus));
        }
        if key == "excessed_priority" {
            let priority = match value {
                "none" => ExcessedPriority::None,
                "first" => ExcessedPriority::First,
                _ => return Err(invalid("\"none\" or \"first\"")),
            };
            return Ok(Override::ExcessedPriority(priority));
        }
        if let Some(rule) = key.strip_prefix("cert_rule.").filter(|r| !r.is_empty()) {
            let ruling = match value {
                "strict" => CertRuling::Strict,
                "allow-extension" => CertRuling::AllowExtension,
                _ => return Err(invalid("\"strict\" or \"allow-extension\"")),
            };
            return Ok(Override::CertRule(CertRule::new(rule), ruling));
        }
        Err(PolicyError::UnknownKey(key.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Override, PolicyError> {
        s.parse()
    }

    #[test]
    fn the_issue_examples_parse_into_typed_overrides() {
        assert_eq!(parse("hts_bonus = 1.5"), Ok(Override::HtsBonus(1.5)));
        assert_eq!(
            parse(r#"excessed_priority = "first""#),
            Ok(Override::ExcessedPriority(ExcessedPriority::First))
        );
        assert_eq!(
            parse(r#"cert_rule.swd_7_12 = "allow-extension""#),
            Ok(Override::CertRule(
                CertRule::new("swd_7_12"),
                CertRuling::AllowExtension
            ))
        );
    }

    #[test]
    fn a_typo_in_a_key_or_value_is_an_error_not_a_silent_no_op() {
        assert_eq!(
            parse("hts_bonsu = 1.5"),
            Err(PolicyError::UnknownKey("hts_bonsu".into()))
        );
        assert!(matches!(
            parse("hts_bonus = lots"),
            Err(PolicyError::InvalidValue { .. })
        ));
        assert!(matches!(
            parse("excessed_priority = last"),
            Err(PolicyError::InvalidValue { .. })
        ));
        assert_eq!(
            parse("hts_bonus"),
            Err(PolicyError::MissingEquals("hts_bonus".into()))
        );
    }

    #[test]
    fn the_empty_delta_leaves_the_base_policy_unchanged() {
        let base = Policy {
            hts_bonus: 0.5,
            ..Policy::default()
        };
        assert_eq!(base.with(&PolicyDelta::default()), base);
    }

    #[test]
    fn a_later_override_of_the_same_knob_wins() {
        let delta = PolicyDelta(vec![Override::HtsBonus(1.0), Override::HtsBonus(2.0)]);
        assert_eq!(Policy::default().with(&delta).hts_bonus, 2.0);
    }

    #[test]
    fn a_cert_rule_is_strict_until_a_delta_allows_its_extension() {
        let swd = CertRule::new("swd_7_12");
        let base = Policy::default();
        assert_eq!(base.ruling(&swd), CertRuling::Strict);

        let delta = PolicyDelta(vec![Override::CertRule(
            swd.clone(),
            CertRuling::AllowExtension,
        )]);
        assert_eq!(base.with(&delta).ruling(&swd), CertRuling::AllowExtension);
    }
}
