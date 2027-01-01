//! What a caller can set for a run, and how two settings are described.

use gale_engine::Proposer;
use serde::{Deserialize, Serialize};

/// Which side proposes in deferred acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProposerSide {
    #[default]
    Applicants,
    Employers,
}

impl From<ProposerSide> for Proposer {
    fn from(side: ProposerSide) -> Self {
        match side {
            ProposerSide::Applicants => Self::Applicants,
            ProposerSide::Employers => Self::Employers,
        }
    }
}

/// Optional baseline policy/proposer configuration on the same synthetic world,
/// used to compute a `gale_engine::diff` of who moved when a control changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareParams {
    pub proposer: ProposerSide,
    pub hts_incentive: f64,
    pub excessed_priority: bool,
}

/// Input parameters for [`simulate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SimParams {
    /// Number of synthetic applicants (clamped to `50..=5000`).
    pub applicants: usize,
    /// Target vacancy seats per applicant (clamped to `0.2..=2.0`).
    pub seats_per_applicant: f64,
    /// Supply share of SWD certificates (`0.0..=1.0`, default `0.15`).
    pub swd_share: f64,
    /// Share of applicants holding a bilingual extension (`0.0..=1.0`, default `0.15`).
    pub bilingual_share: f64,
    /// Supply share of TESOL certificates (`0.0..=1.0`, default `0.06`).
    pub tesol_share: f64,
    /// Supply share of STEM (Math + Biology) certificates (`0.0..=1.0`, default `0.16`).
    pub stem_share: f64,
    /// Hard-to-staff incentive added to applicant scores (`0.0..=4.0`; `1.0` cancels aversion).
    pub hts_incentive: f64,
    /// Whether excessed (ATR) teachers receive `+2.0` school-side priority.
    pub excessed_priority: bool,
    /// Which side sends proposals (`"applicants"` or `"employers"`).
    pub proposer: ProposerSide,
    /// Deterministic RNG seed.
    pub seed: u64,
    /// Optional previous policy/proposer settings to diff against on the same world.
    #[serde(default)]
    pub compare: Option<CompareParams>,
}

impl Default for SimParams {
    fn default() -> Self {
        Self {
            applicants: 500,
            seats_per_applicant: 0.8,
            swd_share: 0.15,
            bilingual_share: 0.15,
            tesol_share: 0.06,
            stem_share: 0.16,
            hts_incentive: 0.0,
            excessed_priority: true,
            proposer: ProposerSide::Applicants,
            seed: 7,
            compare: None,
        }
    }
}

impl SimParams {
    /// The first non-finite numeric field, if any.
    pub(crate) fn non_finite_field(&self) -> Option<&'static str> {
        [
            ("seats_per_applicant", self.seats_per_applicant),
            ("swd_share", self.swd_share),
            ("bilingual_share", self.bilingual_share),
            ("tesol_share", self.tesol_share),
            ("stem_share", self.stem_share),
            ("hts_incentive", self.hts_incentive),
        ]
        .into_iter()
        .find(|(_, v)| !v.is_finite())
        .map(|(name, _)| name)
    }
}

impl CompareParams {
    /// Whether the baseline scores preferences as `current` does.
    pub(crate) fn same_policy(&self, current: &SimParams) -> bool {
        (self.hts_incentive - current.hts_incentive).abs() < 1e-9
            && self.excessed_priority == current.excessed_priority
    }
}

/// A short label of what changed from the baseline, e.g.
/// `applicants proposing → schools proposing · HTS incentive 0.00 → 2.00`.
pub(crate) fn describe_change(before: &CompareParams, after: &SimParams) -> String {
    let mut parts = Vec::new();
    if before.proposer != after.proposer {
        let from = match before.proposer {
            ProposerSide::Applicants => "applicants proposing",
            ProposerSide::Employers => "schools proposing",
        };
        let to = match after.proposer {
            ProposerSide::Applicants => "applicants proposing",
            ProposerSide::Employers => "schools proposing",
        };
        parts.push(format!("{from} → {to}"));
    }
    if (before.hts_incentive - after.hts_incentive).abs() >= 1e-9 {
        parts.push(format!(
            "HTS incentive {:.2} → {:.2}",
            before.hts_incentive, after.hts_incentive
        ));
    }
    if before.excessed_priority != after.excessed_priority {
        let from = if before.excessed_priority {
            "on"
        } else {
            "off"
        };
        let to = if after.excessed_priority { "on" } else { "off" };
        parts.push(format!("excessed priority {from} → {to}"));
    }
    parts.join(" · ")
}
