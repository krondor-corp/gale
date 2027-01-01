//! Criterion benchmark: 100k applicants, 2k employers, preference lists of 50.

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use gale_engine::{deferred_acceptance, is_stable, ApplicantId, EmployerId, Instance, Proposer};

const APPLICANTS: usize = 100_000;
const EMPLOYERS: usize = 2_000;
const LIST_LEN: usize = 50;
const CAPACITY: u32 = 25;

/// Deterministic splitmix64 PRNG so the benchmark fixture needs no RNG crate
/// and is reproducible across runs.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, upper: usize) -> usize {
        (self.next_u64() as usize) % upper
    }
}

/// Builds a realistic 100k-applicant, 2k-employer instance where each applicant
/// ranks 50 distinct employers and each employer ranks 50 distinct applicants
/// drawn from those who applied to it, creating genuine multi-round contention.
fn build_benchmark_instance() -> Instance {
    let mut rng = SplitMix64(0x6a1e_0003_2026_beef);

    let mut applicant_prefs = Vec::with_capacity(APPLICANTS);
    let mut applicants_per_employer: Vec<Vec<ApplicantId>> = vec![Vec::new(); EMPLOYERS];
    let mut seen_emp = vec![u32::MAX; EMPLOYERS];

    for a_idx in 0..APPLICANTS {
        let stamp = a_idx as u32;
        let applicant = ApplicantId::new(stamp);
        let mut prefs = Vec::with_capacity(LIST_LEN);

        while prefs.len() < LIST_LEN {
            let e_idx = rng.next_usize(EMPLOYERS);
            if seen_emp[e_idx] != stamp {
                seen_emp[e_idx] = stamp;
                prefs.push(EmployerId::new(e_idx as u32));
                applicants_per_employer[e_idx].push(applicant);
            }
        }
        applicant_prefs.push(prefs);
    }

    let mut employer_prefs = Vec::with_capacity(EMPLOYERS);
    for pool in &mut applicants_per_employer {
        // Partial Fisher-Yates shuffle to sample LIST_LEN distinct applicants.
        let take = LIST_LEN.min(pool.len());
        for i in 0..take {
            let j = i + rng.next_usize(pool.len() - i);
            pool.swap(i, j);
        }
        employer_prefs.push(pool[..take].to_vec());
    }

    Instance {
        applicants: APPLICANTS,
        employers: EMPLOYERS,
        applicant_prefs,
        employer_prefs,
        capacity: vec![CAPACITY; EMPLOYERS],
    }
}

fn bench_large_matching(c: &mut Criterion) {
    let instance = build_benchmark_instance();

    let mut group = c.benchmark_group("da_100k_applicants_2k_employers_len50");
    group.sample_size(10);

    group.bench_function("applicant_proposing", |b| {
        b.iter(|| deferred_acceptance(black_box(&instance), Proposer::Applicants).unwrap());
    });

    group.bench_function("employer_proposing", |b| {
        b.iter(|| deferred_acceptance(black_box(&instance), Proposer::Employers).unwrap());
    });

    let matching = deferred_acceptance(&instance, Proposer::Applicants).unwrap();
    group.bench_function("is_stable", |b| {
        b.iter(|| is_stable(black_box(&instance), black_box(&matching)).unwrap());
    });

    group.finish();
}

criterion_group!(benches, bench_large_matching);
criterion_main!(benches);
