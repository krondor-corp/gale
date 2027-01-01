//! Taste noise for Monte Carlo draws, as a pure function of the pair.
//!
//! Draw `d` of a run seeded with `seed` has its own seed,
//! [`draw_seed`]`(seed, d)`. Within a draw, the noise on a pair is
//! [`taste_noise`]`(draw_seed, i, j, side)`: ChaCha8 keyed by exactly that
//! tuple, not a position in a shared stream. So it does not depend on the
//! order lists are built in, on which other pairs exist, or on the policy:
//! a baseline and a what-if see the same noise (common random numbers), and
//! differ only through the policy.

use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// Whose taste a noise term perturbs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The teacher's utility `u_ij` of the school.
    Teacher,
    /// The school's utility `v_ji` of the teacher.
    School,
}

/// The seed of draw `draw`: the `draw`-th output of a SplitMix64 generator
/// seeded with `seed`, computed directly.
pub fn draw_seed(seed: u64, draw: u32) -> u64 {
    const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut z = seed.wrapping_add(GAMMA.wrapping_mul(u64::from(draw) + 1));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A standard Gumbel draw (location 0, scale 1) for teacher `i` and school
/// `j` on `side`, in the draw seeded `draw_seed`.
pub fn taste_noise(draw_seed: u64, i: usize, j: usize, side: Side) -> f64 {
    let side = match side {
        Side::Teacher => 0u64,
        Side::School => 1,
    };
    let mut key = [0u8; 32];
    let (chunks, _) = key.as_chunks_mut::<8>();
    for (chunk, word) in chunks.iter_mut().zip([draw_seed, i as u64, j as u64, side]) {
        *chunk = word.to_le_bytes();
    }
    let bits = ChaCha8Rng::from_seed(key).next_u64();
    // 53 random bits, centred in their cell: strictly inside (0, 1).
    let uniform = ((bits >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
    -(-uniform.ln()).ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: usize = 0;
    const PS_11: usize = 11;
    const PS_42: usize = 42;

    #[test]
    fn the_same_pair_in_the_same_draw_always_gets_the_same_noise() {
        let seed = draw_seed(7, 3);
        assert_eq!(
            taste_noise(seed, ALICE, PS_11, Side::Teacher).to_bits(),
            taste_noise(seed, ALICE, PS_11, Side::Teacher).to_bits()
        );
    }

    #[test]
    fn side_school_draw_and_seed_each_change_the_noise() {
        let seed = draw_seed(7, 3);
        let alice_ps_11 = taste_noise(seed, ALICE, PS_11, Side::Teacher);

        assert_ne!(alice_ps_11, taste_noise(seed, ALICE, PS_11, Side::School));
        assert_ne!(alice_ps_11, taste_noise(seed, ALICE, PS_42, Side::Teacher));
        assert_ne!(
            alice_ps_11,
            taste_noise(draw_seed(7, 4), ALICE, PS_11, Side::Teacher)
        );
        assert_ne!(
            alice_ps_11,
            taste_noise(draw_seed(8, 3), ALICE, PS_11, Side::Teacher)
        );
    }

    #[test]
    fn noise_over_many_pairs_looks_like_a_standard_gumbel() {
        // Mean γ (Euler–Mascheroni), variance π²/6 ≈ 1.645.
        let seed = draw_seed(1, 0);
        let n = 20_000;
        let draws: Vec<f64> = (0..n)
            .map(|i| taste_noise(seed, i, i % 97, Side::Teacher))
            .collect();
        let mean = draws.iter().sum::<f64>() / n as f64;
        let var = draws.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
        assert!(
            (mean - std::f64::consts::EULER_GAMMA).abs() < 0.05,
            "mean {mean}"
        );
        assert!((var - 1.645).abs() < 0.1, "variance {var}");
    }
}
