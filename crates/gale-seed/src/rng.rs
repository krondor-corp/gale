//! Named, independent random streams.
//!
//! Each purpose (`applicants`, `certs`, `vacancies`, `text`, …) gets its own
//! ChaCha8 generator seeded from `SHA-256(seed, stream name)`, so adding a new
//! stream, or drawing more from one, never shifts another.

use rand_chacha::rand_core::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sha2::{Digest, Sha256};

/// One deterministic random stream.
pub struct Stream(ChaCha8Rng);

impl Stream {
    /// The stream called `name` for world seed `seed`.
    pub fn new(seed: u64, name: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(b"gale-seed/stream/v1\0");
        hasher.update(seed.to_le_bytes());
        hasher.update(name.as_bytes());
        Self(ChaCha8Rng::from_seed(hasher.finalize().into()))
    }

    /* Getters */

    /// A uniform float in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.0.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A uniform index in `0..n` (`n > 0`), without modulo bias.
    pub fn below(&mut self, n: usize) -> usize {
        assert!(n > 0, "below(0)");
        let n = n as u64;
        let zone = u64::MAX - (u64::MAX % n);
        loop {
            let x = self.0.next_u64();
            if x < zone {
                return (x % n) as usize;
            }
        }
    }

    /// True with probability `pct / 100`.
    pub fn chance_pct(&mut self, pct: f64) -> bool {
        self.unit() * 100.0 < pct
    }

    /// A uniformly chosen element of a non-empty slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// An element of `items` chosen with probability proportional to its
    /// weight. Weights must be non-negative with a positive sum.
    pub fn weighted<'a, T>(&mut self, items: &'a [(T, f64)]) -> &'a T {
        let total: f64 = items.iter().map(|(_, w)| w).sum();
        let mut r = self.unit() * total;
        for (item, w) in items {
            if r < *w {
                return item;
            }
            r -= w;
        }
        // Floating-point leftovers land on the last positive weight.
        &items
            .iter()
            .rev()
            .find(|(_, w)| *w > 0.0)
            .expect("weighted() needs a positive weight")
            .0
    }

    /// A Poisson count with mean `lambda` (Knuth's method; small means only).
    pub fn poisson(&mut self, lambda: f64) -> usize {
        if lambda <= 0.0 {
            return 0;
        }
        let floor = (-lambda).exp();
        let (mut k, mut p) = (0, self.unit());
        while p > floor {
            k += 1;
            p *= self.unit();
        }
        k
    }

    /// A standard Gumbel draw (location 0, scale 1): the logit's taste noise.
    pub fn gumbel(&mut self) -> f64 {
        // Shift by half a step so u is strictly inside (0, 1).
        let u = self.unit() + 0.5 / (1u64 << 53) as f64;
        -(-u.ln()).ln()
    }

    /// An exponential draw with the given median.
    pub fn exponential(&mut self, median: f64) -> f64 {
        // 1 - unit() is in (0, 1], so ln never sees 0.
        -(1.0 - self.unit()).ln() * median / std::f64::consts::LN_2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_and_name_replay_the_same_draws() {
        let mut a = Stream::new(1, "applicants");
        let mut b = Stream::new(1, "applicants");
        let xs: Vec<u64> = (0..8).map(|_| a.0.next_u64()).collect();
        let ys: Vec<u64> = (0..8).map(|_| b.0.next_u64()).collect();
        assert_eq!(xs, ys);
    }

    #[test]
    fn streams_with_different_names_or_seeds_are_independent() {
        let first = |seed, name| Stream::new(seed, name).0.next_u64();
        assert_ne!(first(1, "applicants"), first(1, "vacancies"));
        assert_ne!(first(1, "applicants"), first(2, "applicants"));
    }

    #[test]
    fn weighted_draws_follow_their_weights() {
        // P.S. 11 posts three math seats for every ELA seat.
        let mut rng = Stream::new(7, "test");
        let items = [("math", 3.0), ("ela", 1.0), ("never", 0.0)];
        let n = 20_000;
        let math = (0..n).filter(|_| *rng.weighted(&items) == "math").count();
        let share = math as f64 / n as f64;
        assert!((share - 0.75).abs() < 0.02, "math share {share}");
    }

    #[test]
    fn poisson_and_gumbel_draws_have_their_means() {
        // Two new applicants a day on average; Gumbel noise averages Euler's γ.
        let mut rng = Stream::new(5, "test");
        let n = 20_000;
        let poisson = (0..n).map(|_| rng.poisson(2.0)).sum::<usize>() as f64 / n as f64;
        assert!((poisson - 2.0).abs() < 0.05, "poisson mean {poisson}");
        let gumbel = (0..n).map(|_| rng.gumbel()).sum::<f64>() / n as f64;
        assert!(
            (gumbel - std::f64::consts::EULER_GAMMA).abs() < 0.03,
            "gumbel mean {gumbel}"
        );
        assert_eq!(rng.poisson(0.0), 0);
    }

    #[test]
    fn exponential_draws_have_the_requested_median() {
        let mut rng = Stream::new(3, "test");
        let mut xs: Vec<f64> = (0..10_001).map(|_| rng.exponential(6.0)).collect();
        xs.sort_by(f64::total_cmp);
        let median = xs[5_000];
        assert!((median - 6.0).abs() < 0.3, "median {median}");
    }
}
