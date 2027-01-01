//! A synthetic NYC-shaped market, shared by the Monte Carlo tests and the
//! benchmark: deterministic from its seed, no RNG crate needed.

use gale_sim::{
    CertRule, Eligibility, Features, PairFeatures, SchoolFeatures, TeacherFeatures, World,
};

/// `teachers` teachers, `schools` schools with seats for about 90% of them,
/// and `per_teacher` distinct candidate schools per teacher. About a quarter
/// of schools are hard-to-staff (and worth 1 less to teachers, so some fall
/// below a teacher's outside option of 0.5), one teacher in twenty is
/// excessed, and one pair in ten is eligible only by the `swd_7_12`
/// extension.
pub fn synthetic_world(teachers: usize, schools: usize, per_teacher: usize, seed: u64) -> World {
    let mut rng = SplitMix64(seed);
    let swd = CertRule::new("swd_7_12");
    let seats_each = ((teachers * 9 / 10) / schools).max(1) as u32;

    let school_features: Vec<SchoolFeatures> = (0..schools)
        .map(|_| SchoolFeatures {
            hard_to_staff: rng.below(4) == 0,
            outside_option: -3.0,
        })
        .collect();
    let teacher_features = (0..teachers)
        .map(|_| TeacherFeatures {
            excessed: rng.below(20) == 0,
            outside_option: 0.5,
        })
        .collect();
    let appeal: Vec<f64> = (0..schools).map(|_| rng.unit()).collect();

    let pairs = (0..teachers)
        .map(|_| {
            let mut listed = Vec::with_capacity(per_teacher);
            while listed.len() < per_teacher.min(schools) {
                let j = rng.below(schools);
                if !listed.contains(&j) {
                    listed.push(j);
                }
            }
            let quality = rng.unit();
            listed
                .into_iter()
                .map(|school| PairFeatures {
                    school,
                    eligibility: if rng.below(10) == 0 {
                        Eligibility::ByExtension(swd.clone())
                    } else {
                        Eligibility::Eligible
                    },
                    teacher_value: 2.0 * appeal[school] + rng.unit()
                        - if school_features[school].hard_to_staff {
                            1.0
                        } else {
                            0.0
                        },
                    school_value: 2.0 * quality + rng.unit(),
                })
                .collect()
        })
        .collect();

    World {
        teachers: (0..teachers).map(|i| format!("Teacher {i}")).collect(),
        schools: (0..schools).map(|j| format!("P.S. {j}")).collect(),
        seats: vec![seats_each; schools],
        features: Features {
            teachers: teacher_features,
            schools: school_features,
            pairs,
        },
        taste_noise: 0.5,
    }
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}
