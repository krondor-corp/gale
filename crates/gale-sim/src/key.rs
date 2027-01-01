//! What identifies a Monte Carlo run, so its results can be stored and
//! looked up: a hash of the world, an id of the policy, the seed, the number
//! of draws, whether welfare-max was solved for and with which weights, and
//! the engine version.
//!
//! Both hashes are FNV-1a over an explicit byte encoding, so they are the
//! same on every platform and Rust version (unlike `std`'s `DefaultHasher`).

use serde::Serialize;

use crate::policy::{CertRuling, ExcessedPriority, Policy};
use crate::runner::MonteCarlo;
use crate::welfare::WelfareWeights;
use crate::world::{Eligibility, World};

/// Everything that determines a run's results. The number of worker threads
/// is not part of it: results do not depend on it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunKey {
    /// FNV-1a of the world (labels, seats, features, taste noise), in hex.
    pub world_hash: String,
    /// FNV-1a of the policy's knobs, in hex.
    pub policy_id: String,
    pub seed: u64,
    pub draws: u32,
    /// Whether each draw solved for welfare-max. Without it the summary has
    /// no welfare-max, so a run with it and one without are different runs.
    pub welfare_max: bool,
    /// How each side's welfare was weighted: it changes `welfare_normalized`
    /// and the welfare-max matching.
    pub welfare_weights: WelfareWeights,
    /// `gale-engine`'s crate version.
    pub engine_version: String,
}

impl RunKey {
    /// The key of running `world` under `policy` as `runner` says.
    pub fn new(world: &World, policy: &Policy, runner: &MonteCarlo) -> Self {
        Self {
            world_hash: world_hash(world),
            policy_id: policy_id(policy),
            seed: runner.seed,
            draws: runner.draws,
            welfare_max: runner.welfare_max,
            welfare_weights: runner.welfare_weights,
            engine_version: gale_engine::VERSION.to_string(),
        }
    }
}

/// FNV-1a of `world` (labels, seats, features, taste noise), in hex: the
/// same world gives the same hash on every platform.
pub fn world_hash(world: &World) -> String {
    let mut h = Fnv::new();
    h.labels(&world.teachers);
    h.labels(&world.schools);
    h.len(world.seats.len());
    for &seats in &world.seats {
        h.u64(u64::from(seats));
    }
    for t in &world.features.teachers {
        h.u64(u64::from(t.excessed));
        h.f64(t.outside_option);
    }
    for s in &world.features.schools {
        h.u64(u64::from(s.hard_to_staff));
        h.f64(s.outside_option);
    }
    h.len(world.features.pairs.len());
    for row in &world.features.pairs {
        h.len(row.len());
        for pair in row {
            h.len(pair.school);
            match &pair.eligibility {
                Eligibility::Eligible => h.u64(0),
                Eligibility::Ineligible => h.u64(1),
                Eligibility::ByExtension(rule) => {
                    h.u64(2);
                    h.str(rule.name());
                }
            }
            h.f64(pair.teacher_value);
            h.f64(pair.school_value);
        }
    }
    h.f64(world.taste_noise);
    h.hex()
}

fn policy_id(policy: &Policy) -> String {
    let mut h = Fnv::new();
    h.f64(policy.hts_bonus);
    h.u64(match policy.excessed_priority {
        ExcessedPriority::None => 0,
        ExcessedPriority::First => 1,
    });
    // A `BTreeMap`, so rules come in name order.
    h.len(policy.cert_rules.len());
    for (rule, ruling) in &policy.cert_rules {
        h.str(rule.name());
        h.u64(match ruling {
            CertRuling::Strict => 0,
            CertRuling::AllowExtension => 1,
        });
    }
    h.hex()
}

/// 64-bit FNV-1a.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn u64(&mut self, x: u64) {
        self.bytes(&x.to_le_bytes());
    }

    fn len(&mut self, n: usize) {
        self.u64(n as u64);
    }

    fn f64(&mut self, x: f64) {
        self.u64(x.to_bits());
    }

    fn str(&mut self, s: &str) {
        self.len(s.len());
        self.bytes(s.as_bytes());
    }

    fn labels(&mut self, labels: &[String]) {
        self.len(labels.len());
        for label in labels {
            self.str(label);
        }
    }

    fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{Override, PolicyDelta};
    use crate::world::{Features, SchoolFeatures};

    fn ps_11_alone() -> World {
        World {
            teachers: vec![],
            schools: vec!["P.S. 11".into()],
            seats: vec![1],
            features: Features {
                teachers: vec![],
                schools: vec![SchoolFeatures {
                    hard_to_staff: true,
                    outside_option: 0.0,
                }],
                pairs: vec![],
            },
            taste_noise: 1.0,
        }
    }

    fn runner(welfare_max: bool) -> MonteCarlo {
        MonteCarlo {
            welfare_max,
            ..MonteCarlo::new(7, 100)
        }
    }

    #[test]
    fn the_same_world_and_policy_give_the_same_key() {
        let a = RunKey::new(&ps_11_alone(), &Policy::default(), &runner(true));
        let b = RunKey::new(&ps_11_alone(), &Policy::default(), &runner(true));
        assert_eq!(a, b);
        assert_eq!(a.engine_version, gale_engine::VERSION);
    }

    #[test]
    fn a_second_seat_at_ps_11_or_an_hts_bonus_changes_the_key() {
        let base = RunKey::new(&ps_11_alone(), &Policy::default(), &runner(true));

        let mut bigger = ps_11_alone();
        bigger.seats[0] = 2;
        assert_ne!(
            RunKey::new(&bigger, &Policy::default(), &runner(true)).world_hash,
            base.world_hash
        );

        let bonus = Policy::default().with(&PolicyDelta(vec![Override::HtsBonus(1.0)]));
        assert_ne!(
            RunKey::new(&ps_11_alone(), &bonus, &runner(true)).policy_id,
            base.policy_id
        );
    }

    #[test]
    fn skipping_welfare_max_changes_the_key_but_not_the_world_or_policy() {
        let with = RunKey::new(&ps_11_alone(), &Policy::default(), &runner(true));
        let without = RunKey::new(&ps_11_alone(), &Policy::default(), &runner(false));

        assert_ne!(with, without);
        assert_eq!(with.world_hash, without.world_hash);
        assert_eq!(with.policy_id, without.policy_id);
    }

    #[test]
    fn weighing_schools_twice_as_much_changes_the_key() {
        let even = RunKey::new(&ps_11_alone(), &Policy::default(), &runner(true));
        let school_heavy = MonteCarlo {
            welfare_weights: WelfareWeights {
                applicant: 1.0,
                school: 2.0,
            },
            ..runner(true)
        };
        let key = RunKey::new(&ps_11_alone(), &Policy::default(), &school_heavy);

        assert_ne!(key, even);
        assert_eq!(key.world_hash, even.world_hash);
    }
}
