//! Criterion benchmark: the Monte Carlo runner on an NYC-sized market of
//! 70,000 teachers, 1,800 schools and 20 candidate schools per teacher
//! (1.4M pairs), with an HTS bonus.

#[path = "../tests/common/mod.rs"]
mod common;

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use gale_sim::{MonteCarlo, Override, Policy, PolicyDelta};

const TEACHERS: usize = 70_000;
const SCHOOLS: usize = 1_800;
const PER_TEACHER: usize = 20;

fn bench_nyc_sized_market(c: &mut Criterion) {
    let world = common::synthetic_world(TEACHERS, SCHOOLS, PER_TEACHER, 2027);
    let policy = Policy::default().with(&PolicyDelta(vec![Override::HtsBonus(1.0)]));
    let runner = |draws, jobs, welfare_max| MonteCarlo {
        jobs,
        welfare_max,
        ..MonteCarlo::new(7, draws)
    };

    let mut group = c.benchmark_group("monte_carlo_70k_teachers_1800_schools_20_each");
    group.sample_size(10);

    // One draw without welfare-max: noise, instance, both DA runs, both
    // stability checks, metrics.
    group.bench_function("1_draw_1_job", |b| {
        b.iter(|| runner(1, 1, false).run(black_box(&world), &policy).unwrap());
    });

    // 24 draws without welfare-max, spread over every CPU.
    group.bench_function("24_draws_all_jobs", |b| {
        b.iter(|| {
            runner(24, 0, false)
                .run(black_box(&world), &policy)
                .unwrap()
        });
    });

    // One draw with welfare-max too: about a minute per iteration.
    group.bench_function("1_draw_1_job_welfare_max", |b| {
        b.iter(|| runner(1, 1, true).run(black_box(&world), &policy).unwrap());
    });

    group.finish();
}

criterion_group!(benches, bench_nyc_sized_market);
criterion_main!(benches);
